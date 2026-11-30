//! Fresh pinned SFTP channels for journal-owned jobs; no interactive prompts.

use super::{transfer_jobs::*, transfer_owner::*};
use festerm_mobile_profiles::{ProfileKind, ProfileStore, SshAuth};
use festerm_sftp::{
    CancelToken, DownloadResume, TransferPublicationCheckpoint as Checkpoint,
    TransferPublicationObserver, TransferPublicationOutcome as Outcome,
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

pub(super) struct SftpJobs {
    pub store: Arc<Mutex<ProfileStore>>,
    pub documents: PathBuf,
}

struct Observer {
    context: AttemptContext,
    recipe: TransferRecipe,
    store: Arc<Mutex<ProfileStore>>,
    download_stage: Mutex<Option<LocalStage>>,
}

impl TransferPublicationObserver for Observer {
    fn download_checkpoints_enabled(&self) -> bool {
        self.recipe.direction == TransferDirection::Download
    }

    fn download_resume(&self) -> festerm_sftp::Result<Option<DownloadResume>> {
        self.check_current()?;
        let Some(checkpoint) = self.context.download_resume() else {
            return Ok(None);
        };
        *self
            .download_stage
            .lock()
            .map_err(|_| festerm_sftp::SftpError::Cancelled)? = Some(checkpoint.stage.clone());
        Ok(Some(DownloadResume {
            name: checkpoint.stage.name,
            device: checkpoint.stage.identity.device,
            inode: checkpoint.stage.identity.inode,
            offset: checkpoint.offset,
            total: checkpoint.total,
            modified: checkpoint.modified,
            prefix_sha256: checkpoint.prefix_sha256,
        }))
    }

    fn download_adopted<'a>(
        &'a self,
        resume: &'a DownloadResume,
        file: &'a std::fs::File,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = festerm_sftp::Result<()>> + Send + 'a>>
    {
        Box::pin(async move {
            self.check_current()?;
            self.context
                .adopt_download_stage(&download_record(resume, file)?)
                .map_err(download_checkpoint_error)
        })
    }

    fn download_prefix_synced<'a>(
        &'a self,
        resume: &'a DownloadResume,
        file: &'a std::fs::File,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = festerm_sftp::Result<()>> + Send + 'a>>
    {
        Box::pin(async move {
            self.check_current()?;
            self.context
                .record_download_prefix(download_record(resume, file)?)
                .map_err(download_checkpoint_error)
        })
    }

    fn retain_download_partial(&self, name: &str, _: &std::fs::File) -> bool {
        let stage = self
            .download_stage
            .lock()
            .ok()
            .and_then(|stage| stage.clone());
        stage
            .is_some_and(|stage| stage.name == name && self.context.retain_download_partial(&stage))
    }

    fn stage_begin(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = festerm_sftp::Result<()>> + Send + '_>>
    {
        Box::pin(async move {
            self.check_current()?;
            self.context
                .checkpoint(JobUpdate::BeginStage)
                .map_err(|_| festerm_sftp::SftpError::Cancelled)
        })
    }
    fn check_remote_source(&self, source: &festerm_sftp::Entry) -> festerm_sftp::Result<()> {
        self.check_current()?;
        if self
            .recipe
            .source_size
            .is_some_and(|size| source.size != Some(size))
        {
            return Err(festerm_sftp::SftpError::Io(
                "The selected source changed. Review it again.".into(),
            ));
        }
        self.context.progress(0, source.size);
        Ok(())
    }
    fn local_stage_created<'a>(
        &'a self,
        name: &'a str,
        file: &'a std::fs::File,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = festerm_sftp::Result<()>> + Send + 'a>>
    {
        Box::pin(async move {
            self.check_current()?;
            let identity =
                LocalIdentity::capture(file).map_err(|_| festerm_sftp::SftpError::Cancelled)?;
            let stage = LocalStage {
                name: name.into(),
                identity,
            };
            self.context
                .checkpoint(JobUpdate::LocalStage(stage.clone()))
                .map_err(|_| {
                    festerm_sftp::SftpError::Io(
                        "Could not retain the partial file checkpoint".into(),
                    )
                })?;
            *self
                .download_stage
                .lock()
                .map_err(|_| festerm_sftp::SftpError::Cancelled)? = Some(stage);
            self.context
                .checkpoint(JobUpdate::Streaming)
                .map_err(|_| festerm_sftp::SftpError::Cancelled)
        })
    }
    fn local_stage_removed<'a>(
        &'a self,
        name: &'a str,
        file: &'a std::fs::File,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = festerm_sftp::Result<()>> + Send + 'a>>
    {
        Box::pin(async move {
            let identity =
                LocalIdentity::capture(file).map_err(|_| festerm_sftp::SftpError::Cancelled)?;
            self.context
                .checkpoint(JobUpdate::LocalStageRemoved(LocalStage {
                    name: name.into(),
                    identity,
                }))
                .map_err(|_| {
                    festerm_sftp::SftpError::Io(
                        "Could not settle the partial file checkpoint".into(),
                    )
                })
        })
    }
    fn check_current(&self) -> festerm_sftp::Result<()> {
        self.context
            .check(&self.recipe)
            .map_err(|_| festerm_sftp::SftpError::Cancelled)?;
        let store = self
            .store
            .lock()
            .map_err(|_| festerm_sftp::SftpError::Cancelled)?;
        if !profile_current(&store, &self.recipe.target) {
            return Err(festerm_sftp::SftpError::Cancelled);
        }
        Ok(())
    }
    fn check_local_source(&self, source: &std::fs::File) -> festerm_sftp::Result<()> {
        use std::os::unix::fs::MetadataExt;
        self.check_current()?;
        let metadata = source
            .metadata()
            .map_err(|_| festerm_sftp::SftpError::Cancelled)?;
        if LocalSource::capture(source).ok() != self.recipe.local_source
            || metadata.nlink() != 1
            || metadata.mode() & 0o022 != 0
            || Some(metadata.uid()) != festerm_unix_security::current_user_id().ok()
        {
            return Err(festerm_sftp::SftpError::Cancelled);
        }
        Ok(())
    }
    fn check_local_destination(
        &self,
        root: &std::fs::File,
        parent: &std::fs::File,
    ) -> festerm_sftp::Result<()> {
        self.check_current()?;
        if LocalIdentity::capture(root).ok() != Some(self.recipe.local_root)
            || LocalIdentity::capture(parent).ok() != Some(self.recipe.local_parent)
        {
            return Err(festerm_sftp::SftpError::Cancelled);
        }
        Ok(())
    }
    fn checkpoint(
        &self,
        checkpoint: Checkpoint,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = festerm_sftp::Result<()>> + Send + '_>>
    {
        Box::pin(async move {
            let (target, update) = match checkpoint {
                Checkpoint::Intent(target) => {
                    self.check_current()?;
                    if self.context.phase() == Some(JobPhase::StagePending) {
                        self.context
                            .checkpoint(JobUpdate::Streaming)
                            .map_err(|_| festerm_sftp::SftpError::Cancelled)?;
                    }
                    (target, JobUpdate::ArmPublication)
                }
                Checkpoint::Result { target, outcome } => (
                    target,
                    match outcome {
                        Outcome::Published => JobUpdate::Published,
                        Outcome::Refused => JobUpdate::PublicationRefused,
                        Outcome::Uncertain => JobUpdate::Uncertain,
                    },
                ),
            };
            if TransferDirection::from(target.direction) != self.recipe.direction
                || target.destination_dir != self.recipe.destination
                || target.name != self.recipe.final_name
            {
                return Err(festerm_sftp::SftpError::PublicationUncertain);
            }
            self.context
                .checkpoint(update)
                .map_err(|_| festerm_sftp::SftpError::PublicationUncertain)
        })
    }
}

fn download_record(
    resume: &DownloadResume,
    file: &std::fs::File,
) -> festerm_sftp::Result<DownloadCheckpoint> {
    let identity = LocalIdentity::capture(file).map_err(|_| festerm_sftp::SftpError::Cancelled)?;
    if identity.device != resume.device || identity.inode != resume.inode {
        return Err(festerm_sftp::SftpError::PermissionDenied(
            "local download stage changed".into(),
        ));
    }
    Ok(DownloadCheckpoint {
        stage: LocalStage {
            name: resume.name.clone(),
            identity,
        },
        offset: resume.offset,
        total: resume.total,
        modified: resume.modified,
        prefix_sha256: resume.prefix_sha256,
    })
}

fn download_checkpoint_error(error: AttemptFailure) -> festerm_sftp::SftpError {
    match error {
        AttemptFailure::Review | AttemptFailure::Uncertain => {
            festerm_sftp::SftpError::Io("Could not retain the partial file checkpoint".into())
        }
        _ => festerm_sftp::SftpError::Cancelled,
    }
}

#[cfg(any(target_os = "ios", target_os = "android"))]
struct WriteAdmission(AttemptContext);

#[cfg(any(target_os = "ios", target_os = "android"))]
impl std::fmt::Debug for WriteAdmission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TransferWriteAdmission")
    }
}

#[cfg(any(target_os = "ios", target_os = "android"))]
impl festerm_sftp::LocalWriteAdmission for WriteAdmission {
    fn acquire(&self) -> festerm_sftp::Result<Box<dyn Send>> {
        let wake = self.0.clone();
        let repaint = Arc::new(move || wake.repaint());
        let permit = if self.0.download_resume().is_some() {
            // Adoption must start after any old stage I/O has really drained.
            festerm_ios_window::try_local_file_cleanup(repaint).map(|mut permit| {
                permit.mark_changed();
                permit
            })
        } else {
            festerm_ios_window::try_local_file_mutation(repaint)
        };
        permit
            .map(|permit| Box::new(permit) as Box<dyn Send>)
            .map_err(|_| festerm_sftp::SftpError::Io("Local files are in use".into()))
    }
}

impl JobEngine for SftpJobs {
    fn run(&self, recipe: &TransferRecipe, context: &AttemptContext) -> Result<(), AttemptFailure> {
        context.check(recipe)?;
        let (profile, host, port, username, auth, pin) = match &recipe.target {
            TransferTarget::Sftp {
                profile,
                host,
                port,
                username,
                auth,
                pin,
            } => (profile, host, port, username, auth, pin),
            #[cfg(feature = "host-clients")]
            _ => return Err(AttemptFailure::Authority),
        };
        if matches!(auth, SshAuth::Ask) {
            return Err(AttemptFailure::Review);
        }
        let authentication = {
            let store = self.store.lock().map_err(|_| AttemptFailure::Authority)?;
            if let Some(id) = profile {
                let original = store.get(id).is_some_and(|profile| match &profile.kind {
                    ProfileKind::Sftp(spec) => {
                        spec.host == *host
                            && spec.port == *port
                            && spec.username == *username
                            && spec.auth == *auth
                    }
                    ProfileKind::Ssh(spec) => {
                        spec.host == *host
                            && spec.port == *port
                            && spec.username == *username
                            && spec.auth == *auth
                    }
                    _ => false,
                });
                if !original {
                    return Err(AttemptFailure::Authority);
                }
            }
            store.ssh_authentication(auth)
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| AttemptFailure::Review)?;
        let result = runtime.block_on(async {
            let host = festerm_ssh::HostIdentity::new(host, *port).map_err(|_| AttemptFailure::Authority)?;
            let size = festerm_session::TerminalSize::new(80, 24).map_err(|_| AttemptFailure::Authority)?;
            let profile = festerm_ssh::SshConnectionProfile::new(host, username, festerm_ssh::SshConnectionProfile::DEFAULT_TERMINAL_TYPE, size)
                .map_err(|_| AttemptFailure::Authority)?;
            let connection = tokio::select! {
                _ = context.cancel.cancelled() => return Err(AttemptFailure::Authority),
                _ = context.batch_cancel.cancelled() => return Err(context.check(recipe).err().unwrap_or(AttemptFailure::Authority)),
                connection = festerm_ssh::connect_gui_sftp_session(profile, authentication, None, Some(pin.clone())) => connection,
            }.map_err(|error| match error {
                festerm_ssh::GuiSftpSessionConnectError::TransportUnavailable(_) if recipe.direction == TransferDirection::Download => AttemptFailure::Transport,
                _ => AttemptFailure::Review,
            })?;
            let session = match connection {
                festerm_ssh::GuiSftpSessionConnectOutcome::Connected(session) => session,
                // A new or changed host key requires ordinary foreground review.
                festerm_ssh::GuiSftpSessionConnectOutcome::NeedsHostKeyDecision { resolver, prompt, .. } => {
                    let _ = resolver.resolve(&prompt, festerm_ssh::HostTrustDecision::Reject);
                    return Err(AttemptFailure::Review);
                },
            };
            context.check(recipe)?;
            let (client, keepalive) = session.into_transport();
            let client = start_client(&context.cancel, &context.batch_cancel, move |cancel| {
                festerm_sftp::SftpClient::from_russh_with_cancel(
                    client,
                    keepalive,
                    festerm_sftp::ClientConfig {
                        request_timeout: Duration::from_secs(30),
                        operation_timeout: Duration::from_secs(60),
                    },
                    Some(cancel),
                )
            })
            .await;
            context.check(recipe)?;
            let client = client.map_err(|error| classify(&error, recipe.direction))?;
            let local = festerm_sftp::LocalFs::new(&self.documents).map_err(|_| AttemptFailure::Review)?;
            #[cfg(any(target_os = "ios", target_os = "android"))]
            let local = local.with_write_admission(Arc::new(WriteAdmission(context.clone())));
            let manager = festerm_sftp::TransferManager::new(client, local, festerm_sftp::TransferConfig {
                max_concurrent: 1, max_queued: 1, ..Default::default()
            });
            let changed = Arc::new(tokio::sync::Notify::new());
            let notify = changed.clone();
            let progress = context.clone();
            manager.set_event_callback(move |event| {
                if let festerm_sftp::TransferEvent::Progress { progress: bytes, .. } = event {
                    progress.progress(bytes.bytes_done, bytes.bytes_total);
                }
                notify.notify_one();
            });
            let mut request = match recipe.direction {
                TransferDirection::Download => festerm_sftp::TransferRequest::download(&recipe.source, &recipe.destination),
                TransferDirection::Upload => festerm_sftp::TransferRequest::upload(&recipe.source, &recipe.destination),
            };
            request.name = Some(recipe.final_name.clone());
            let id = manager.enqueue_checkpointed(request, Arc::new(Observer { context: context.clone(), recipe: recipe.clone(), store: self.store.clone(), download_stage: Mutex::new(None) }))
                .map_err(|error| classify(&error, recipe.direction))?;
            let result = loop {
                drop(manager.poll_events());
                let info = manager.snapshot().into_iter().find(|info| info.id == id);
                if info.as_ref().is_some_and(|info| info.leftover_remote_temp.is_some()) {
                    let _ = context.checkpoint(JobUpdate::CleanupUncertain);
                }
                let state = info.map(|info| info.state);
                match state {
                    Some(festerm_sftp::TransferState::Completed) => break Ok(()),
                    Some(festerm_sftp::TransferState::Failed(error)) => break Err(classify(&error, recipe.direction)),
                    Some(festerm_sftp::TransferState::Cancelled) => break Err(AttemptFailure::Authority),
                    Some(festerm_sftp::TransferState::AwaitingConflict(_) | festerm_sftp::TransferState::Skipped) | None => break Err(AttemptFailure::Review),
                    _ => {},
                }
                tokio::select! {
                    _ = changed.notified() => {},
                    _ = context.cancel.cancelled() => break Err(AttemptFailure::Authority),
                    _ = context.batch_cancel.cancelled() => break Err(context.check(recipe).err().unwrap_or(AttemptFailure::Authority)),
                }
                if let Err(error) = context.check(recipe) { break Err(error); }
            };
            manager.cancel_all();
            let result = match result {
                Err(failure)
                    if context.batch_cancel.is_cancelled()
                        && !matches!(failure, AttemptFailure::Uncertain) =>
                {
                    // The manager can see the native cut through its observer
                    // and reach a terminal state before this worker sees it.
                    Err(context.check(recipe).err().unwrap_or(failure))
                }
                result => result,
            };
            if recipe.direction == TransferDirection::Download
                && matches!(
                    result,
                    Err(AttemptFailure::Authority | AttemptFailure::Locked | AttemptFailure::Stopped(_))
                )
            {
                // The manager reports a terminal state after attempting the
                // guarded unlink and durable stage-removal callback.
                wait_for_download_cleanup(&changed, || {
                    manager.snapshot().into_iter().find(|info| info.id == id)
                        .is_none_or(|info| info.state.is_finished())
                }).await;
            }
            result
        });
        // The SSH backend may retain parked blocking tasks; never wait for
        // them when retiring this attempt's single-use runtime.
        runtime.shutdown_background();
        result
    }
}

async fn wait_for_download_cleanup(changed: &tokio::sync::Notify, is_finished: impl Fn() -> bool) {
    const CLEANUP_GRACE: Duration = Duration::from_secs(3);
    let _ = tokio::time::timeout(CLEANUP_GRACE, async {
        while !is_finished() {
            changed.notified().await;
        }
    })
    .await;
}

async fn start_client<T: Send + 'static>(
    job_cancel: &CancelToken,
    batch_cancel: &CancelToken,
    start: impl FnOnce(&CancelToken) -> festerm_sftp::Result<T> + Send + 'static,
) -> festerm_sftp::Result<T> {
    use festerm_sftp::SftpError;
    if job_cancel.is_cancelled() || batch_cancel.is_cancelled() {
        return Err(SftpError::Cancelled);
    }
    let startup_cancel = CancelToken::new();
    let worker_cancel = startup_cancel.clone();
    // The synchronous SFTP constructor drives a runtime of its own.
    let mut worker = tokio::task::spawn_blocking(move || start(&worker_cancel));
    tokio::select! {
        biased;
        _ = job_cancel.cancelled() => {},
        _ = batch_cancel.cancelled() => {},
        result = &mut worker => {
            return result.map_err(|_| SftpError::Io("SFTP startup worker stopped".into()))?;
        }
    }
    startup_cancel.cancel();
    // Let startup drop the SSH transport before the caller settles the attempt.
    drop(worker.await);
    Err(SftpError::Cancelled)
}

