use super::check_download_current as check_current;
use super::publication::{Observed, Publication};
use crate::{path, CancelToken, DownloadResume, Result, SftpError, TransferPublicationObserver};
use festerm_unix_security as native;
use sha2::{Digest, Sha256};
use std::{
    fs::{File, Metadata},
    io,
    os::unix::fs::{FileExt, MetadataExt},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, UNIX_EPOCH},
};

pub(super) struct Stage {
    root_path: PathBuf,
    relative: String,
    root: File,
    parent: File,
    name: String,
    file: File,
    registration_started: AtomicBool,
    preserve_unsettled: bool,
    leaf_gone: AtomicBool,
    // Keep native Save exclusion for all owned mutations, including cleanup
    // that outlives the async caller. Drop runs before releasing the permit.
    _admission: Mutex<Option<Box<dyn Send>>>,
}

impl Stage {
    pub(super) fn create(
        root_path: &Path,
        relative: &str,
        observer: &dyn TransferPublicationObserver,
        admission: Option<Box<dyn Send>>,
    ) -> Result<Self> {
        let (root, parent) = open_destination(root_path, relative)?;
        observer.check_local_destination(&root, &parent)?;
        observer.check_current()?;
        for _ in 0..8 {
            let name = private_stage_name()?;
            match native::open_private_file(&parent, Path::new(&name), true) {
                Ok(file) => {
                    return Ok(Self {
                        root_path: root_path.to_owned(),
                        relative: relative.to_owned(),
                        root,
                        parent,
                        name,
                        file,
                        registration_started: AtomicBool::new(false),
                        preserve_unsettled: false,
                        leaf_gone: AtomicBool::new(false),
                        _admission: Mutex::new(admission),
                    })
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(local_error(&error)),
            }
        }
        Err(SftpError::Io(
            "could not create a unique download stage".into(),
        ))
    }

    pub(super) fn open_recorded(
        root_path: &Path,
        relative: &str,
        resume: &DownloadResume,
        observer: &dyn TransferPublicationObserver,
        admission: Option<Box<dyn Send>>,
    ) -> Result<Self> {
        if !valid_stage_name(&resume.name) || resume.offset == 0 || resume.offset > resume.total {
            return Err(changed_stage());
        }
        observer.check_current()?;
        let (root, parent) = open_destination(root_path, relative)?;
        observer.check_local_destination(&root, &parent)?;
        let file = native::open_private_file(&parent, Path::new(&resume.name), false)
            .map_err(|error| local_error(&error))?;
        let stage = Self {
            root_path: root_path.to_owned(),
            relative: relative.to_owned(),
            root,
            parent,
            name: resume.name.clone(),
            file,
            registration_started: AtomicBool::new(true),
            preserve_unsettled: true,
            leaf_gone: AtomicBool::new(false),
            _admission: Mutex::new(admission),
        };
        let _ = stage.verify_record(resume)?;
        Ok(stage)
    }

    fn verify_record(&self, resume: &DownloadResume) -> Result<Metadata> {
        let metadata = self.file.metadata().map_err(|error| local_error(&error))?;
        if metadata.dev() != resume.device
            || metadata.ino() != resume.inode
            || metadata.len() < resume.offset
            || metadata.len() > resume.total
            || !self.matches_parent_and_stage()?
        {
            return Err(changed_stage());
        }
        Ok(metadata)
    }

    pub(super) async fn verify_prefix(
        self: &Arc<Self>,
        resume: &DownloadResume,
        observer: &Arc<dyn TransferPublicationObserver>,
        cancel: &CancelToken,
    ) -> Result<(Metadata, Sha256)> {
        let pending = Arc::clone(self);
        let resume = resume.clone();
        let observer = Arc::clone(observer);
        let cancel = cancel.clone();
        tokio::task::spawn_blocking(move || {
            if cancel.is_cancelled() {
                return Err(SftpError::Cancelled);
            }
            observer.check_current()?;
            let before = pending.verify_record(&resume)?;
            let mut hash = Sha256::new();
            let mut buffer = vec![0; 64 * 1024];
            let mut offset = 0;
            while offset < resume.offset {
                if cancel.is_cancelled() {
                    return Err(SftpError::Cancelled);
                }
                observer.check_current()?;
                let length = (resume.offset - offset).min(buffer.len() as u64) as usize;
                let bytes = &mut buffer[..length];
                pending
                    .file
                    .read_exact_at(bytes, offset)
                    .map_err(|error| local_error(&error))?;
                hash.update(bytes);
                offset += length as u64;
            }
            observer.check_current()?;
            let after = pending.verify_record(&resume)?;
            if !same_contents_stamp(&before, &after)
                || <[u8; 32]>::from(hash.clone().finalize()) != resume.prefix_sha256
            {
                return Err(changed_stage());
            }
            Ok((after, hash))
        })
        .await
        .map_err(|_| SftpError::Io("download prefix verification task ended".into()))?
    }

    pub(super) async fn adopt(
        self: &Arc<Self>,
        resume: &DownloadResume,
        verified: Metadata,
        observer: &Arc<dyn TransferPublicationObserver>,
        cancel: &CancelToken,
    ) -> Result<()> {
        observer.check_current()?;
        observer.download_adopted(resume, &self.file).await?;
        let pending = Arc::clone(self);
        let resume = resume.clone();
        let observer = Arc::clone(observer);
        let cancel = cancel.clone();
        let offset = resume.offset;
        tokio::task::spawn_blocking(move || {
            check_current(observer.as_ref(), &cancel)?;
            let current = pending.verify_record(&resume)?;
            if !same_contents_stamp(&verified, &current) {
                return Err(changed_stage());
            }
            observer.check_local_destination(&pending.root, &pending.parent)?;
            check_current(observer.as_ref(), &cancel)?;
            if current.len() > offset {
                pending
                    .file
                    .set_len(offset)
                    .map_err(|error| local_error(&error))?;
            }
            Ok(())
        })
        .await
        .map_err(|_| SftpError::Io("download stage adoption task ended".into()))?
    }

    async fn write_chunk(
        self: &Arc<Self>,
        bytes: Vec<u8>,
        offset: u64,
        observer: &Arc<dyn TransferPublicationObserver>,
        cancel: &CancelToken,
    ) -> Result<Vec<u8>> {
        // The native mutation permit belongs to the retained stage, even if
        // the attempt has stopped waiting on this blocking operation.
        let pending = Arc::clone(self);
        let observer = Arc::clone(observer);
        let cancel = cancel.clone();
        tokio::task::spawn_blocking(move || {
            check_current(observer.as_ref(), &cancel)?;
            let metadata = pending
                .file
                .metadata()
                .map_err(|error| local_error(&error))?;
            if metadata.len() != offset || !pending.matches_parent_and_stage()? {
                return Err(changed_stage());
            }
            check_current(observer.as_ref(), &cancel)?;
            pending
                .file
                .write_all_at(&bytes, offset)
                .map_err(|error| local_error(&error))?;
            Ok(bytes)
        })
        .await
        .map_err(|_| SftpError::Io("download stage write task ended".into()))?
    }

    pub(super) fn retain(&self, observer: &dyn TransferPublicationObserver) -> bool {
        observer.retain_download_partial(&self.name, &self.file)
    }

    pub(super) fn preserving_unsettled(mut self) -> Self {
        self.preserve_unsettled = true;
        self
    }

    pub(super) async fn record(
        self: &Arc<Self>,
        observer: Arc<dyn TransferPublicationObserver>,
    ) -> Result<()> {
        let pending = Arc::clone(self);
        let current = Arc::clone(&observer);
        tokio::task::spawn_blocking(move || {
            current.check_current()?;
            pending
                .file
                .sync_all()
                .and_then(|()| pending.parent.sync_all())
                .map_err(|error| local_error(&error))
        })
        .await
        .map_err(|_| SftpError::Io("download stage sync task ended".into()))??;
        self.registration_started.store(true, Ordering::Release);
        observer.local_stage_created(&self.name, &self.file).await
    }

    pub(super) async fn retire(
        self: &Arc<Self>,
        observer: Arc<dyn TransferPublicationObserver>,
    ) -> Result<()> {
        let pending = Arc::clone(self);
        let current = Arc::clone(&observer);
        tokio::task::spawn_blocking(move || {
            current.check_current()?;
            if pending.preserve_unsettled && !pending.matches_parent_and_stage()? {
                return Err(changed_stage());
            }
            current.check_current()?;
            pending.remove_owned_name()
        })
        .await
        .map_err(|_| SftpError::Io("download stage cleanup task ended".into()))??;
        if self.registration_started.load(Ordering::Acquire) {
            observer.local_stage_removed(&self.name, &self.file).await?;
        }
        Ok(())
    }

    pub(super) fn writer(&self) -> Result<tokio::fs::File> {
        self.file
            .try_clone()
            .map(tokio::fs::File::from_std)
            .map_err(|error| local_error(&error))
    }

    pub(super) async fn publish(
        self: &Arc<Self>,
        file: tokio::fs::File,
        modified: Option<i64>,
        name: &str,
        publication: &Publication<'_>,
        cancel: &CancelToken,
    ) -> Result<()> {
        let file = file.into_std().await;
        let pending = Arc::clone(self);
        let observer = Arc::clone(&publication.observer);
        let sync_cancel = cancel.clone();
        tokio::task::spawn_blocking(move || {
            check_current(observer.as_ref(), &sync_cancel)?;
            if pending.preserve_unsettled && !pending.matches_parent_and_stage()? {
                return Err(changed_stage());
            }
            check_current(observer.as_ref(), &sync_cancel)?;
            if let Some(seconds) = modified.and_then(|time| u64::try_from(time).ok()) {
                let _ = file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds));
            }
            check_current(observer.as_ref(), &sync_cancel)?;
            file.sync_all().map_err(|error| local_error(&error))
        })
        .await
        .map_err(|_| SftpError::Io("download stage sync task ended".into()))??;
        let target = PathBuf::from(name);
        let cancel_for_publish = cancel.clone();
        let observer = Arc::clone(&publication.observer);
        let pending = Arc::clone(self);
        publication
            .commit(name, cancel, async move {
                tokio::task::spawn_blocking(move || {
                    pending.commit(&target, &cancel_for_publish, observer.as_ref())
                })
                .await
                .unwrap_or(Observed::Uncertain)
            })
            .await
    }

    fn matches_parent_and_stage(&self) -> Result<bool> {
        let (root, parent) = open_destination(&self.root_path, &self.relative)?;
        let matches = || {
            Ok(same_directory(&root, &self.root)?
                && same_directory(&parent, &self.parent)?
                && native::is_current_user_only(&self.file, false)?
                && native::download_file_matches(&self.parent, Path::new(&self.name), &self.file)?)
        };
        matches().map_err(|error| local_error(&error))
    }

    fn commit(
        &self,
        target: &Path,
        cancel: &CancelToken,
        observer: &dyn TransferPublicationObserver,
    ) -> Observed {
        if !self.matches_parent_and_stage().is_ok_and(|matches| matches) {
            return Observed::Refused(SftpError::PermissionDenied(
                "download stage or destination changed".into(),
            ));
        }
        if cancel.is_cancelled() {
            return Observed::Refused(SftpError::Cancelled);
        }
        if let Err(error) = observer
            .check_local_destination(&self.root, &self.parent)
            .and_then(|()| observer.check_current())
        {
            return Observed::Refused(error);
        }
        match native::rename_noreplace(&self.parent, Path::new(&self.name), &self.parent, target) {
            Ok(()) => self.leaf_gone.store(true, Ordering::Release),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Observed::Refused(SftpError::AlreadyExists("download destination".into()));
            }
            Err(error) if error.kind() == io::ErrorKind::Unsupported => {
                return Observed::Refused(SftpError::Unsupported(
                    "durable no-clobber download publication is unavailable".into(),
                ));
            }
            Err(_) => return Observed::Uncertain,
        }
        if self.parent.sync_all().is_ok()
            && self.name_is_absent()
            && native::download_file_matches(&self.parent, target, &self.file)
                .is_ok_and(|matches| matches)
        {
            Observed::Published
        } else {
            Observed::Uncertain
        }
    }

    fn name_is_absent(&self) -> bool {
        native::download_file_matches(&self.parent, Path::new(&self.name), &self.file)
            .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
    }

    fn remove_owned_name(&self) -> Result<()> {
        if !self.leaf_gone.load(Ordering::Acquire) {
            native::remove_download_file(&self.parent, Path::new(&self.name), &self.file)
                .map_err(|error| local_error(&error))?;
            self.leaf_gone.store(true, Ordering::Release);
        }
        self.parent
            .sync_all()
            .map_err(|error| local_error(&error))?;
        if !self.name_is_absent() {
            return Err(SftpError::PermissionDenied(
                "download stage cleanup could not be verified".into(),
            ));
        }
        Ok(())
    }
}

