//! Fresh ordinary Files authority for one journaled mobile transfer attempt.
use super::{local_download_queue, local_root, local_upload, rooted, uploads};
use crate::{
    host_files_profiles::FilesHostIdentity,
    transfer_jobs::{
        DownloadCheckpoint, JobUpdate, LocalStage, TransferDirection, TransferRecipe,
        TransferTarget,
    },
    transfer_owner::{AttemptContext, AttemptFailure, JobEngine},
};
use festerm_host_protocol::ContractError;
use festerm_mobile_profiles::{ProfileStore, TunnelAccount};
use festerm_mobile_tunnels::{TunnelClient, TunnelError};
use festerm_sftp::{path, SftpError};
use festerm_tunnel_bridge::{
    file_client::{
        self, UploadCheckpoint, UploadCheckpointError, UploadCheckpointEvent,
        UploadCheckpointFuture,
    },
    file_protocol::{ErrorCode, RecoveryBinding},
    host_client::{
        ordinary::{self, FilesError, KeyError, OrdinaryAccountGuard, OrdinaryKeyIndex},
        Budgets, Failure,
    },
};
use festerm_tunnel_client::host_control::Error as ControlError;
use std::{
    io,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tokio_util::sync::CancellationToken;

pub(crate) struct HostJobs {
    pub client: Arc<TunnelClient>,
    pub store: Arc<Mutex<ProfileStore>>,
    pub index: OrdinaryKeyIndex,
    pub budgets: Budgets,
    pub documents: PathBuf,
}

struct Authority {
    context: AttemptContext,
    recipe: TransferRecipe,
    account: TunnelAccount,
    store: Arc<Mutex<ProfileStore>>,
}
impl Authority {
    fn check(&self) -> Result<(), AttemptFailure> {
        self.context.check(&self.recipe)?;
        let store = self.store.lock().map_err(|_| AttemptFailure::Authority)?;
        if store.account(&self.account.id) != Some(&self.account) {
            return Err(AttemptFailure::Authority);
        }
        Ok(())
    }

    fn cancelled(&self) -> AttemptFailure {
        self.check().err().unwrap_or(AttemptFailure::Authority)
    }
}

impl JobEngine for HostJobs {
    fn run(&self, recipe: &TransferRecipe, context: &AttemptContext) -> Result<(), AttemptFailure> {
        let TransferTarget::Host { account, .. } = &recipe.target else {
            return Err(AttemptFailure::Authority);
        };
        let authority = Arc::new(Authority {
            context: context.clone(),
            recipe: recipe.clone(),
            account: account.clone(),
            store: self.store.clone(),
        });
        authority.check()?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| AttemptFailure::Review)?;
        let lifetime = CancellationToken::new();
        let cancel = lifetime.clone();
        let job = context.cancel.clone();
        let batch = context.batch_cancel.clone();
        let watcher = runtime.spawn(async move {
            tokio::select! {
                _ = job.cancelled() => {},
                _ = batch.cancelled() => {},
            }
            cancel.cancel();
        });
        let result = {
            // Channel destruction may schedule its final close on this runtime.
            let _entered = runtime.enter();
            runtime.block_on(self.attempt(authority, &lifetime))
        };
        lifetime.cancel();
        watcher.abort();
        // Native or provider workers already admitted retain their own charge
        // and cancellation fence until they finish.
        runtime.shutdown_background();
        result
    }
}

