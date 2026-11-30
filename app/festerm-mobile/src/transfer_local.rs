//! Capture inert recovery fences. These stamps do not replace the transfer
//! engine's retained handles, mutation admission or checks during actual I/O.

use super::transfer_jobs::{
    LocalIdentity, LocalSource, LocalStage, TransferDirection, TransferRecipe,
};
use std::{
    fs::File,
    io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
};

const CLEANUP_SCAN_LIMIT: usize = 4096;

pub(super) struct LocalBinding {
    pub root: LocalIdentity,
    pub parent: LocalIdentity,
    pub source: Option<LocalSource>,
}

fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "The selected local folder or file changed",
    )
}

pub(super) fn open_root(root: &Path) -> io::Result<File> {
    // Match the ordinary retained Documents root's sole documented alias.
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    let path = root.strip_prefix("/var").map_or_else(
        |_| root.to_owned(),
        |rest| Path::new("/private/var").join(rest),
    );
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    let path = root.to_path_buf();
    let file = festerm_unix_security::open_absolute_directory_read_nofollow(&path)?;
    festerm_unix_security::trusted_private_storage_ancestor(&file)?;
    Ok(file)
}

pub(super) fn capture(
    root: &Path,
    direction: TransferDirection,
    relative: &str,
) -> io::Result<LocalBinding> {
    let upload = direction == TransferDirection::Upload;
    let root = open_root(root)?;
    let identity = LocalIdentity::capture(&root)?;
    let mut components = festerm_sftp::path::local_components(relative).map_err(|_| denied())?;
    let leaf = if upload {
        Some(components.pop().ok_or_else(denied)?)
    } else {
        None
    };
    let parent = open_local_parent(&root, components)?;
    let parent_identity = LocalIdentity::capture(&parent)?;
    let source = match leaf {
        Some(name) => {
            let source = festerm_unix_security::open_file_nofollow(&parent, Path::new(name))?;
            let metadata = source.metadata()?;
            if !metadata.is_file()
                || metadata.nlink() != 1
                || metadata.mode() & 0o022 != 0
                || metadata.uid() != festerm_unix_security::current_user_id()?
            {
                return Err(denied());
            }
            Some(LocalSource::capture(&source)?)
        }
        None => None,
    };
    Ok(LocalBinding {
        root: identity,
        parent: parent_identity,
        source,
    })
}

pub(super) fn check(root: &Path, recipe: &TransferRecipe) -> io::Result<()> {
    let relative = if recipe.direction == TransferDirection::Upload {
        &recipe.source
    } else {
        &recipe.destination
    };
    let binding = capture(root, recipe.direction, relative)?;
    if binding.root != recipe.local_root
        || binding.parent != recipe.local_parent
        || binding.source != recipe.local_source
    {
        return Err(denied());
    }
    Ok(())
}

fn open_local_parent(root: &File, components: Vec<&str>) -> io::Result<File> {
    let mut parent = root.try_clone()?;
    for part in components {
        parent = festerm_unix_security::open_directory_read_nofollow(&parent, Path::new(part))?;
        festerm_unix_security::trusted_private_storage_ancestor(&parent)?;
    }
    Ok(parent)
}

fn open_recorded_download_parent(root: &Path, recipe: &TransferRecipe) -> io::Result<File> {
    if recipe.direction != TransferDirection::Download || recipe.local_source.is_some() {
        return Err(denied());
    }
    let components =
        festerm_sftp::path::local_components(&recipe.destination).map_err(|_| denied())?;
    let root = open_root(root)?;
    if LocalIdentity::capture(&root)? != recipe.local_root {
        return Err(denied());
    }
    let parent = open_local_parent(&root, components)?;
    if LocalIdentity::capture(&parent)? != recipe.local_parent {
        return Err(denied());
    }
    Ok(parent)
}

/// Retires only an exact recorded private stage under the original parent.
/// A missing leaf is settled without reporting a removal. A substituted leaf
/// is preserved and refused.
pub(super) fn remove_stage(
    root: &Path,
    recipe: &TransferRecipe,
    stage: &LocalStage,
) -> io::Result<bool> {
    remove_stage_current(root, recipe, stage, || true)
}

