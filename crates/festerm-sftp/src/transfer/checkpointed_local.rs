use super::publication::{Observed, Publication};
use crate::{path, CancelToken, Result, SftpError, TransferPublicationObserver};
use festerm_unix_security as native;
use std::{
    fs::File,
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, UNIX_EPOCH},
};

pub(super) struct Stage {
    root_path: PathBuf,
    relative: String,
    root: File,
    parent: File,
    name: String,
    file: File,
    registration_started: AtomicBool,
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

    pub(super) async fn record(
        self: &Arc<Self>,
        observer: &dyn TransferPublicationObserver,
    ) -> Result<()> {
        let pending = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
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
        observer: &dyn TransferPublicationObserver,
    ) -> Result<()> {
        let pending = Arc::clone(self);
        tokio::task::spawn_blocking(move || pending.remove_owned_name())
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
        tokio::task::spawn_blocking(move || {
            let _stage = pending;
            if let Some(seconds) = modified.and_then(|time| u64::try_from(time).ok()) {
                let _ = file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds));
            }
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

impl Drop for Stage {
    fn drop(&mut self) {
        // Once the observer may have journaled this file, leave custody
        // intact if async cleanup was interrupted before verifying removal.
        if !self.registration_started.load(Ordering::Acquire)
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
    use tokio::io::AsyncWriteExt;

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
                acknowledge,
            })
        }
    }

    impl<F> TransferPublicationObserver for Journal<F>
    where
        F: Fn(&TransferPublicationCheckpoint) -> Result<()> + Send + Sync + 'static,
    {
        fn check_current(&self) -> Result<()> {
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
        stage.record(observer.as_ref()).await?;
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
            let _ = stage.retire(observer.as_ref()).await;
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
        stage.record(journal.as_ref()).await.unwrap();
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
        stage.record(journal.as_ref()).await.unwrap();
        let cleanup = Arc::clone(&stage);
        drop(stage);
        assert!(held.load(Ordering::Acquire));
        cleanup.retire(journal.as_ref()).await.unwrap();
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