impl HostJobs {
    async fn attempt(
        &self,
        authority: Arc<Authority>,
        lifetime: &CancellationToken,
    ) -> Result<(), AttemptFailure> {
        let recipe = &authority.recipe;
        let TransferTarget::Host {
            destination,
            scope,
            recovery_binding,
            ..
        } = &recipe.target
        else {
            return Err(AttemptFailure::Authority);
        };
        let context = &authority.context;
        let resume = context.download_resume();
        let binding_required = recipe.direction == TransferDirection::Upload || resume.is_some();
        if binding_required && recovery_binding.is_none() {
            return Err(AttemptFailure::Review);
        }
        let expected = FilesHostIdentity::try_from(destination)
            .map_err(|_| AttemptFailure::Authority)?
            .as_expected_host();
        let guard_authority = authority.clone();
        let guard = OrdinaryAccountGuard::new(
            lifetime.clone(),
            Arc::new(move || guard_authority.check().map_err(|_| ContractError::Stale)),
        );
        let identity_client = self.client.clone();
        let identity_account = authority.account.clone();
        let identity_cancel = lifetime.clone();
        let identity_guard = guard.clone();
        let prepare = tokio::task::spawn_blocking(move || {
            identity_client.prepare_account_identity(&identity_account, &identity_cancel, &|| {
                identity_guard.check().map_err(|_| TunnelError::Cancelled)
            })
        });
        let identity = tokio::select! {
            biased;
            _ = lifetime.cancelled() => return Err(authority.cancelled()),
            result = prepare => result.map_err(|_| AttemptFailure::Review)?,
        }
        .map_err(|error| classify_identity(error, &authority))?;
        authority.check()?;
        let mut files = ordinary::open_files_pinned_existing_reviewed(
            &identity,
            &destination.locator,
            self.index.clone(),
            &self.budgets,
            guard.clone(),
            lifetime,
            scope,
            &expected,
        )
        .await
        .map_err(|error| classify_open(error, &authority))?
        .ok_or(AttemptFailure::Authority)?;
        if files.scope() != scope {
            return Err(AttemptFailure::Authority);
        }
        let client = files.client();
        let observed = client
            .recovery_binding()
            .await
            .map_err(|error| classify_files(error, &authority))?;
        verify_binding(
            binding_required,
            recovery_binding.as_ref(),
            observed.as_ref(),
        )?;
        let root = local_root::Root::open(&self.documents).map_err(|_| AttemptFailure::Review)?;
        let current = Arc::new(move || guard.check().map_err(|_| SftpError::Cancelled));
        let mut observer = Observer {
            authority: &authority,
        };
        let mut progress = |bytes| {
            authority
                .check()
                .map_err(|_| io::Error::from(io::ErrorKind::Interrupted))?;
            context.progress(
                bytes,
                recipe
                    .source_size
                    .or(recipe.local_source.map(|source| source.size)),
            );
            Ok(())
        };
        match recipe.direction {
            TransferDirection::Upload => {
                if !client.capabilities().write {
                    return Err(AttemptFailure::Authority);
                }
                let directory = rooted(&recipe.destination).map_err(|_| AttemptFailure::Review)?;
                let destination = path::join_remote(&directory, &recipe.final_name)
                    .map_err(|_| AttemptFailure::Review)?;
                let sources = local_upload::Sources::new(root, current);
                uploads::upload_checkpointed(
                    client,
                    &sources,
                    uploads::CheckpointedUpload {
                        relative: &recipe.source,
                        destination: &destination,
                        expected: None,
                        expected_source: recipe.local_source.ok_or(AttemptFailure::Review)?,
                    },
                    &mut observer,
                    Some(&mut progress),
                )
                .await
                .map_err(|error| match error {
                    uploads::CheckpointedUploadError::Source(_) => {
                        authority.check().err().unwrap_or(AttemptFailure::Review)
                    }
                    uploads::CheckpointedUploadError::Files(error) => {
                        classify_files(error, &authority)
                    }
                })?;
            }
            TransferDirection::Download => {
                #[cfg(any(target_os = "ios", target_os = "android"))]
                let _permit = {
                    let wake = context.clone();
                    let repaint = Arc::new(move || wake.repaint());
                    if resume.is_some() {
                        let mut permit = festerm_ios_window::try_local_file_cleanup(repaint)
                            .map_err(|_| AttemptFailure::Review)?;
                        permit.mark_changed();
                        permit
                    } else {
                        festerm_ios_window::try_local_file_mutation(repaint)
                            .map_err(|_| AttemptFailure::Review)?
                    }
                };
                let source = rooted(&recipe.source).map_err(|_| AttemptFailure::Review)?;
                let destination = path::join_local(&recipe.destination, &recipe.final_name)
                    .map_err(|_| AttemptFailure::Review)?;
                let destination = root.root().join(destination);
                let targets = local_download_queue::Destinations::new(
                    root,
                    current.clone(),
                    lifetime.clone(),
                );
                let mut download_progress = |bytes, total| {
                    authority
                        .check()
                        .map_err(|_| io::Error::from(io::ErrorKind::Interrupted))?;
                    context.progress(bytes, Some(total));
                    Ok(())
                };
                uploads::download_checkpointed(
                    client,
                    &targets,
                    uploads::CheckpointedDownload {
                        source: &source,
                        destination: &destination,
                        expected_local: (recipe.local_root, recipe.local_parent),
                        expected_size: recipe.source_size,
                        resume: resume.as_ref(),
                        current: &*current,
                    },
                    &mut observer,
                    Some(&mut download_progress),
                )
                .await
                .map_err(|error| classify_download(error, &authority))?;
            }
        }
        Ok(())
    }
}

