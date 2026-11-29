//! Capture inert recovery fences. These stamps do not replace the transfer
//! engine's retained handles, mutation admission or checks during actual I/O.

use super::transfer_jobs::{LocalIdentity, LocalSource, TransferDirection, TransferRecipe};
use std::{fs::File, io, os::unix::fs::MetadataExt, path::Path};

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
    let mut parent = root.try_clone()?;
    for part in components {
        parent = festerm_unix_security::open_directory_read_nofollow(&parent, Path::new(part))?;
        festerm_unix_security::trusted_private_storage_ancestor(&parent)?;
    }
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

/// Retires only an exact recorded private stage under the original parent.
/// A missing leaf is settled; a substituted leaf is preserved and refused.
pub(super) fn remove_stage(
    root: &Path,
    recipe: &TransferRecipe,
    stage: &super::transfer_jobs::LocalStage,
) -> io::Result<()> {
    let id = stage
        .name
        .strip_prefix(".festerm-")
        .and_then(|name| name.strip_suffix(".part"))
        .ok_or_else(denied)?;
    festerm_mobile_profiles::ProfileId::parse(id).map_err(|_| denied())?;
    check(root, recipe)?;
    if recipe.direction != TransferDirection::Download {
        return Err(denied());
    }
    let root = open_root(root)?;
    let mut parent = root.try_clone()?;
    for part in festerm_sftp::path::local_components(&recipe.destination).map_err(|_| denied())? {
        parent = festerm_unix_security::open_directory_read_nofollow(&parent, Path::new(part))?;
    }
    if LocalIdentity::capture(&root)? != recipe.local_root
        || LocalIdentity::capture(&parent)? != recipe.local_parent
    {
        return Err(denied());
    }
    let file =
        match festerm_unix_security::open_private_file(&parent, Path::new(&stage.name), false) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return parent.sync_all(),
            Err(error) => return Err(error),
        };
    let metadata = file.metadata()?;
    if LocalIdentity::capture(&file)? != stage.identity
        || !metadata.is_file()
        || metadata.nlink() != 1
        || metadata.mode() & 0o777 != 0o600
        || metadata.uid() != festerm_unix_security::current_user_id()?
    {
        return Err(denied());
    }
    festerm_unix_security::remove_download_file(&parent, Path::new(&stage.name), &file)?;
    parent.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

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
