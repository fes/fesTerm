//! Reuse the retained-directory/file primitives used by ordinary SFTP downloads.
//! Identity checks are negative fences, not immunity to hostile same-user races.
use super::local_root::Root;
#[cfg(unix)]
use festerm_sftp::path;
use festerm_sftp::SftpError;
#[cfg(unix)]
use sha2::{Digest, Sha256};
use std::sync::Arc;
#[cfg(unix)]
use std::{
    fs::File,
    io,
    os::unix::fs::{FileExt, MetadataExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
#[cfg(unix)]
static NEXT: AtomicU64 = AtomicU64::new(1);
fn uncertain() -> SftpError {
    SftpError::Io("Download ownership could not be confirmed; no replacement was removed".into())
}
#[cfg(unix)]
pub(super) struct Stage {
    root: Arc<Root>,
    components: Vec<String>,
    parent: File,
    file: File,
    name: PathBuf,
    root_file: File,
    published: bool,
    durable: bool,
}

#[cfg(unix)]
pub(super) struct ReopenedStage {
    stage: Stage,
    hash: Sha256,
    offset: u64,
    stamp: (u64, i64, i64, i64, i64),
}

#[cfg(unix)]
impl ReopenedStage {
    pub(super) fn prepare(
        self,
        current: impl Fn() -> Result<(), SftpError>,
    ) -> Result<(Stage, Sha256), SftpError> {
        self.stage.check()?;
        if self.stage.stamp()? != self.stamp {
            return Err(uncertain());
        }
        current()?;
        if self.stamp.0 != self.offset {
            self.stage
                .file
                .set_len(self.offset)
                .map_err(|_| uncertain())?;
            self.stage.file.sync_data().map_err(|_| uncertain())?;
        }
        current()?;
        Ok((self.stage, self.hash))
    }
}

#[cfg(unix)]
impl Stage {
    pub(super) fn create(local: &Arc<Root>, directory: &str) -> Result<Self, SftpError> {
        Self::create_with(local, directory, None, None)
    }
    #[cfg(unix)]
    pub(super) fn create_private(
        local: &Arc<Root>,
        directory: &str,
        expected: (
            crate::transfer_jobs::LocalIdentity,
            crate::transfer_jobs::LocalIdentity,
        ),
    ) -> Result<Self, SftpError> {
        let id = festerm_mobile_profiles::ProfileId::generate();
        let name = PathBuf::from(format!(".festerm-{}.part", id.as_str()));
        Self::create_with(local, directory, Some(name), Some(expected))
    }
    fn create_with(
        local: &Arc<Root>,
        directory: &str,
        private_name: Option<PathBuf>,
        expected: Option<(
            crate::transfer_jobs::LocalIdentity,
            crate::transfer_jobs::LocalIdentity,
        )>,
    ) -> Result<Self, SftpError> {
        let root = local.clone();
        let (components, root_file, parent) = open_parent(local, directory, expected)?;
        if let Some(name) = private_name {
            let file = festerm_unix_security::open_private_file(&parent, &name, true)
                .map_err(|_| uncertain())?;
            let stage = Self {
                root,
                components,
                parent,
                file,
                name,
                root_file,
                published: false,
                durable: true,
            };
            stage.file.sync_all().map_err(|_| uncertain())?;
            stage.check()?;
            stage.sync_directory()?;
            return Ok(stage);
        }
        for _ in 0..8 {
            let mut current = NEXT.load(Ordering::Relaxed);
            let id = loop {
                let next = current.checked_add(1).ok_or_else(uncertain)?;
                match NEXT.compare_exchange_weak(
                    current,
                    next,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => break current,
                    Err(actual) => current = actual,
                }
            };
            let name = PathBuf::from(format!(
                ".festerm-download-{}-{id}.part",
                std::process::id()
            ));
            match festerm_unix_security::create_download_file(&parent, &name) {
                Ok(file) => {
                    return Ok(Self {
                        root,
                        components,
                        parent,
                        file,
                        name,
                        root_file,
                        published: false,
                        durable: false,
                    })
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(_) => return Err(uncertain()),
            }
        }
        Err(uncertain())
    }

    /// Reopen only the exact private file and verify its durable prefix before
    /// giving the caller a writer or changing the file's size or cursor.
    pub(super) fn reopen_private(
        root: &Arc<Root>,
        directory: &str,
        expected: (
            crate::transfer_jobs::LocalIdentity,
            crate::transfer_jobs::LocalIdentity,
        ),
        saved: &crate::transfer_jobs::DownloadCheckpoint,
        current: impl Fn() -> Result<(), SftpError>,
    ) -> Result<ReopenedStage, SftpError> {
        use crate::transfer_jobs::LocalIdentity;
        let id = saved
            .stage
            .name
            .strip_prefix(".festerm-")
            .and_then(|name| name.strip_suffix(".part"))
            .ok_or_else(uncertain)?;
        festerm_mobile_profiles::ProfileId::parse(id).map_err(|_| uncertain())?;
        if saved.offset == 0 || saved.offset > saved.total {
            return Err(uncertain());
        }
        current()?;
        let (components, root_file, parent) = open_parent(root, directory, Some(expected))?;
        let name = PathBuf::from(&saved.stage.name);
        let file = festerm_unix_security::open_private_file(&parent, &name, false)
            .map_err(|_| uncertain())?;
        let stage = Self {
            root: root.clone(),
            components,
            parent,
            file,
            name,
            root_file,
            published: false,
            durable: true,
        };
        if LocalIdentity::capture(&stage.file).map_err(|_| uncertain())? != saved.stage.identity
            || stage.file.metadata().map_err(|_| uncertain())?.mode() & 0o7777 != 0o600
        {
            return Err(uncertain());
        }
        stage.check()?;
        let stamp = stage.stamp()?;
        if stamp.0 < saved.offset || stamp.0 > saved.total {
            return Err(uncertain());
        }
        let mut hash = Sha256::new();
        let mut bytes = vec![0; 64 * 1024];
        let mut offset = 0;
        while offset < saved.offset {
            current()?;
            let count = (saved.offset - offset).min(bytes.len() as u64) as usize;
            let count = stage
                .file
                .read_at(&mut bytes[..count], offset)
                .map_err(|_| uncertain())?;
            if count == 0 {
                return Err(uncertain());
            }
            hash.update(&bytes[..count]);
            offset += count as u64;
        }
        current()?;
        stage.check()?;
        let digest: [u8; 32] = hash.clone().finalize().into();
        if stage.stamp()? != stamp || digest != saved.prefix_sha256 {
            return Err(uncertain());
        }
        Ok(ReopenedStage {
            stage,
            hash,
            offset,
            stamp,
        })
    }

    fn stamp(&self) -> Result<(u64, i64, i64, i64, i64), SftpError> {
        let m = self.file.metadata().map_err(|_| uncertain())?;
        Ok((
            m.len(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        ))
    }

    /// Syncs completed direct writes before their prefix is journaled.
    pub(super) fn sync_prefix(&mut self, expected_len: u64) -> Result<(), SftpError> {
        self.check()?;
        if self.file.metadata().map_err(|_| uncertain())?.len() != expected_len {
            return Err(uncertain());
        }
        self.file.sync_data().map_err(|_| uncertain())?;
        self.check()
    }

    pub(super) fn writer(&self) -> Result<tokio::fs::File, SftpError> {
        self.file
            .try_clone()
            .map(tokio::fs::File::from_std)
            .map_err(|_| uncertain())
    }
    /// A checkpointed worker has one retained writer and calls this directly.
    /// No queued native file write survives cancellation of its async future.
    pub(super) fn write_at(&self, bytes: &[u8], offset: u64) -> io::Result<usize> {
        self.file.write_at(bytes, offset)
    }
    #[cfg(unix)]
    pub(super) fn recovery_record(&self) -> Result<crate::transfer_jobs::LocalStage, SftpError> {
        self.check()?;
        Ok(crate::transfer_jobs::LocalStage {
            name: self.name.to_str().ok_or_else(uncertain)?.to_owned(),
            identity: crate::transfer_jobs::LocalIdentity::capture(&self.file)
                .map_err(|_| uncertain())?,
        })
    }
    fn sync_directory(&self) -> Result<(), SftpError> {
        if self.durable {
            self.parent.sync_all().map_err(|_| uncertain())?;
        }
        Ok(())
    }
    fn check_private(&self) -> Result<(), SftpError> {
        use std::os::unix::fs::MetadataExt;
        if self.durable
            && (self.file.metadata().map_err(|_| uncertain())?.nlink() != 1
                || !festerm_unix_security::is_current_user_only(&self.file, false)
                    .map_err(|_| uncertain())?)
        {
            return Err(uncertain());
        }
        Ok(())
    }
    fn check_parent(&self) -> Result<(), SftpError> {
        use std::os::unix::fs::MetadataExt;
        fn same(a: &File, b: &File) -> Result<bool, SftpError> {
            let a = a.metadata().map_err(|_| uncertain())?;
            let b = b.metadata().map_err(|_| uncertain())?;
            Ok(a.dev() == b.dev() && a.ino() == b.ino())
        }
        let mut current = self.root.directory().map_err(|_| uncertain())?;
        if !same(&current, &self.root_file)? {
            return Err(uncertain());
        }
        for name in &self.components {
            current =
                festerm_unix_security::open_directory_read_nofollow(&current, Path::new(name))
                    .map_err(|_| uncertain())?;
        }
        if !same(&current, &self.parent)? {
            return Err(uncertain());
        }
        Ok(())
    }
    fn check(&self) -> Result<(), SftpError> {
        self.check_parent()?;
        if !festerm_unix_security::download_file_matches(&self.parent, &self.name, &self.file)
            .map_err(|_| uncertain())?
        {
            return Err(uncertain());
        }
        self.check_private()
    }
    #[cfg(test)]
    pub(super) fn publish(
        &mut self,
        name: &str,
        authorize: impl FnOnce() -> Result<(), SftpError>,
    ) -> Result<(), SftpError> {
        self.publish_reviewed(name, None, authorize)
    }
    pub(super) fn publish_reviewed(
        &mut self,
        name: &str,
        reviewed: Option<&File>,
        authorize: impl FnOnce() -> Result<(), SftpError>,
    ) -> Result<(), SftpError> {
        path::validate_name(name)?;
        self.file
            .sync_all()
            .map_err(|_| SftpError::Io("Download could not be finished".into()))?;
        self.check()?;
        authorize()?;
        festerm_unix_security::trusted_private_storage_ancestor(&self.parent)
            .map_err(|_| uncertain())?;
        if let Some(reviewed) = reviewed {
            if !festerm_unix_security::download_file_matches(
                &self.parent,
                Path::new(name),
                reviewed,
            )
            .map_err(|_| uncertain())?
            {
                return Err(uncertain());
            }
            festerm_unix_security::replace_private_file(&self.parent, &self.name, Path::new(name))
                .map_err(|_| uncertain())?;
        } else {
            festerm_unix_security::rename_noreplace(
                &self.parent,
                &self.name,
                &self.parent,
                Path::new(name),
            )
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::AlreadyExists {
                    SftpError::AlreadyExists(
                        "Choose a different destination; existing files are preserved".into(),
                    )
                } else {
                    uncertain()
                }
            })?;
        }
        self.published = true;
        self.sync_directory()
    }
    pub(super) fn cleanup(&mut self) -> Result<(), SftpError> {
        if self.published {
            return Ok(());
        }
        festerm_unix_security::trusted_private_storage_ancestor(&self.parent)
            .map_err(|_| uncertain())?;
        self.check_private()?;
        festerm_unix_security::remove_download_file(&self.parent, &self.name, &self.file)
            .map_err(|_| uncertain())?;
        self.published = true;
        self.sync_directory()
    }

    pub(super) fn retire_checkpointed(
        &self,
        current: impl Fn() -> Result<(), SftpError>,
    ) -> Result<(), SftpError> {
        if !self.durable || self.published {
            return Err(uncertain());
        }
        festerm_unix_security::trusted_private_storage_ancestor(&self.parent)
            .map_err(|_| uncertain())?;
        self.check()?;
        current()?;
        self.check()?;
        festerm_unix_security::remove_download_file(&self.parent, &self.name, &self.file)
            .map_err(|_| uncertain())?;
        current()?;
        self.sync_directory()?;
        self.check_parent()?;
        if !festerm_unix_security::download_file_matches(&self.parent, &self.name, &self.file)
            .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
        {
            return Err(uncertain());
        }
        current()
    }
}
#[cfg(unix)]
impl Drop for Stage {
    fn drop(&mut self) {
        // A journal write can have reached disk even when its caller saw an
        // error. Only explicit, authorized retirement can release custody.
        if !self.durable {
            let _ = self.cleanup();
        }
    }
}

#[cfg(unix)]
fn open_parent(
    root: &Arc<Root>,
    directory: &str,
    expected: Option<(
        crate::transfer_jobs::LocalIdentity,
        crate::transfer_jobs::LocalIdentity,
    )>,
) -> Result<(Vec<String>, File, File), SftpError> {
    use crate::transfer_jobs::LocalIdentity;
    let components = path::local_components(directory)?
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let root_file = root.directory().map_err(|_| uncertain())?;
    let mut parent = root_file.try_clone().map_err(|_| uncertain())?;
    for name in &components {
        parent = festerm_unix_security::open_directory_read_nofollow(&parent, Path::new(name))
            .map_err(|_| uncertain())?;
    }
    festerm_unix_security::trusted_private_storage_ancestor(&parent).map_err(|_| uncertain())?;
    if let Some((expected_root, expected_parent)) = expected {
        if LocalIdentity::capture(&root_file).map_err(|_| uncertain())? != expected_root
            || LocalIdentity::capture(&parent).map_err(|_| uncertain())? != expected_parent
        {
            return Err(uncertain());
        }
    }
    Ok((components, root_file, parent))
}
#[cfg(not(unix))]
pub(super) struct Stage;
#[cfg(not(unix))]
impl Stage {
    pub(super) fn create(_: &Arc<Root>, _: &str) -> Result<Self, SftpError> {
        Err(uncertain())
    }
    pub(super) fn writer(&self) -> Result<tokio::fs::File, SftpError> {
        Err(uncertain())
    }
    pub(super) fn publish(
        &mut self,
        _: &str,
        _: impl FnOnce() -> Result<(), SftpError>,
    ) -> Result<(), SftpError> {
        Err(uncertain())
    }
    pub(super) fn cleanup(&mut self) -> Result<(), SftpError> {
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{fs, io::Write};

    #[test]
    fn checkpointed_retirement_refuses_a_stage_replaced_during_authorization() {
        use crate::transfer_jobs::LocalIdentity;
        let (_directory, root) = setup();
        let identity = LocalIdentity::capture(&root.directory().unwrap()).unwrap();
        let stage = Stage::create_private(&root, "", (identity, identity)).unwrap();
        let stage_path = root.root().join(&stage.name);
        let moved = root.root().join("original-stage");
        assert!(stage
            .retire_checkpointed(|| {
                fs::rename(&stage_path, &moved).unwrap();
                fs::write(&stage_path, b"replacement").unwrap();
                Ok(())
            })
            .is_err());
        assert_eq!(fs::read(&stage_path).unwrap(), b"replacement");
        assert_eq!(fs::read(&moved).unwrap(), b"");
    }

    #[test]
    fn checkpointed_retirement_rechecks_the_parent_and_current_authority() {
        use crate::transfer_jobs::LocalIdentity;
        let (_directory, root) = setup();
        let destination = root.root().join("target");
        fs::create_dir(&destination).unwrap();
        let expected = (
            LocalIdentity::capture(&root.directory().unwrap()).unwrap(),
            LocalIdentity::capture(&File::open(&destination).unwrap()).unwrap(),
        );
        let stage = Stage::create_private(&root, "target", expected).unwrap();
        let stage_path = destination.join(&stage.name);
        assert!(matches!(
            stage.retire_checkpointed(|| Err(SftpError::Cancelled)),
            Err(SftpError::Cancelled)
        ));
        assert!(stage_path.is_file());

        let moved = root.root().join("moved");
        fs::rename(&destination, &moved).unwrap();
        fs::create_dir(&destination).unwrap();
        fs::write(&stage_path, b"replacement").unwrap();
        assert!(stage.retire_checkpointed(|| Ok(())).is_err());
        assert_eq!(fs::read(&stage_path).unwrap(), b"replacement");
        assert!(moved.join(&stage.name).is_file());

        fs::remove_file(&stage_path).unwrap();
        fs::remove_dir(&destination).unwrap();
        fs::rename(moved, destination).unwrap();
        stage.retire_checkpointed(|| Ok(())).unwrap();
        assert!(!stage_path.exists());
    }

    #[test]
    fn reopening_private_stage_checks_identity_digest_and_cut_before_truncating() {
        use crate::transfer_jobs::{DownloadCheckpoint, LocalIdentity};
        let (_directory, root) = setup();
        let identity = LocalIdentity::capture(&root.directory().unwrap()).unwrap();
        let mut stage = Stage::create_private(&root, "", (identity, identity)).unwrap();
        stage.file.write_all(b"prefixextra").unwrap();
        stage.file.sync_all().unwrap();
        let saved = DownloadCheckpoint {
            stage: stage.recovery_record().unwrap(),
            offset: 6,
            total: 20,
            modified: Some(38),
            prefix_sha256: Sha256::digest(b"prefix").into(),
        };
        let name = root.root().join(&saved.stage.name);
        drop(stage);

        let recorded = (identity, identity);
        let reopened = Stage::reopen_private(&root, "", recorded, &saved, || Ok(())).unwrap();
        assert!(matches!(
            reopened.prepare(|| Err(SftpError::Cancelled)),
            Err(SftpError::Cancelled)
        ));
        assert_eq!(fs::read(&name).unwrap(), b"prefixextra");

        let mut bad_digest = saved.clone();
        bad_digest.prefix_sha256 = Sha256::digest(b"edited").into();
        assert!(Stage::reopen_private(&root, "", recorded, &bad_digest, || Ok(())).is_err());
        assert_eq!(fs::read(&name).unwrap(), b"prefixextra");

        let moved = root.root().join("retained");
        fs::rename(&name, &moved).unwrap();
        let mut replacement = festerm_unix_security::open_private_file(
            &root.directory().unwrap(),
            Path::new(&saved.stage.name),
            true,
        )
        .unwrap();
        replacement.write_all(b"prefixextra").unwrap();
        assert!(Stage::reopen_private(&root, "", recorded, &saved, || Ok(())).is_err());
        assert_eq!(fs::read(&name).unwrap(), b"prefixextra");
        assert_eq!(fs::read(&moved).unwrap(), b"prefixextra");
    }

    fn setup() -> (tempfile::TempDir, Arc<Root>) {
        let root = tempfile::tempdir().unwrap();
        let local = Root::open(root.path()).unwrap();
        (root, local)
    }
    #[test]
    fn download_stage_rejects_canonical_root_replaced_with_symlink_before_create() {
        use std::os::unix::fs::symlink;
        let base = tempfile::tempdir().unwrap();
        let documents = base.path().join("Documents");
        let outside = base.path().join("outside");
        fs::create_dir(&documents).unwrap();
        fs::create_dir(&outside).unwrap();
        let local = Root::open(&documents).unwrap();
        fs::rename(&documents, base.path().join("original-Documents")).unwrap();
        symlink(&outside, &documents).unwrap();
        assert!(
            Stage::create(&local, "").is_err(),
            "a replaced canonical root is not a new admission baseline"
        );
        assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
    }
    #[test]
    fn download_stage_refuses_parent_that_becomes_foreign_writable_before_publish() {
        use std::os::unix::fs::PermissionsExt;
        let (root, local) = setup();
        let original = fs::metadata(root.path()).unwrap().permissions();
        let mut stage = Stage::create(&local, "").unwrap();
        stage.file.write_all(b"public download").unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o777)).unwrap();
        let result = stage.publish("final", || Ok(()));
        fs::set_permissions(root.path(), original).unwrap();
        assert!(
            result.is_err(),
            "unchanged identity cannot authorize a newly writable parent"
        );
        assert!(!root.path().join("final").exists());
        stage.cleanup().unwrap();
    }

    #[test]
    fn download_stage_never_removes_a_replacement_partial() {
        let (root, local) = setup();
        let mut stage = Stage::create(&local, "").unwrap();
        let name = stage.name.clone();
        fs::rename(
            root.path().join(&name),
            root.path().join("retained-original"),
        )
        .unwrap();
        fs::write(root.path().join(&name), b"replacement").unwrap();
        assert!(stage.cleanup().is_err());
        assert!(stage.publish("final", || Ok(())).is_err());
        drop(stage);
        assert_eq!(fs::read(root.path().join(name)).unwrap(), b"replacement");
        assert!(root.path().join("retained-original").exists());
        assert!(!root.path().join("final").exists());
    }
    #[test]
    fn download_stage_parent_replacement_refuses_publication_and_cleans_only_retained_file() {
        let (root, local) = setup();
        fs::create_dir(root.path().join("target")).unwrap();
        let mut stage = Stage::create(&local, "target").unwrap();
        let name = stage.name.clone();
        fs::rename(root.path().join("target"), root.path().join("old-target")).unwrap();
        fs::create_dir(root.path().join("target")).unwrap();
        fs::write(root.path().join("target").join(&name), b"replacement").unwrap();
        assert!(stage.publish("final", || Ok(())).is_err());
        stage.cleanup().unwrap();
        assert_eq!(
            fs::read(root.path().join("target").join(&name)).unwrap(),
            b"replacement"
        );
        assert!(!root.path().join("old-target").join(name).exists());
        assert!(!root.path().join("target/final").exists());
    }
    #[test]
    fn download_stage_no_clobber_and_authority_cutover_preserve_originals() {
        let (root, local) = setup();
        fs::write(root.path().join("final"), b"original").unwrap();
        let mut stage = Stage::create(&local, "").unwrap();
        stage.file.write_all(b"public download").unwrap();
        assert!(stage.publish("final", || Ok(())).is_err());
        stage.cleanup().unwrap();
        assert_eq!(fs::read(root.path().join("final")).unwrap(), b"original");
        let mut stage = Stage::create(&local, "").unwrap();
        assert!(stage.publish("new", || Err(SftpError::Cancelled)).is_err());
        stage.cleanup().unwrap();
        assert!(!root.path().join("new").exists());
        let mut stage = Stage::create(&local, "").unwrap();
        stage.file.write_all(b"public download").unwrap();
        stage.publish("new", || Ok(())).unwrap();
        assert_eq!(
            fs::read(root.path().join("new")).unwrap(),
            b"public download"
        );
    }
}