fn verify_binding(
    required: bool,
    expected: Option<&RecoveryBinding>,
    observed: Option<&RecoveryBinding>,
) -> Result<(), AttemptFailure> {
    if (required && expected.is_none())
        || expected.is_some_and(|expected| Some(expected) != observed)
    {
        return Err(AttemptFailure::Review);
    }
    Ok(())
}

struct Observer<'a> {
    authority: &'a Authority,
}
impl UploadCheckpoint for Observer<'_> {
    fn record(&mut self, event: UploadCheckpointEvent) -> UploadCheckpointFuture<'_> {
        use UploadCheckpointEvent::*;
        Box::pin(async move {
            if matches!(event, BeforeBegin | BeforeFinish) {
                self.authority.check().map_err(|_| UploadCheckpointError)?;
            }
            let update = match event {
                BeforeBegin => JobUpdate::BeginStage,
                BeginAcknowledged => JobUpdate::Streaming,
                BeginRefused { .. } => JobUpdate::StageRefused,
                BeginUncertain => JobUpdate::CleanupUncertain,
                BeforeFinish => JobUpdate::ArmPublication,
                FinishAcknowledged { .. } => JobUpdate::Published,
                FinishRefused { .. } => JobUpdate::PublicationRefused,
                FinishUncertain => JobUpdate::Uncertain,
            };
            self.authority
                .context
                .checkpoint(update)
                .map_err(|_| UploadCheckpointError)
        })
    }
}
impl uploads::DownloadCheckpoint for Observer<'_> {
    fn record(
        &mut self,
        event: uploads::DownloadCheckpointEvent,
    ) -> uploads::DownloadCheckpointFuture<'_> {
        use uploads::DownloadCheckpointEvent::*;
        Box::pin(async move {
            if matches!(
                event,
                BeforeStage | StageCreated(_) | StageAdopted(_) | BeforePublish
            ) {
                self.authority
                    .check()
                    .map_err(|_| uploads::DownloadCheckpointError)?;
            }
            if let StageCreated(stage) = event {
                self.authority
                    .context
                    .checkpoint(JobUpdate::LocalStage(stage))
                    .map_err(|_| uploads::DownloadCheckpointError)?;
                return self
                    .authority
                    .context
                    .checkpoint(JobUpdate::Streaming)
                    .map_err(|_| uploads::DownloadCheckpointError);
            }
            let update = match event {
                BeforeStage => JobUpdate::BeginStage,
                StageCreated(_) => unreachable!("handled above"),
                StageAdopted(saved) => {
                    return self
                        .authority
                        .context
                        .adopt_download_stage(&saved)
                        .map_err(|_| uploads::DownloadCheckpointError);
                }
                StageRemoved(stage) => JobUpdate::LocalStageRemoved(stage),
                BeforePublish => JobUpdate::ArmPublication,
                Published { .. } => JobUpdate::Published,
                Refused => JobUpdate::PublicationRefused,
                Uncertain => JobUpdate::Uncertain,
            };
            self.authority
                .context
                .checkpoint(update)
                .map_err(|_| uploads::DownloadCheckpointError)
        })
    }

    fn tracks_prefix(&self) -> bool {
        self.authority.recipe.supports_download_resume()
    }

    fn record_prefix(
        &mut self,
        prefix: DownloadCheckpoint,
    ) -> Result<(), uploads::DownloadCheckpointError> {
        self.authority
            .check()
            .map_err(|_| uploads::DownloadCheckpointError)?;
        self.authority
            .context
            .record_download_prefix(prefix)
            .map_err(|_| uploads::DownloadCheckpointError)
    }

    fn retain_partial(&self, stage: &LocalStage) -> bool {
        self.authority.context.retain_download_partial(stage)
    }
}