pub(super) struct PrefixRecorder<'a> {
    stage: &'a Arc<Stage>,
    observer: &'a Arc<dyn TransferPublicationObserver>,
    total: u64,
    modified: Option<i64>,
    hash: Sha256,
    saved: u64,
    last_sync: Instant,
}

impl<'a> PrefixRecorder<'a> {
    pub(super) fn new(
        stage: &'a Arc<Stage>,
        observer: &'a Arc<dyn TransferPublicationObserver>,
        source: (u64, Option<i64>),
        offset: u64,
        hash: Sha256,
    ) -> Self {
        Self {
            stage,
            observer,
            total: source.0,
            modified: source.1,
            hash,
            saved: offset,
            last_sync: Instant::now(),
        }
    }

    pub(super) fn observer(&self) -> Arc<dyn TransferPublicationObserver> {
        Arc::clone(self.observer)
    }

    pub(super) async fn write(
        &mut self,
        bytes: Vec<u8>,
        offset: u64,
        cancel: &CancelToken,
    ) -> Result<()> {
        let bytes = self
            .stage
            .write_chunk(bytes, offset, self.observer, cancel)
            .await?;
        let offset = offset + bytes.len() as u64;
        self.hash.update(&bytes);
        if self.saved == 0
            || offset == self.total
            || offset - self.saved >= 1024 * 1024
            || self.last_sync.elapsed() >= Duration::from_secs(2)
        {
            check_current(self.observer.as_ref(), cancel)?;
            let pending = Arc::clone(self.stage);
            let observer = Arc::clone(self.observer);
            let sync_cancel = cancel.clone();
            let resume = tokio::task::spawn_blocking(move || {
                check_current(observer.as_ref(), &sync_cancel)?;
                pending
                    .file
                    .sync_data()
                    .map_err(|error| local_error(&error))?;
                let metadata = pending
                    .file
                    .metadata()
                    .map_err(|error| local_error(&error))?;
                if metadata.len() != offset || !pending.matches_parent_and_stage()? {
                    return Err(changed_stage());
                }
                Ok((metadata.dev(), metadata.ino()))
            })
            .await
            .map_err(|_| SftpError::Io("download prefix sync task ended".into()))??;
            check_current(self.observer.as_ref(), cancel)?;
            self.observer
                .download_prefix_synced(
                    &DownloadResume {
                        name: self.stage.name.clone(),
                        device: resume.0,
                        inode: resume.1,
                        offset,
                        total: self.total,
                        modified: self.modified,
                        prefix_sha256: self.hash.clone().finalize().into(),
                    },
                    &self.stage.file,
                )
                .await?;
            self.saved = offset;
            self.last_sync = Instant::now();
        }
        Ok(())
    }
}

