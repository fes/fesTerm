use super::Direction;
use crate::{CancelToken, Entry, Result, SftpError};
use std::{fs::File, future::Future, pin::Pin, sync::Arc};

type CheckpointFuture<'a> = Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

/// The durable prefix of one private download stage.
#[derive(Clone, Eq, PartialEq)]
pub struct DownloadResume {
    pub name: String,
    pub device: u64,
    pub inode: u64,
    pub offset: u64,
    pub total: u64,
    /// SFTP modification time in Unix seconds, when provided by the server.
    pub modified: Option<i64>,
    pub prefix_sha256: [u8; 32],
}

/// The exact candidate being published by a checkpointed transfer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransferPublicationTarget {
    pub direction: Direction,
    pub destination_dir: String,
    pub name: String,
}

/// The outcome observed by the current transfer attempt.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransferPublicationOutcome {
    Published,
    Refused,
    Uncertain,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TransferPublicationCheckpoint {
    Intent(TransferPublicationTarget),
    Result {
        target: TransferPublicationTarget,
        outcome: TransferPublicationOutcome,
    },
}

/// Persists checkpoints for exactly one caller-owned attempt. The observer
/// must return success only after durable storage acknowledges the transition.
/// Missing acknowledgement of an intent or result requires reconciliation.
pub trait TransferPublicationObserver: Send + Sync {
    fn download_checkpoints_enabled(&self) -> bool {
        false
    }

    fn download_resume(&self) -> Result<Option<DownloadResume>> {
        Ok(None)
    }

    /// Transfers custody of a verified stage to the current attempt.
    fn download_adopted<'a>(
        &'a self,
        _resume: &'a DownloadResume,
        _stage: &'a File,
    ) -> CheckpointFuture<'a> {
        Box::pin(async { Ok(()) })
    }

    /// Acknowledges the synced prefix before any later offset may be adopted.
    fn download_prefix_synced<'a>(
        &'a self,
        _resume: &'a DownloadResume,
        _stage: &'a File,
    ) -> CheckpointFuture<'a> {
        Box::pin(async { Ok(()) })
    }

    /// Retain an exact stage for a recoverable stop if its checkpoint is durable.
    fn retain_download_partial(&self, _name: &str, _stage: &File) -> bool {
        false
    }

    /// Checks current authority without awaiting, including cancellation which
    /// can arrive while the durable intent is being acknowledged.
    fn check_current(&self) -> Result<()>;

    /// Validates the actual retained upload source against the admitted file.
    fn check_local_source(&self, source: &File) -> Result<()>;

    /// Validates the exact root and parent held by the local download stage.
    fn check_local_destination(&self, root: &File, parent: &File) -> Result<()>;

    /// Validates the freshly observed remote source before downloading it.
    fn check_remote_source(&self, source: &Entry) -> Result<()>;

    /// Records durable intent before allocating a local download stage or asking
    /// the server to allocate an exclusive upload stage. Preflight refusals
    /// occur before this callback.
    fn stage_begin(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>>;

    /// Records the private stage's held identity before writing any bytes.
    fn local_stage_created<'a>(
        &'a self,
        name: &'a str,
        stage: &'a File,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

    /// Records verified cleanup after filesystem sync. A durable `Published`
    /// result already settles the stage consumed by the successful rename.
    fn local_stage_removed<'a>(
        &'a self,
        name: &'a str,
        stage: &'a File,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

    fn checkpoint(
        &self,
        checkpoint: TransferPublicationCheckpoint,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>>;
}

pub(super) struct Publication<'a> {
    pub(super) observer: Arc<dyn TransferPublicationObserver>,
    pub(super) direction: Direction,
    pub(super) destination_dir: &'a str,
}

pub(super) enum Observed {
    Published,
    Refused(SftpError),
    Uncertain,
}