fn classify_identity(error: TunnelError, authority: &Authority) -> AttemptFailure {
    match error {
        TunnelError::Cancelled => authority.cancelled(),
        TunnelError::Network
        | TunnelError::Timeout
        | TunnelError::ConnectionLost
        | TunnelError::RateLimited => AttemptFailure::Transport,
        TunnelError::SignInRequired
        | TunnelError::Expired
        | TunnelError::AccountChanged
        | TunnelError::Denied => AttemptFailure::Authority,
        _ => AttemptFailure::Review,
    }
}

fn classify_open(error: FilesError, authority: &Authority) -> AttemptFailure {
    match error {
        FilesError::Files(error) => classify_files(error, authority),
        FilesError::Host(Failure::Control(ControlError::Cancelled)) => authority.cancelled(),
        FilesError::Host(
            Failure::Control(
                ControlError::Offline
                | ControlError::Io(_)
                | ControlError::Deadline
                | ControlError::Closed
                | ControlError::Contract(ContractError::Busy)
                | ControlError::Refused(festerm_host_protocol::Refusal::Busy),
            )
            | Failure::OrdinaryKey(KeyError::Busy),
        ) => authority.check().err().unwrap_or(AttemptFailure::Transport),
        FilesError::Host(Failure::OrdinaryKey(KeyError::Vault(
            festerm_secret_store::SecretStoreError::LockedOrUnavailable,
        ))) => AttemptFailure::Locked,
        FilesError::Host(Failure::ProviderIdentityExpired | Failure::BindingMismatch) => {
            AttemptFailure::Authority
        }
        FilesError::Host(_) => authority.check().err().unwrap_or(AttemptFailure::Review),
    }
}

fn classify_files(error: file_client::Error, authority: &Authority) -> AttemptFailure {
    use file_client::Error;
    match error {
        Error::UncertainFinish(_)
        | Error::Remote {
            code: ErrorCode::RecoveryRequired,
            ..
        } => AttemptFailure::Uncertain,
        Error::Transport(_)
        | Error::OpeningTransport { .. }
        | Error::Closed
        | Error::Deadline
        | Error::Remote {
            code: ErrorCode::Busy,
            ..
        } => authority.check().err().unwrap_or(AttemptFailure::Transport),
        Error::Cancelled => authority.cancelled(),
        Error::Remote {
            code: ErrorCode::Denied,
            ..
        } => AttemptFailure::Authority,
        Error::CleanupFailed { .. } => {
            let _ = authority.context.checkpoint(JobUpdate::CleanupUncertain);
            authority.check().err().unwrap_or(AttemptFailure::Review)
        }
        _ => authority.check().err().unwrap_or(AttemptFailure::Review),
    }
}

fn classify_download(
    error: uploads::CheckpointedDownloadError,
    authority: &Authority,
) -> AttemptFailure {
    use uploads::CheckpointedDownloadError::*;
    match error {
        Files(error) => classify_files(error, authority),
        PublicationUncertain => AttemptFailure::Uncertain,
        Authority => authority.cancelled(),
        Cleanup { operation } => {
            let _ = authority.context.checkpoint(JobUpdate::CleanupUncertain);
            operation.map_or(AttemptFailure::Review, |error| {
                classify_download(*error, authority)
            })
        }
        _ => authority.check().err().unwrap_or(AttemptFailure::Review),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_upload_and_positive_offset_download_require_prepared_binding() {
        let before =
            RecoveryBinding::try_from("0123456789ab4def8123456789abcdef".to_owned()).unwrap();
        let changed =
            RecoveryBinding::try_from("1123456789ab4def8123456789abcdef".to_owned()).unwrap();
        assert!(verify_binding(true, Some(&before), Some(&before)).is_ok());
        assert!(matches!(
            verify_binding(true, None, None),
            Err(AttemptFailure::Review)
        ));
        assert!(matches!(
            verify_binding(true, None, Some(&before)),
            Err(AttemptFailure::Review)
        ));
        assert!(matches!(
            verify_binding(true, Some(&before), None),
            Err(AttemptFailure::Review)
        ));
        assert!(matches!(
            verify_binding(true, Some(&before), Some(&changed)),
            Err(AttemptFailure::Review)
        ));
        // A fresh download may use an older host with no recovery binding.
        assert!(verify_binding(false, None, None).is_ok());
        assert!(verify_binding(false, None, Some(&before)).is_ok());
        assert!(matches!(
            verify_binding(false, Some(&before), Some(&changed)),
            Err(AttemptFailure::Review)
        ));
    }
}