pub(super) fn remove_stage_current(
    root: &Path,
    recipe: &TransferRecipe,
    stage: &LocalStage,
    current: impl Fn() -> bool,
) -> io::Result<bool> {
    let id = stage
        .name
        .strip_prefix(".festerm-")
        .and_then(|name| name.strip_suffix(".part"))
        .ok_or_else(denied)?;
    festerm_mobile_profiles::ProfileId::parse(id).map_err(|_| denied())?;
    if !current() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let parent = open_recorded_download_parent(root, recipe)?;
    let name = Path::new(&stage.name);
    let removed = match festerm_unix_security::open_private_file(&parent, name, false) {
        Ok(file) => {
            let metadata = file.metadata()?;
            if LocalIdentity::capture(&file)? != stage.identity
                || !metadata.is_file()
                || metadata.nlink() != 1
                || metadata.mode() & 0o777 != 0o600
                || metadata.uid() != festerm_unix_security::current_user_id()?
            {
                return Err(denied());
            }
            open_recorded_download_parent(root, recipe)?;
            if !current() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            festerm_unix_security::remove_download_file(&parent, name, &file)?;
            true
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if !current() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            false
        }
        Err(error) => return Err(error),
    };
    parent.sync_all()?;
    open_recorded_download_parent(root, recipe)?;
    if !removed && !current() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    Ok(removed)
}