fn same_contents_stamp(before: &Metadata, after: &Metadata) -> bool {
    before.len() == after.len()
        && before.mtime() == after.mtime()
        && before.mtime_nsec() == after.mtime_nsec()
        && before.ctime() == after.ctime()
        && before.ctime_nsec() == after.ctime_nsec()
}

fn changed_stage() -> SftpError {
    SftpError::PermissionDenied("local download stage changed".into())
}

impl Drop for Stage {
    fn drop(&mut self) {
        // Once the observer may have journaled this file, leave custody
        // intact if async cleanup was interrupted before verifying removal.
        if !self.preserve_unsettled
            && !self.registration_started.load(Ordering::Acquire)
            && !self.leaf_gone.load(Ordering::Acquire)
        {
            let _ = self.remove_owned_name();
        }
    }
}

fn private_stage_name() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|_| SftpError::Io("secure transfer stage name unavailable".into()))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!(
        ".festerm-{}-{}-{}-{}-{}.part",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

fn valid_stage_name(name: &str) -> bool {
    let Some(id) = name
        .strip_prefix(".festerm-")
        .and_then(|name| name.strip_suffix(".part"))
    else {
        return false;
    };
    id.len() == 36
        && id.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn local_error(error: &io::Error) -> SftpError {
    SftpError::from_io(error, "local download stage")
}

fn open_destination(root_path: &Path, relative: &str) -> Result<(File, File)> {
    let components = path::local_components(relative)?;
    let opened = || {
        let root = native::open_absolute_directory_read_nofollow(root_path)?;
        native::trusted_private_storage_ancestor(&root)?;
        let mut parent = root.try_clone()?;
        for component in components {
            parent = native::open_directory_read_nofollow(&parent, Path::new(component))?;
            native::trusted_private_storage_ancestor(&parent)?;
        }
        Ok((root, parent))
    };
    opened().map_err(|error| local_error(&error))
}

fn same_directory(first: &File, second: &File) -> io::Result<bool> {
    let first = first.metadata()?;
    let second = second.metadata()?;
    Ok(first.dev() == second.dev() && first.ino() == second.ino())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction, Entry, TransferPublicationCheckpoint, TransferPublicationOutcome};
    use std::{future::Future, os::unix::fs::DirBuilderExt, pin::Pin, sync::Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::sync::oneshot;

    struct BlockedCheck {
        started: oneshot::Sender<()>,
        proceed: std::sync::mpsc::Receiver<()>,
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let path = std::env::temp_dir()
                .canonicalize()
                .unwrap()
                .join(private_stage_name().unwrap());
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(&path)
                .unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct Journal<F> {
        events: Mutex<Vec<TransferPublicationCheckpoint>>,
        stage: Mutex<Option<(String, u64, u64)>>,
        root: File,
        parent: File,
        refuse_stage: AtomicBool,
        authority_revoked: AtomicBool,
        blocked_check: Mutex<Option<BlockedCheck>>,
        acknowledge: F,
    }

    impl<F> Journal<F> {
        fn new(root: &Path, relative: &str, acknowledge: F) -> Arc<Self> {
            let (root, parent) = open_destination(root, relative).unwrap();
            Arc::new(Self {
                events: Mutex::new(Vec::new()),
                stage: Mutex::new(None),
                root,
                parent,
                refuse_stage: AtomicBool::new(false),
                authority_revoked: AtomicBool::new(false),
                blocked_check: Mutex::new(None),
                acknowledge,
            })
        }
    }

    impl<F> TransferPublicationObserver for Journal<F>
    where
        F: Fn(&TransferPublicationCheckpoint) -> Result<()> + Send + Sync + 'static,
    {
        fn check_current(&self) -> Result<()> {
            if self.authority_revoked.load(Ordering::Acquire) {
                return Err(SftpError::Cancelled);
            }
            let blocked = self.blocked_check.lock().unwrap().take();
            if let Some(blocked) = blocked {
                let _ = blocked.started.send(());
                blocked
                    .proceed
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap();
            }
            Ok(())
        }
        fn check_local_source(&self, _: &File) -> Result<()> {
            unreachable!("download has no local source")
        }
        fn check_remote_source(&self, _: &Entry) -> Result<()> {
            Ok(())
        }
        fn stage_begin(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>> {
            Box::pin(async move {
                if self.refuse_stage.load(Ordering::Acquire) {
                    Err(SftpError::Io("stage intent refused".into()))
                } else {
                    Ok(())
                }
            })
        }
        fn check_local_destination(&self, root: &File, parent: &File) -> Result<()> {
            if same_directory(&self.root, root).unwrap()
                && same_directory(&self.parent, parent).unwrap()
            {
                Ok(())
            } else {
                Err(SftpError::PermissionDenied(
                    "admitted destination changed".into(),
                ))
            }
        }

        fn local_stage_created<'a>(
            &'a self,
            name: &'a str,
            file: &'a File,
        ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
            Box::pin(async move {
                let metadata = file.metadata().unwrap();
                assert_eq!(metadata.len(), 0);
                assert!(native::is_current_user_only(file, false).unwrap());
                assert!(
                    native::download_file_matches(&self.parent, Path::new(name), file).unwrap()
                );
                assert_eq!(
                    name.strip_prefix(".festerm-")
                        .unwrap()
                        .strip_suffix(".part")
                        .unwrap()
                        .len(),
                    36
                );
                *self.stage.lock().unwrap() =
                    Some((name.to_owned(), metadata.dev(), metadata.ino()));
                Ok(())
            })
        }

        fn local_stage_removed<'a>(
            &'a self,
            name: &'a str,
            file: &'a File,
        ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
            Box::pin(async move {
                let metadata = file.metadata().unwrap();
                assert_eq!(
                    self.stage.lock().unwrap().take(),
                    Some((name.to_owned(), metadata.dev(), metadata.ino()))
                );
                assert_eq!(
                    native::download_file_matches(&self.parent, Path::new(name), file)
                        .unwrap_err()
                        .kind(),
                    io::ErrorKind::NotFound
                );
                Ok(())
            })
        }

        fn checkpoint(
            &self,
            checkpoint: TransferPublicationCheckpoint,
        ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>> {
            self.events.lock().unwrap().push(checkpoint.clone());
            Box::pin(std::future::ready((self.acknowledge)(&checkpoint)))
        }
    }

    #[tokio::test]
    async fn adopts_synced_prefix_and_truncates_only_uncommitted_tail() {
        let scratch = Scratch::new();
        let journal: Arc<dyn TransferPublicationObserver> =
            Journal::new(&scratch.0, "", |_: &TransferPublicationCheckpoint| Ok(()));
        let stage = Arc::new(Stage::create(&scratch.0, "", journal.as_ref(), None).unwrap());
        stage.record(journal.clone()).await.unwrap();
        let mut writer = stage.writer().unwrap();
        writer.write_all(b"0129aB?tail").await.unwrap();
        writer.flush().await.unwrap();
        writer.sync_data().await.unwrap();
        let stamp = stage.file.metadata().unwrap();
        let resume = DownloadResume {
            name: stage.name.clone(),
            device: stamp.dev(),
            inode: stamp.ino(),
            offset: 7,
            total: 13,
            modified: None,
            prefix_sha256: Sha256::digest(b"0129aB?").into(),
        };
        drop(writer);
        drop(stage);

        let over_total = DownloadResume {
            total: 9,
            ..resume.clone()
        };
        assert!(matches!(
            Stage::open_recorded(&scratch.0, "", &over_total, journal.as_ref(), None),
            Err(SftpError::PermissionDenied(_))
        ));
        assert_eq!(
            std::fs::read(scratch.0.join(&resume.name)).unwrap(),
            b"0129aB?tail"
        );

        let stage = Arc::new(
            Stage::open_recorded(&scratch.0, "", &resume, journal.as_ref(), None).unwrap(),
        );
        let cancel = CancelToken::new();
        let mut wrong_prefix = resume.clone();
        wrong_prefix.prefix_sha256[0] ^= 1;
        assert!(stage
            .verify_prefix(&wrong_prefix, &journal, &cancel)
            .await
            .is_err());
        assert_eq!(stage.file.metadata().unwrap().len(), stamp.len());

        let other_name = scratch.0.join("unexpected-hardlink");
        std::fs::hard_link(scratch.0.join(&resume.name), &other_name).unwrap();
        assert!(Stage::open_recorded(&scratch.0, "", &resume, journal.as_ref(), None).is_err());
        assert!(stage
            .verify_prefix(&resume, &journal, &cancel)
            .await
            .is_err());
        std::fs::remove_file(other_name).unwrap();

        let (verified, mut hash) = stage
            .verify_prefix(&resume, &journal, &cancel)
            .await
            .unwrap();
        stage
            .adopt(&resume, verified, &journal, &cancel)
            .await
            .unwrap();
        assert_eq!(stage.file.metadata().unwrap().len(), resume.offset);
        let written = stage
            .write_chunk(b"+Xy_9z".to_vec(), resume.offset, &journal, &cancel)
            .await
            .unwrap();
        hash.update(written);
        assert_eq!(
            std::fs::read(scratch.0.join(&resume.name)).unwrap(),
            b"0129aB?+Xy_9z"
        );
        assert_eq!(hash.finalize(), Sha256::digest(b"0129aB?+Xy_9z"));

        let moved = scratch.0.join("moved-stage");
        let previous = scratch.0.join(&resume.name);
        std::fs::rename(&previous, &moved).unwrap();
        std::os::unix::fs::symlink(&moved, &previous).unwrap();
        assert!(Stage::open_recorded(&scratch.0, "", &resume, journal.as_ref(), None).is_err());
        assert_eq!(std::fs::read(moved).unwrap(), b"0129aB?+Xy_9z");
    }

    #[tokio::test]
    async fn queued_read_never_reaches_wire_after_authority_or_manager_cancellation() {
        use super::super::spawn_download_read;
        use russh_sftp::client::RawSftpSession;

        let scratch = Scratch::new();
        let journal = Journal::new(&scratch.0, "", |_: &TransferPublicationCheckpoint| Ok(()));
        let (transport, mut server) = tokio::io::duplex(128);
        let raw = Arc::new(RawSftpSession::new(transport));

        // The single-threaded runtime has not polled the spawned READ when the
        // test cuts authority or cancels the manager before joining it.
        for revoke in [true, false] {
            let cancel = CancelToken::new();
            let queued = spawn_download_read(
                raw.clone(),
                "held".into(),
                7,
                4,
                Some((journal.clone(), cancel.clone())),
            );
            if revoke {
                journal.authority_revoked.store(true, Ordering::Release);
            } else {
                cancel.cancel();
            }
            assert!(matches!(queued.await.unwrap(), Err(SftpError::Cancelled)));
            journal.authority_revoked.store(false, Ordering::Release);
        }
        assert!(
            tokio::time::timeout(Duration::from_millis(50), server.read_u8())
                .await
                .is_err()
        );

        let foreground = spawn_download_read(raw, "held".into(), 7, 4, None);
        tokio::time::timeout(Duration::from_secs(1), async {
            assert!(server.read_u32().await.unwrap() > 0);
            assert_eq!(server.read_u8().await.unwrap(), 5); // SSH_FXP_READ
        })
        .await
        .unwrap();
        foreground.abort();
    }

    #[tokio::test]
    async fn abandoned_positional_write_retains_native_stage_admission_until_settled() {
        struct NotifyRelease(Option<oneshot::Sender<()>>);
        impl Drop for NotifyRelease {
            fn drop(&mut self) {
                let _ = self.0.take().unwrap().send(());
            }
        }

        let scratch = Scratch::new();
        let journal = Journal::new(&scratch.0, "", |_: &TransferPublicationCheckpoint| Ok(()));
        let (released, mut release_ack) = oneshot::channel();
        let stage = Arc::new(
            Stage::create(
                &scratch.0,
                "",
                journal.as_ref(),
                Some(Box::new(NotifyRelease(Some(released)))),
            )
            .unwrap()
            .preserving_unsettled(),
        );
        let path = scratch.0.join(&stage.name);
        let (started, start_ack) = oneshot::channel();
        let (resume, proceed) = std::sync::mpsc::channel();
        *journal.blocked_check.lock().unwrap() = Some(BlockedCheck { started, proceed });
        let observer: Arc<dyn TransferPublicationObserver> = journal;
        let cancel = CancelToken::new();
        let cut = cancel.clone();
        let waiter = tokio::spawn(async move {
            stage
                .write_chunk(vec![1, 2, 3], 0, &observer, &cancel)
                .await
        });

        tokio::time::timeout(Duration::from_secs(5), start_ack)
            .await
            .unwrap()
            .unwrap();
        cut.cancel();
        waiter.abort();
        assert!(waiter.await.unwrap_err().is_cancelled());
        assert!(matches!(
            release_ack.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ));
        resume.send(()).unwrap();
        tokio::time::timeout(Duration::from_secs(5), release_ack)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(std::fs::metadata(path).unwrap().len(), 0);
    }

    async fn staged_download(
        scratch: &Scratch,
        observer: Arc<dyn TransferPublicationObserver>,
    ) -> Result<()> {
        Publication {
            observer: Arc::clone(&observer),
            direction: Direction::Download,
            destination_dir: "",
        }
        .begin_stage(&CancelToken::new())
        .await?;
        let stage = Arc::new(Stage::create(&scratch.0, "", observer.as_ref(), None)?);
        stage.record(observer.clone()).await?;
        let mut file = stage.writer()?;
        file.write_all(b"from server").await.unwrap();
        file.flush().await.unwrap();
        let result = stage
            .publish(
                file,
                None,
                "admitted.txt",
                &Publication {
                    observer: Arc::clone(&observer),
                    direction: Direction::Download,
                    destination_dir: "",
                },
                &CancelToken::new(),
            )
            .await;
        if result.is_err() {
            let _ = stage.retire(observer.clone()).await;
        }
        result
    }

    #[tokio::test]
    async fn refused_preallocation_checkpoint_creates_no_stage() {
        let scratch = Scratch::new();
        let journal = Journal::new(&scratch.0, "", |_: &TransferPublicationCheckpoint| Ok(()));
        journal.refuse_stage.store(true, Ordering::Release);
        assert_eq!(
            staged_download(&scratch, journal.clone()).await,
            Err(SftpError::Io("stage intent refused".into()))
        );
        assert!(journal.stage.lock().unwrap().is_none());
        assert!(journal.events.lock().unwrap().is_empty());
        assert_eq!(std::fs::read_dir(&scratch.0).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn intent_failure_leaves_no_published_or_partial_file() {
        let scratch = Scratch::new();
        let journal = Journal::new(&scratch.0, "", |_: &TransferPublicationCheckpoint| {
            Err(SftpError::Io("journal acknowledgement lost".into()))
        });
        assert_eq!(
            staged_download(&scratch, journal.clone()).await,
            Err(SftpError::PublicationUncertain)
        );
        assert_eq!(journal.events.lock().unwrap().len(), 1);
        assert!(journal.stage.lock().unwrap().is_none());
        assert_eq!(std::fs::read_dir(&scratch.0).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn dropping_a_recorded_stage_preserves_it_for_recovery() {
        let scratch = Scratch::new();
        let journal = Journal::new(&scratch.0, "", |_: &TransferPublicationCheckpoint| Ok(()));
        let stage = Arc::new(Stage::create(&scratch.0, "", journal.as_ref(), None).unwrap());
        stage.record(journal.clone()).await.unwrap();
        let name = stage.name.clone();
        let identity = stage.file.metadata().unwrap();
        drop(stage);
        let retained = std::fs::metadata(scratch.0.join(&name)).unwrap();
        assert_eq!(retained.dev(), identity.dev());
        assert_eq!(retained.ino(), identity.ino());
        assert_eq!(
            *journal.stage.lock().unwrap(),
            Some((name, retained.dev(), retained.ino()))
        );
    }

    #[tokio::test]
    async fn stage_retirement_keeps_the_native_mutation_permit() {
        struct Permit(Arc<AtomicBool>);

        impl Drop for Permit {
            fn drop(&mut self) {
                self.0.store(false, Ordering::Release);
            }
        }

        let scratch = Scratch::new();
        let journal = Journal::new(&scratch.0, "", |_: &TransferPublicationCheckpoint| Ok(()));
        let held = Arc::new(AtomicBool::new(true));
        let stage = Arc::new(
            Stage::create(
                &scratch.0,
                "",
                journal.as_ref(),
                Some(Box::new(Permit(held.clone()))),
            )
            .unwrap(),
        );
        stage.record(journal.clone()).await.unwrap();
        let cleanup = Arc::clone(&stage);
        drop(stage);
        assert!(held.load(Ordering::Acquire));
        cleanup.retire(journal.clone()).await.unwrap();
        assert!(held.load(Ordering::Acquire));
        assert!(journal.stage.lock().unwrap().is_none());
        assert_eq!(std::fs::read_dir(&scratch.0).unwrap().count(), 0);
        drop(cleanup);
        assert!(!held.load(Ordering::Acquire));
    }

    #[tokio::test]
    async fn result_failure_is_uncertain_and_preserves_the_published_bytes() {
        let scratch = Scratch::new();
        let target = scratch.0.join("admitted.txt");
        let captured_target = target.clone();
        let journal = Journal::new(
            &scratch.0,
            "",
            move |event: &TransferPublicationCheckpoint| match event {
                TransferPublicationCheckpoint::Intent(_) => {
                    assert!(!captured_target.exists());
                    Ok(())
                }
                TransferPublicationCheckpoint::Result { outcome, .. } => {
                    assert_eq!(*outcome, TransferPublicationOutcome::Published);
                    assert_eq!(std::fs::read(&captured_target).unwrap(), b"from server");
                    Err(SftpError::Io("journal acknowledgement lost".into()))
                }
            },
        );
        assert_eq!(
            staged_download(&scratch, journal).await,
            Err(SftpError::PublicationUncertain)
        );
        assert_eq!(std::fs::read(&target).unwrap(), b"from server");
        assert_eq!(std::fs::read_dir(&scratch.0).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn late_collision_refuses_without_replacing_or_trying_a_second_name() {
        let scratch = Scratch::new();
        let target = scratch.0.join("admitted.txt");
        let captured_target = target.clone();
        let journal = Journal::new(
            &scratch.0,
            "",
            move |event: &TransferPublicationCheckpoint| {
                if matches!(event, TransferPublicationCheckpoint::Intent(_)) {
                    std::fs::write(&captured_target, b"other writer").unwrap();
                }
                Ok(())
            },
        );
        assert!(matches!(
            staged_download(&scratch, journal.clone()).await,
            Err(SftpError::AlreadyExists(_))
        ));
        assert_eq!(std::fs::read(&target).unwrap(), b"other writer");
        assert_eq!(std::fs::read_dir(&scratch.0).unwrap().count(), 1);
        assert!(matches!(
            journal.events.lock().unwrap().as_slice(),
            [
                TransferPublicationCheckpoint::Intent(_),
                TransferPublicationCheckpoint::Result {
                    outcome: TransferPublicationOutcome::Refused,
                    ..
                },
            ]
        ));
    }

    #[test]
    fn replacement_parent_is_rejected_before_any_stage_is_created() {
        let scratch = Scratch::new();
        let chosen = scratch.0.join("chosen");
        let displaced = scratch.0.join("displaced");
        std::fs::create_dir(&chosen).unwrap();
        let journal = Journal::new(&scratch.0, "chosen", |_: &TransferPublicationCheckpoint| {
            Ok(())
        });
        std::fs::rename(&chosen, &displaced).unwrap();
        std::fs::create_dir(&chosen).unwrap();
        assert!(matches!(
            Stage::create(&scratch.0, "chosen", journal.as_ref(), None),
            Err(SftpError::PermissionDenied(_))
        ));
        assert_eq!(std::fs::read_dir(&chosen).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(&displaced).unwrap().count(), 0);
    }
}