fn profile_current(store: &ProfileStore, target: &TransferTarget) -> bool {
    let (profile, host, port, username, auth) = match target {
        TransferTarget::Sftp {
            profile,
            host,
            port,
            username,
            auth,
            ..
        } => (profile, host, port, username, auth),
        #[cfg(feature = "host-clients")]
        _ => return false,
    };
    profile.as_ref().is_none_or(|id| {
        store.get(id).is_some_and(|profile| match &profile.kind {
            ProfileKind::Sftp(spec) => {
                spec.host == *host
                    && spec.port == *port
                    && spec.username == *username
                    && spec.auth == *auth
            }
            ProfileKind::Ssh(spec) => {
                spec.host == *host
                    && spec.port == *port
                    && spec.username == *username
                    && spec.auth == *auth
            }
            _ => false,
        })
    })
}

fn classify(error: &festerm_sftp::SftpError, direction: TransferDirection) -> AttemptFailure {
    match error {
        festerm_sftp::SftpError::PublicationUncertain => AttemptFailure::Uncertain,
        // Standard SFTP has no prepared-root generation proof. Downloads can
        // restart into a freshly guarded local stage. Writes need fresh review.
        error if error.is_connection_lost() && direction == TransferDirection::Download => {
            AttemptFailure::Transport
        }
        _ => AttemptFailure::Review,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stopped_download_waits_for_terminal_cleanup_notification() {
        use std::cell::Cell;
        let changed = tokio::sync::Notify::new();
        let finished = Cell::new(false);
        let mut wait = std::pin::pin!(wait_for_download_cleanup(&changed, || finished.get()));
        // Filesystem progress can wake the job while stage removal has not yet
        // been durably acknowledged. The cleanup wait is still pending.
        changed.notify_one();
        tokio::select! {
            biased;
            _ = &mut wait => panic!("download retired before its cleanup settled"),
            _ = std::future::ready(()) => {},
        }
        finished.set(true);
        changed.notify_one();
        tokio::time::timeout(Duration::from_secs(1), wait)
            .await
            .expect("terminal manager event releases the cleanup wait");
    }

    #[tokio::test]
    async fn startup_can_drive_its_own_runtime_from_the_job_worker() {
        let result = start_client(&CancelToken::new(), &CancelToken::new(), |_| {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            Ok(runtime.block_on(async { 5 }))
        })
        .await;
        assert_eq!(result.unwrap(), 5);
    }

    #[tokio::test]
    async fn startup_observes_job_and_native_batch_cancellation() {
        for cancel_batch in [false, true] {
            let job = CancelToken::new();
            let batch = CancelToken::new();
            let signal = if cancel_batch { &batch } else { &job };
            let (starting, started) = tokio::sync::oneshot::channel();
            let (finished, mut done) = tokio::sync::oneshot::channel();
            let open = start_client(&job, &batch, move |cancel| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_time()
                    .build()
                    .unwrap();
                starting.send(()).unwrap();
                runtime.block_on(async {
                    tokio::time::timeout(Duration::from_secs(5), cancel.cancelled())
                        .await
                        .unwrap();
                });
                finished.send(()).unwrap();
                Ok(())
            });
            let stop = async {
                started.await.unwrap();
                signal.cancel();
            };
            let (result, ()) = tokio::join!(open, stop);
            assert_eq!(result, Err(festerm_sftp::SftpError::Cancelled));
            assert_eq!(done.try_recv(), Ok(()));
        }
    }
}