/// Proves absence for a legacy cleanup flag with no exact stage name left.
/// An unknown candidate always prevents settlement and is left untouched.
pub(super) fn confirm_no_stages(root: &Path, recipe: &TransferRecipe) -> io::Result<()> {
    let parent = open_recorded_download_parent(root, recipe)?;
    let has_stage = festerm_unix_security::directory_has_matching_entry(
        &parent,
        CLEANUP_SCAN_LIMIT,
        |entry| {
            let name = entry.as_bytes();
            name.starts_with(b".festerm-") && name.ends_with(b".part")
        },
    )?;
    if has_stage {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "A private partial file may remain",
        ));
    }
    parent.sync_all()?;
    open_recorded_download_parent(root, recipe)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::transfer_jobs::TransferTarget;
    use super::*;
    use festerm_mobile_profiles::{ProfileId, SshAuth};
    use std::{
        cell::Cell,
        fs,
        io::Write,
        os::unix::fs::{symlink, PermissionsExt},
    };

    fn download_recipe(directory: &Path) -> TransferRecipe {
        fs::create_dir(directory.join("downloads")).unwrap();
        let binding = capture(directory, TransferDirection::Download, "downloads").unwrap();
        TransferRecipe {
            target: TransferTarget::Sftp {
                profile: None,
                host: "localhost".into(),
                port: 22,
                username: "fixture".into(),
                auth: SshAuth::Ask,
                pin: format!("SHA256:{}", "A".repeat(43)),
            },
            direction: TransferDirection::Download,
            source: "/test.txt".into(),
            destination: "downloads".into(),
            final_name: "test.txt".into(),
            connection_label: "Test".into(),
            source_label: "test.txt".into(),
            destination_label: "Documents/downloads".into(),
            local_root: binding.root,
            local_parent: binding.parent,
            local_source: None,
            source_size: None,
        }
    }

    fn stage(root: &Path, recipe: &TransferRecipe) -> LocalStage {
        let parent = open_recorded_download_parent(root, recipe).unwrap();
        let name = format!(".festerm-{}.part", ProfileId::generate().as_str());
        let mut file =
            festerm_unix_security::open_private_file(&parent, Path::new(&name), true).unwrap();
        file.write_all(b"partial").unwrap();
        LocalStage {
            name,
            identity: LocalIdentity::capture(&file).unwrap(),
        }
    }

    #[test]
    fn exact_download_stage_can_be_removed_and_missing_leaf_is_settled() {
        let temp = tempfile::tempdir().unwrap();
        let recipe = download_recipe(temp.path());
        let parent = temp.path().join("downloads");
        let ordinary = parent.join("test.txt");
        fs::write(&ordinary, b"completed").unwrap();
        confirm_no_stages(temp.path(), &recipe).unwrap();

        let recorded = stage(temp.path(), &recipe);
        let file = parent.join(&recorded.name);
        assert_eq!(
            confirm_no_stages(temp.path(), &recipe).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&file).unwrap(), b"partial");
        assert!(remove_stage(temp.path(), &recipe, &recorded).unwrap());
        assert!(!file.exists());
        assert!(!remove_stage(temp.path(), &recipe, &recorded).unwrap());
        confirm_no_stages(temp.path(), &recipe).unwrap();
        assert_eq!(fs::read(&ordinary).unwrap(), b"completed");
    }

    #[test]
    fn local_stage_cleanup_rechecks_authority_before_unlink_and_absence_settlement() {
        let temp = tempfile::tempdir().unwrap();
        let recipe = download_recipe(temp.path());
        let parent = temp.path().join("downloads");
        let ordinary = parent.join("test.txt");
        fs::write(&ordinary, b"completed").unwrap();
        let recorded = stage(temp.path(), &recipe);
        let file = parent.join(&recorded.name);
        let checks = Cell::new(0);

        let result = remove_stage_current(temp.path(), &recipe, &recorded, || {
            checks.set(checks.get() + 1);
            checks.get() == 1
        });
        assert_eq!(checks.get(), 2);
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert_eq!(fs::read(&file).unwrap(), b"partial");
        assert_eq!(fs::read(&ordinary).unwrap(), b"completed");

        assert!(remove_stage(temp.path(), &recipe, &recorded).unwrap());
        checks.set(0);
        let result = remove_stage_current(temp.path(), &recipe, &recorded, || {
            checks.set(checks.get() + 1);
            checks.get() < 3
        });
        assert_eq!(checks.get(), 3);
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert_eq!(fs::read(&ordinary).unwrap(), b"completed");
    }

    #[test]
    fn uncertain_cleanup_preserves_unrecorded_substituted_and_linked_names() {
        let temp = tempfile::tempdir().unwrap();
        let recipe = download_recipe(temp.path());
        let parent = temp.path().join("downloads");
        let recorded = stage(temp.path(), &recipe);
        let original = parent.join(&recorded.name);
        let other = stage(temp.path(), &recipe);
        let replacement = parent.join(&other.name);
        assert!(confirm_no_stages(temp.path(), &recipe).is_err());

        let link = parent.join("unrelated.txt");
        fs::hard_link(&original, &link).unwrap();
        assert!(remove_stage(temp.path(), &recipe, &recorded).is_err());
        assert_eq!(fs::read(&original).unwrap(), b"partial");
        assert_eq!(fs::read(&link).unwrap(), b"partial");
        fs::remove_file(&link).unwrap();

        // Keep the recorded inode alive so the replacement cannot reuse it.
        let moved = parent.join("moved-by-fixture.txt");
        fs::rename(&original, &moved).unwrap();
        symlink(&moved, &original).unwrap();
        assert!(remove_stage(temp.path(), &recipe, &recorded).is_err());
        assert!(fs::symlink_metadata(&original).unwrap().is_symlink());
        fs::remove_file(&original).unwrap();
        fs::rename(&replacement, &original).unwrap();
        assert!(remove_stage(temp.path(), &recipe, &recorded).is_err());
        assert!(confirm_no_stages(temp.path(), &recipe).is_err());
        assert_eq!(fs::read(&original).unwrap(), b"partial");
    }

    #[test]
    fn cleanup_refuses_an_original_parent_replaced_by_an_empty_directory() {
        let temp = tempfile::tempdir().unwrap();
        let recipe = download_recipe(temp.path());
        let recorded = stage(temp.path(), &recipe);
        let original = temp.path().join("downloads");
        let moved = temp.path().join("moved");
        fs::rename(&original, &moved).unwrap();
        fs::create_dir(&original).unwrap();

        assert!(confirm_no_stages(temp.path(), &recipe).is_err());
        assert!(remove_stage(temp.path(), &recipe, &recorded).is_err());
        assert_eq!(fs::read(moved.join(&recorded.name)).unwrap(), b"partial");
    }

    #[test]
    fn admission_refuses_symlink_sources_parents_and_hard_links() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("source"), "original").unwrap();
        symlink("source", temp.path().join("link")).unwrap();
        assert!(capture(temp.path(), TransferDirection::Upload, "link").is_err());
        std::fs::create_dir(temp.path().join("folder")).unwrap();
        symlink("folder", temp.path().join("alias")).unwrap();
        assert!(capture(temp.path(), TransferDirection::Download, "alias").is_err());
        std::fs::hard_link(temp.path().join("source"), temp.path().join("hardlink")).unwrap();
        assert!(capture(temp.path(), TransferDirection::Upload, "source").is_err());
    }

    #[test]
    fn native_stamp_changes_when_file_is_replaced_without_changing_contents() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("source");
        std::fs::write(&path, "same").unwrap();
        let first = capture(temp.path(), TransferDirection::Upload, "source").unwrap();
        std::fs::rename(&path, temp.path().join("old")).unwrap();
        std::fs::write(&path, "same").unwrap();
        let second = capture(temp.path(), TransferDirection::Upload, "source").unwrap();
        assert_ne!(first.source, second.source);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert!(capture(temp.path(), TransferDirection::Upload, "source").is_err());
    }
}