impl Publication<'_> {
    pub(super) async fn begin_stage(&self, cancel: &CancelToken) -> Result<()> {
        if cancel.is_cancelled() {
            return Err(SftpError::Cancelled);
        }
        self.observer.check_current()?;
        self.observer.stage_begin().await?;
        if cancel.is_cancelled() {
            return Err(SftpError::Cancelled);
        }
        self.observer.check_current()
    }

    pub(super) async fn commit(
        &self,
        name: &str,
        cancel: &CancelToken,
        operation: impl Future<Output = Observed>,
    ) -> Result<()> {
        if cancel.is_cancelled() {
            return Err(SftpError::Cancelled);
        }
        self.observer.check_current()?;
        let target = TransferPublicationTarget {
            direction: self.direction,
            destination_dir: self.destination_dir.to_owned(),
            name: name.to_owned(),
        };
        self.observer
            .checkpoint(TransferPublicationCheckpoint::Intent(target.clone()))
            .await
            .map_err(|_| SftpError::PublicationUncertain)?;
        // If a lock or Cancel arrived while the journal was syncing, the
        // operation has not run and we can durably settle it as a refusal.
        let observed = if cancel.is_cancelled() {
            Observed::Refused(SftpError::Cancelled)
        } else if let Err(error) = self.observer.check_current() {
            Observed::Refused(error)
        } else {
            operation.await
        };
        let outcome = match &observed {
            Observed::Published => TransferPublicationOutcome::Published,
            Observed::Refused(_) => TransferPublicationOutcome::Refused,
            Observed::Uncertain => TransferPublicationOutcome::Uncertain,
        };
        self.observer
            .checkpoint(TransferPublicationCheckpoint::Result { target, outcome })
            .await
            .map_err(|_| SftpError::PublicationUncertain)?;
        match observed {
            Observed::Published => Ok(()),
            Observed::Refused(error) => Err(error),
            Observed::Uncertain => Err(SftpError::PublicationUncertain),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::sync::Notify;

    #[derive(Default)]
    struct Journal {
        intent: Notify,
        release: Notify,
        revoked: AtomicBool,
        result: std::sync::Mutex<Option<TransferPublicationOutcome>>,
    }

    impl TransferPublicationObserver for Journal {
        fn check_current(&self) -> Result<()> {
            if self.revoked.load(Ordering::Acquire) {
                return Err(SftpError::Cancelled);
            }
            Ok(())
        }

        fn check_local_source(&self, _: &File) -> Result<()> {
            Ok(())
        }
        fn check_local_destination(&self, _: &File, _: &File) -> Result<()> {
            Ok(())
        }
        fn check_remote_source(&self, _: &Entry) -> Result<()> {
            Ok(())
        }

        fn stage_begin(&self) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>> {
            Box::pin(async move {
                self.intent.notify_one();
                self.release.notified().await;
                Ok(())
            })
        }

        fn local_stage_created<'a>(
            &'a self,
            _: &'a str,
            _: &'a File,
        ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
            unreachable!("upload does not create a local stage")
        }
        fn local_stage_removed<'a>(
            &'a self,
            _: &'a str,
            _: &'a File,
        ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
            unreachable!("upload does not create a local stage")
        }

        fn checkpoint(
            &self,
            checkpoint: TransferPublicationCheckpoint,
        ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + '_>> {
            Box::pin(async move {
                match checkpoint {
                    TransferPublicationCheckpoint::Intent(target) => {
                        assert_eq!(target.name, "admitted.txt");
                        self.intent.notify_one();
                        self.release.notified().await;
                    }
                    TransferPublicationCheckpoint::Result { target, outcome } => {
                        assert_eq!(target.name, "admitted.txt");
                        *self.result.lock().unwrap() = Some(outcome);
                    }
                }
                Ok(())
            })
        }
    }

    async fn assert_revocation_during_intent_is_refused(revoke_manager: bool) {
        let cancel = CancelToken::new();
        let journal = Arc::new(Journal::default());
        let invoked = Arc::new(AtomicBool::new(false));
        let worker = tokio::spawn({
            let cancel = cancel.clone();
            let journal = Arc::clone(&journal);
            let invoked = Arc::clone(&invoked);
            async move {
                Publication {
                    observer: journal,
                    direction: Direction::Upload,
                    destination_dir: "/inbox",
                }
                .commit("admitted.txt", &cancel, async {
                    invoked.store(true, Ordering::SeqCst);
                    Observed::Published
                })
                .await
            }
        });
        tokio::time::timeout(std::time::Duration::from_secs(2), journal.intent.notified())
            .await
            .unwrap();
        assert!(!invoked.load(Ordering::SeqCst));
        if revoke_manager {
            cancel.cancel();
        } else {
            journal.revoked.store(true, Ordering::Release);
        }
        journal.release.notify_one();
        assert_eq!(worker.await.unwrap(), Err(SftpError::Cancelled));
        assert!(!invoked.load(Ordering::SeqCst));
        assert_eq!(
            *journal.result.lock().unwrap(),
            Some(TransferPublicationOutcome::Refused)
        );
    }

    #[tokio::test]
    async fn stage_admission_rechecks_cancel_and_authority_after_checkpoint() {
        for cancel_manager in [false, true] {
            let cancel = CancelToken::new();
            let journal = Arc::new(Journal::default());
            let worker = tokio::spawn({
                let cancel = cancel.clone();
                let journal = journal.clone();
                async move {
                    Publication {
                        observer: journal,
                        direction: Direction::Download,
                        destination_dir: "",
                    }
                    .begin_stage(&cancel)
                    .await
                }
            });
            tokio::time::timeout(std::time::Duration::from_secs(2), journal.intent.notified())
                .await
                .unwrap();
            if cancel_manager {
                cancel.cancel();
            } else {
                journal.revoked.store(true, Ordering::Release);
            }
            journal.release.notify_one();
            assert_eq!(worker.await.unwrap(), Err(SftpError::Cancelled));
        }
    }

    #[tokio::test]
    async fn suspended_checkpoint_never_releases_publication_after_cancel() {
        assert_revocation_during_intent_is_refused(true).await;
    }

    #[tokio::test]
    async fn independent_authority_revocation_is_seen_after_the_checkpoint_syncs() {
        assert_revocation_during_intent_is_refused(false).await;
    }
}
