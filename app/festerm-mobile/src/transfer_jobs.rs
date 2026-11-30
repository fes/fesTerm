//! Durable user intent and the publication barrier for mobile file transfers.
//! The job worker owns execution and revalidates authority for every attempt.

use festerm_mobile_profiles::{ProfileId, SshAuth};
use serde::{Deserialize, Serialize};
use std::{fmt, io, path::Path, time::Duration};

#[cfg(feature = "host-clients")]
use festerm_mobile_profiles::{DevTunnelFilesProfile, TunnelAccount};
#[cfg(feature = "host-clients")]
use festerm_tunnel_bridge::file_protocol::{HostScope, RecoveryBinding};

mod journal;
use journal::{Journal, Snapshot};

pub(super) const MAX_JOBS: usize = 64;
const MAX_ATTEMPTS: u8 = 4;
const MAX_PATH_BYTES: usize = 4096;
const MAX_CONNECTION_LABEL_BYTES: usize = 256;
const MAX_LOCAL_STAGES: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum TransferDirection {
    Download,
    Upload,
}

impl From<festerm_sftp::Direction> for TransferDirection {
    fn from(direction: festerm_sftp::Direction) -> Self {
        match direction {
            festerm_sftp::Direction::Download => Self::Download,
            festerm_sftp::Direction::Upload => Self::Upload,
        }
    }
}

/// Native inode identity used only as a fence after a no-follow open.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LocalIdentity {
    pub device: u64,
    pub inode: u64,
}

impl LocalIdentity {
    pub fn capture(file: &std::fs::File) -> io::Result<Self> {
        use std::os::unix::fs::MetadataExt;
        let metadata = file.metadata()?;
        Ok(Self {
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }
}

/// Conservative change stamp for the exact local upload source.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LocalSource {
    pub identity: LocalIdentity,
    pub size: u64,
    pub modified_seconds: i64,
    pub modified_nanos: i64,
    pub changed_seconds: i64,
    pub changed_nanos: i64,
}

impl LocalSource {
    pub fn capture(file: &std::fs::File) -> io::Result<Self> {
        use std::os::unix::fs::MetadataExt;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self {
            identity: LocalIdentity {
                device: metadata.dev(),
                inode: metadata.ino(),
            },
            size: metadata.len(),
            modified_seconds: metadata.mtime(),
            modified_nanos: metadata.mtime_nsec(),
            changed_seconds: metadata.ctime(),
            changed_nanos: metadata.ctime_nsec(),
        })
    }
}

#[derive(Clone, Eq, PartialEq, Deserialize, Serialize)]
#[serde(tag = "transport", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum TransferTarget {
    Sftp {
        profile: Option<ProfileId>,
        host: String,
        port: u16,
        username: String,
        auth: SshAuth,
        pin: String,
    },
    #[cfg(feature = "host-clients")]
    Host {
        account: TunnelAccount,
        destination: DevTunnelFilesProfile,
        scope: HostScope,
        recovery_binding: Option<RecoveryBinding>,
    },
}

impl fmt::Debug for TransferTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Sftp { .. } => "TransferTarget::Sftp(REDACTED)",
            #[cfg(feature = "host-clients")]
            Self::Host { .. } => "TransferTarget::Host(REDACTED)",
        })
    }
}

#[derive(Clone, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TransferRecipe {
    pub target: TransferTarget,
    pub direction: TransferDirection,
    pub source: String,
    /// Destination directory in the selected transport's namespace.
    pub destination: String,
    /// Presentation only. Access always uses the captured paths and identities.
    pub connection_label: String,
    pub source_label: String,
    pub destination_label: String,
    pub final_name: String,
    pub source_size: Option<u64>,
    pub local_root: LocalIdentity,
    /// Upload source parent or download destination parent.
    pub local_parent: LocalIdentity,
    pub local_source: Option<LocalSource>,
}

impl fmt::Debug for TransferRecipe {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TransferRecipe")
            .field("target", &self.target)
            .field("direction", &self.direction)
            .finish_non_exhaustive()
    }
}

fn bounded_text(value: &str, maximum: usize) -> bool {
    !value.is_empty() && value.len() <= maximum && !value.chars().any(char::is_control)
}

fn valid_label(value: &str, maximum: usize) -> bool {
    bounded_text(value, maximum) && festerm_sftp::path::display_name(value) == value
}

fn safe_path(value: &str, local: bool, file: bool) -> bool {
    value.len() <= MAX_PATH_BYTES
        && !value.contains('\0')
        && (!local || !value.starts_with('/'))
        && value.split('/').all(|part| part != "..")
        && (!file
            || value
                .rsplit('/')
                .next()
                .is_some_and(|name| !matches!(name, "" | ".")))
}

impl TransferRecipe {
    pub fn supports_download_resume(&self) -> bool {
        self.direction == TransferDirection::Download
            && match &self.target {
                TransferTarget::Sftp { .. } => true,
                #[cfg(feature = "host-clients")]
                TransferTarget::Host {
                    recovery_binding, ..
                } => recovery_binding.is_some(),
            }
    }

    fn can_recover_automatically(&self) -> bool {
        if self.direction == TransferDirection::Download {
            return true;
        }
        match &self.target {
            TransferTarget::Sftp { .. } => false,
            #[cfg(feature = "host-clients")]
            TransferTarget::Host {
                recovery_binding, ..
            } => recovery_binding.is_some(),
        }
    }

    fn valid(&self) -> bool {
        let upload = self.direction == TransferDirection::Upload;
        let source = match self.local_source {
            Some(source) => {
                upload
                    && source.identity.inode != 0
                    && self.source_size == Some(source.size)
                    && (0..1_000_000_000).contains(&source.modified_nanos)
                    && (0..1_000_000_000).contains(&source.changed_nanos)
            }
            None => !upload,
        };
        source
            && self.local_root.inode != 0
            && self.local_parent.inode != 0
            && safe_path(&self.source, upload, true)
            && safe_path(&self.destination, !upload, false)
            && valid_label(&self.connection_label, MAX_CONNECTION_LABEL_BYTES)
            && valid_label(&self.source_label, MAX_PATH_BYTES)
            && valid_label(&self.destination_label, MAX_PATH_BYTES)
            && self.final_name.len() <= 255
            && !self.final_name.contains('/')
            && safe_path(&self.final_name, true, true)
            && self.target.valid()
    }
}

impl TransferTarget {
    fn valid(&self) -> bool {
        match self {
            Self::Sftp {
                host,
                port,
                username,
                auth,
                pin,
                ..
            } => {
                let auth_valid = match auth {
                    SshAuth::Ask | SshAuth::Password { .. } => true,
                    SshAuth::Key { key, .. } => {
                        bounded_text(&key.algorithm, 64)
                            && bounded_text(&key.fingerprint, 128)
                            && key.comment.len() <= 256
                            && !key.comment.chars().any(char::is_control)
                            && bounded_text(&key.public_key, 2048)
                    }
                };
                bounded_text(host, 253)
                    && festerm_ssh::HostIdentity::new(host, *port).is_ok()
                    && bounded_text(username, 255)
                    && auth_valid
                    && pin.len() <= 128
                    && festerm_ssh::is_sha256_fingerprint(pin)
            }
            #[cfg(feature = "host-clients")]
            Self::Host {
                account,
                destination,
                scope,
                ..
            } => {
                scope.validate().is_ok()
                    && destination.account == account.id
                    && bounded_text(&account.id, 64)
                    && account.account_id != 0
                    && bounded_text(&account.login, 39)
                    && festerm_tunnel_client::service::locator(&destination.locator).is_ok()
                    && super::host_files_profiles::FilesHostIdentity::try_from(destination)
                        .is_ok_and(|expected| {
                            expected.host.host == scope.host
                                && expected.installation == scope.installation
                        })
            }
        }
    }
}

/// Ownership metadata for a staged download. The transport retains the live
/// parent and file handles and must never reopen a stage from this record alone.
#[derive(Clone, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LocalStage {
    pub name: String,
    pub identity: LocalIdentity,
}

impl LocalStage {
    fn valid(&self) -> bool {
        self.identity.inode != 0
            && self
                .name
                .strip_prefix(".festerm-")
                .and_then(|name| name.strip_suffix(".part"))
                .is_some_and(|id| ProfileId::parse(id).is_ok())
    }
}

impl fmt::Debug for LocalStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LocalStage(REDACTED)")
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RecordedLocalStage {
    pub stage: LocalStage,
    attempt: u64,
}

/// The last synced prefix of one exact private download stage. This is inert
/// recovery metadata: both local and fresh remote bytes must be verified before
/// a new attempt can adopt it. It is never a publication or replacement grant.
#[derive(Clone, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DownloadCheckpoint {
    pub stage: LocalStage,
    pub offset: u64,
    pub total: u64,
    pub modified: Option<i64>,
    pub prefix_sha256: [u8; 32],
}

impl fmt::Debug for DownloadCheckpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DownloadCheckpoint")
            .field("offset", &self.offset)
            .field("total", &self.total)
            .finish_non_exhaustive()
    }
}

impl DownloadCheckpoint {
    fn valid(&self) -> bool {
        self.stage.valid()
            && self.offset > 0
            && self.offset <= self.total
            && self.total <= 8 * 1024 * 1024 * 1024
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PauseReason {
    Interrupted,
    WorkerInterrupted,
    SystemStopped,
    FiniteTimeExpired,
    ContinuedProcessingExpired,
    DeviceLocked,
    AuthorityChanged,
    ReviewNeeded,
    RetryLimit,
    RuntimeUnavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(
    tag = "phase",
    content = "reason",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub(super) enum JobPhase {
    Queued,
    Running,
    StagePending,
    Streaming,
    PublicationArmed,
    PublicationUncertain,
    Paused(PauseReason),
    Completed,
    Cancelled,
}

impl JobPhase {
    fn working(self) -> bool {
        matches!(
            self,
            Self::Running | Self::StagePending | Self::Streaming | Self::PublicationArmed
        )
    }

    fn cancellable(self) -> bool {
        self.working() || matches!(self, Self::Queued | Self::Paused(_))
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TransferJob {
    pub id: ProfileId,
    pub recipe: TransferRecipe,
    pub phase: JobPhase,
    pub cleanup_uncertain: bool,
    pub local_stages: Vec<RecordedLocalStage>,
    #[serde(default)]
    pub download_resume: Option<DownloadCheckpoint>,
    #[serde(default)]
    restart_required: bool,
    local_stage_settled: bool,
    attempt: u64,
    retries: u8,
}

impl TransferJob {
    pub fn belongs_to_attempt(&self, attempt: &TransferAttempt) -> bool {
        self.id == attempt.id && self.attempt == attempt.generation
    }

    fn current_stage(&self) -> bool {
        self.local_stages
            .last()
            .is_some_and(|stage| stage.attempt == self.attempt)
    }

    fn valid(&self) -> bool {
        self.recipe.valid()
            && self.retries <= MAX_ATTEMPTS
            && u64::from(self.retries) <= self.attempt
            && (!matches!(
                self.phase,
                JobPhase::Completed | JobPhase::PublicationUncertain
            ) || self.attempt != 0)
            && (!self.phase.working() || self.retries != 0)
            && (self.phase != JobPhase::PublicationArmed
                || self.recipe.direction == TransferDirection::Upload
                || self.current_stage()
                || self.local_stage_settled)
            && self.local_stages.len() <= MAX_LOCAL_STAGES
            && self.download_resume.as_ref().is_none_or(|checkpoint| {
                self.recipe.supports_download_resume()
                    && !self.restart_required
                    && checkpoint.valid()
                    && self
                        .recipe
                        .source_size
                        .is_none_or(|size| size == checkpoint.total)
                    && !matches!(
                        self.phase,
                        JobPhase::Completed
                            | JobPhase::Cancelled
                            | JobPhase::PublicationArmed
                            | JobPhase::PublicationUncertain
                    )
                    && self
                        .local_stages
                        .last()
                        .is_some_and(|record| record.stage == checkpoint.stage)
            })
            && self.local_stages.iter().enumerate().all(|(index, item)| {
                self.recipe.direction == TransferDirection::Download
                    && item.attempt != 0
                    && item.attempt <= self.attempt
                    && item.stage.valid()
                    && !self.local_stages[..index].iter().any(|older| {
                        older.attempt >= item.attempt
                            || older.stage.name == item.stage.name
                            || older.stage.identity == item.stage.identity
                    })
            })
    }

    fn stop(&mut self, phase: JobPhase) {
        let retained_prefix = self.download_resume.is_some();
        if !retained_prefix
            && matches!(
                self.phase,
                JobPhase::StagePending | JobPhase::Streaming | JobPhase::PublicationArmed
            )
        {
            self.restart_required = true;
        }
        if matches!(phase, JobPhase::Cancelled | JobPhase::PublicationUncertain)
            || self.phase == JobPhase::PublicationArmed
        {
            self.download_resume = None;
        }
        self.cleanup_uncertain |= matches!(
            self.phase,
            JobPhase::StagePending | JobPhase::Streaming | JobPhase::PublicationArmed
        ) && (self.recipe.direction == TransferDirection::Upload
            || (!self.local_stage_settled && !self.current_stage() && !retained_prefix));
        self.phase = if self.phase == JobPhase::PublicationArmed {
            JobPhase::PublicationUncertain
        } else {
            phase
        };
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct TransferAttempt {
    pub id: ProfileId,
    pub generation: u64,
    pub retry_delay: Duration,
}

pub(super) enum JobUpdate {
    BeginStage,
    #[cfg(any(feature = "host-clients", test))]
    StageRefused,
    Streaming,
    LocalStage(LocalStage),
    LocalStageRemoved(LocalStage),
    DownloadPrefix(DownloadCheckpoint),
    DownloadAdopted(DownloadCheckpoint),
    ArmPublication,
    Published,
    PublicationRefused,
    Pause(PauseReason),
    Retry,
    Uncertain,
    CleanupUncertain,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum JobError {
    Storage,
    InvalidRecipe,
    QueueFull,
    Stale,
    WrongPhase,
}

impl fmt::Display for JobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Storage => "The private transfer journal is unavailable",
            Self::InvalidRecipe => "The transfer identity or path is invalid",
            Self::QueueFull => "The transfer queue is full",
            Self::Stale => "The transfer attempt has retired",
            Self::WrongPhase => "This transfer needs review before it can continue",
        })
    }
}

pub(super) struct TransferJobs {
    journal: Journal,
    snapshot: Snapshot,
    storage_failed: bool,
}

impl TransferJobs {
    pub fn open(profile_root: &Path) -> Result<Self, JobError> {
        let (journal, snapshot) = Journal::open(profile_root)?;
        let mut jobs = Self {
            journal,
            snapshot,
            storage_failed: false,
        };
        let mut recovered = jobs.snapshot.clone();
        for job in &mut recovered.jobs {
            if job.phase.working() || job.phase == JobPhase::Queued {
                job.stop(JobPhase::Paused(PauseReason::Interrupted));
            }
        }
        if recovered != jobs.snapshot {
            jobs.commit(recovered)?;
        }
        Ok(jobs)
    }

    pub fn jobs(&self) -> &[TransferJob] {
        &self.snapshot.jobs
    }

    pub fn current(&self, attempt: &TransferAttempt) -> bool {
        !self.storage_failed
            && self.jobs().iter().any(|job| {
                job.id == attempt.id && job.attempt == attempt.generation && job.phase.working()
            })
    }

    pub fn admit(&mut self, recipes: Vec<TransferRecipe>) -> Result<Vec<ProfileId>, JobError> {
        if recipes.len() > MAX_JOBS.saturating_sub(self.snapshot.jobs.len()) {
            return Err(JobError::QueueFull);
        }
        if recipes.is_empty() || !recipes.iter().all(TransferRecipe::valid) {
            return Err(JobError::InvalidRecipe);
        }
        let mut next = self.snapshot.clone();
        let mut ids = Vec::with_capacity(recipes.len());
        for recipe in recipes {
            let id = ProfileId::generate();
            next.jobs.push(TransferJob {
                id: id.clone(),
                recipe,
                phase: JobPhase::Queued,
                cleanup_uncertain: false,
                local_stages: Vec::new(),
                download_resume: None,
                restart_required: false,
                local_stage_settled: false,
                attempt: 0,
                retries: 0,
            });
            ids.push(id);
        }
        self.persist(next, true)?;
        Ok(ids)
    }

    pub fn start(&mut self, id: &ProfileId) -> Result<TransferAttempt, JobError> {
        let mut next = self.snapshot.clone();
        let job = next.job_mut(id)?;
        if job.phase != JobPhase::Queued || job.retries >= MAX_ATTEMPTS {
            return Err(JobError::WrongPhase);
        }
        let retry_delay = if job.retries == 0 {
            Duration::ZERO
        } else {
            Duration::from_secs(1 << (job.retries - 1))
        };
        job.attempt = job.attempt.checked_add(1).ok_or(JobError::WrongPhase)?;
        job.retries += 1;
        job.phase = JobPhase::Running;
        job.local_stage_settled = false;
        let attempt = TransferAttempt {
            id: id.clone(),
            generation: job.attempt,
            retry_delay,
        };
        self.commit(next)?;
        Ok(attempt)
    }

    pub fn update(&mut self, attempt: &TransferAttempt, update: JobUpdate) -> Result<(), JobError> {
        let mut next = self.snapshot.clone();
        let job = next.job_mut(&attempt.id)?;
        if job.attempt != attempt.generation {
            return Err(JobError::Stale);
        }
        if let JobUpdate::LocalStageRemoved(stage) = &update {
            let index = job
                .local_stages
                .iter()
                .position(|candidate| candidate.stage == *stage)
                .ok_or(JobError::WrongPhase)?;
            let current = job.local_stages[index].attempt == attempt.generation;
            if !current && !job.phase.working() {
                return Err(JobError::Stale);
            }
            job.local_stages.remove(index);
            if job
                .download_resume
                .as_ref()
                .is_some_and(|checkpoint| checkpoint.stage == *stage)
            {
                job.download_resume = None;
            }
            job.local_stage_settled |= current;
            return self.commit(next);
        }
        if !job.phase.working() {
            return Err(JobError::Stale);
        }
        match update {
            JobUpdate::DownloadAdopted(checkpoint)
                if matches!(job.phase, JobPhase::Running | JobPhase::StagePending)
                    && job.download_resume.as_ref() == Some(&checkpoint)
                    && checkpoint.valid() =>
            {
                let retained = job
                    .local_stages
                    .iter_mut()
                    .find(|record| record.stage == checkpoint.stage)
                    .ok_or(JobError::WrongPhase)?;
                retained.attempt = attempt.generation;
                job.local_stage_settled = false;
                job.phase = JobPhase::Streaming;
            }
            JobUpdate::DownloadPrefix(checkpoint)
                if job.recipe.supports_download_resume()
                    && job.phase == JobPhase::Streaming
                    && checkpoint.valid()
                    && job.current_stage()
                    && job
                        .local_stages
                        .last()
                        .is_some_and(|record| record.stage == checkpoint.stage)
                    && job.download_resume.as_ref().is_none_or(|previous| {
                        checkpoint.stage == previous.stage
                            && checkpoint.total == previous.total
                            && checkpoint.modified == previous.modified
                            && (checkpoint.offset > previous.offset || checkpoint == *previous)
                    }) =>
            {
                job.restart_required = false;
                job.download_resume = Some(checkpoint);
            }
            JobUpdate::BeginStage if job.phase == JobPhase::Running => {
                job.restart_required = job.download_resume.is_none();
                job.phase = JobPhase::StagePending
            }
            #[cfg(any(feature = "host-clients", test))]
            JobUpdate::StageRefused if job.phase == JobPhase::StagePending => {
                job.phase = JobPhase::Running;
                job.restart_required = false;
                job.local_stage_settled = true;
            }
            JobUpdate::Streaming
                if matches!(job.phase, JobPhase::Running | JobPhase::StagePending) =>
            {
                job.restart_required |= job.download_resume.is_none();
                job.phase = JobPhase::Streaming
            }
            JobUpdate::LocalStage(stage)
                if job.recipe.direction == TransferDirection::Download
                    && matches!(job.phase, JobPhase::StagePending | JobPhase::Streaming)
                    && job.local_stages.len() < MAX_LOCAL_STAGES
                    && !job.current_stage()
                    && job.download_resume.is_none()
                    && stage.valid()
                    && !job.local_stages.iter().any(|old| {
                        old.stage.name == stage.name || old.stage.identity == stage.identity
                    }) =>
            {
                job.local_stages.push(RecordedLocalStage {
                    stage,
                    attempt: attempt.generation,
                });
                job.local_stage_settled = false;
            }
            JobUpdate::ArmPublication
                if job.phase == JobPhase::Streaming
                    && (job.recipe.direction == TransferDirection::Upload
                        || job.current_stage()) =>
            {
                job.download_resume = None;
                job.restart_required = true;
                job.phase = JobPhase::PublicationArmed
            }
            JobUpdate::Published if job.phase == JobPhase::PublicationArmed => {
                job.download_resume = None;
                job.phase = JobPhase::Completed;
                job.local_stages
                    .retain(|stage| stage.attempt != attempt.generation);
            }
            JobUpdate::PublicationRefused if job.phase == JobPhase::PublicationArmed => {
                job.phase = JobPhase::Paused(PauseReason::ReviewNeeded)
            }
            JobUpdate::Pause(reason) => job.stop(JobPhase::Paused(reason)),
            JobUpdate::Retry => {
                let phase = if job.restart_required {
                    JobPhase::Paused(PauseReason::ReviewNeeded)
                } else if job.retries >= MAX_ATTEMPTS {
                    JobPhase::Paused(PauseReason::RetryLimit)
                } else {
                    JobPhase::Queued
                };
                job.stop(phase);
            }
            JobUpdate::Uncertain => job.stop(JobPhase::PublicationUncertain),
            JobUpdate::CleanupUncertain => job.cleanup_uncertain = true,
            _ => return Err(JobError::WrongPhase),
        }
        self.commit(next)
    }

    pub fn cancel(&mut self, id: &ProfileId) -> Result<(), JobError> {
        let mut next = self.snapshot.clone();
        let job = next.job_mut(id)?;
        if !job.phase.cancellable() {
            return Err(JobError::WrongPhase);
        }
        job.stop(JobPhase::Cancelled);
        self.commit(next)
    }

    /// Settles a native batch cancellation in one journal transaction.
    pub fn cancel_many(&mut self, ids: &[ProfileId]) -> Result<(), JobError> {
        if self.storage_failed {
            return Err(JobError::Storage);
        }
        let mut next = self.snapshot.clone();
        for job in &mut next.jobs {
            if ids.contains(&job.id) && job.phase.cancellable() {
                job.stop(JobPhase::Cancelled);
            }
        }
        if next != self.snapshot {
            self.commit(next)?;
        }
        Ok(())
    }

    /// Retires ownership that could not be assigned to a worker. This only
    /// changes queued rows and consumes no transfer attempt or retry budget.
    pub fn pause_queued(&mut self, ids: &[ProfileId], reason: PauseReason) -> Result<(), JobError> {
        if self.storage_failed {
            return Err(JobError::Storage);
        }
        let mut next = self.snapshot.clone();
        for job in &mut next.jobs {
            if job.phase == JobPhase::Queued && ids.contains(&job.id) {
                job.phase = JobPhase::Paused(reason);
            }
        }
        if next != self.snapshot {
            self.commit(next)?;
        }
        Ok(())
    }

    /// Settles phases still owned by a failed worker. These jobs need an
    /// explicit Resume, even when the app is subsequently reopened.
    pub fn interrupt_worker(&mut self, ids: &[ProfileId]) -> Result<(), JobError> {
        let mut next = self.snapshot.clone();
        let pause = |snapshot: &mut Snapshot| {
            for job in &mut snapshot.jobs {
                if ids.contains(&job.id) && (job.phase.working() || job.phase == JobPhase::Queued) {
                    job.stop(JobPhase::Paused(PauseReason::WorkerInterrupted));
                }
            }
        };
        pause(&mut next);
        if next == self.snapshot {
            return Ok(());
        }
        let result = self.commit(next);
        if result.is_err() {
            // Storage failure still fences the owner. Its former worker has
            // ended, so the in-memory queue must not keep showing active I/O.
            pause(&mut self.snapshot);
        }
        result
    }

    pub fn resume(&mut self, id: &ProfileId) -> Result<(), JobError> {
        let mut next = self.snapshot.clone();
        let job = next.job_mut(id)?;
        if !matches!(job.phase, JobPhase::Paused(_)) {
            return Err(JobError::WrongPhase);
        }
        job.phase = JobPhase::Queued;
        job.retries = 0;
        job.restart_required = false;
        self.commit(next)
    }

    /// Makes only process-interrupted jobs eligible for a freshly authorized
    /// foreground restart. A crash does not replenish the retry budget.
    pub fn recover_interrupted(&mut self) -> Result<Vec<ProfileId>, JobError> {
        if self.storage_failed {
            return Err(JobError::Storage);
        }
        let mut next = self.snapshot.clone();
        let mut eligible = Vec::new();
        for job in &mut next.jobs {
            if job.phase == JobPhase::Paused(PauseReason::Interrupted) {
                job.phase = if job.restart_required || !job.recipe.can_recover_automatically() {
                    JobPhase::Paused(PauseReason::ReviewNeeded)
                } else if job.retries >= MAX_ATTEMPTS {
                    JobPhase::Paused(PauseReason::RetryLimit)
                } else {
                    eligible.push(job.id.clone());
                    JobPhase::Queued
                };
            }
        }
        if next != self.snapshot {
            self.commit(next)?;
        }
        Ok(eligible)
    }

    /// Called only after exact local cleanup and absence proof. An unchanged
    /// terminal snapshot prevents a late result settling another attempt.
    pub fn settle_local_cleanup(&mut self, original: &TransferJob) -> Result<(), JobError> {
        let mut next = self.snapshot.clone();
        let job = next.job_mut(&original.id)?;
        if job != original
            || job.recipe.direction != TransferDirection::Download
            || !matches!(job.phase, JobPhase::Completed | JobPhase::Cancelled)
        {
            return Err(JobError::Stale);
        }
        job.local_stages.clear();
        job.download_resume = None;
        job.cleanup_uncertain = false;
        job.local_stage_settled = true;
        self.commit(next)
    }

    pub fn forget(&mut self, id: &ProfileId) -> Result<(), JobError> {
        let mut next = self.snapshot.clone();
        let job = next.job_mut(id)?;
        if !matches!(job.phase, JobPhase::Completed | JobPhase::Cancelled)
            || job.cleanup_uncertain
            || !job.local_stages.is_empty()
        {
            return Err(JobError::WrongPhase);
        }
        next.jobs.retain(|job| job.id != *id);
        self.commit(next)
    }

    fn commit(&mut self, next: Snapshot) -> Result<(), JobError> {
        self.persist(next, false)
    }

    fn persist(&mut self, next: Snapshot, admitting: bool) -> Result<(), JobError> {
        if self.storage_failed {
            return Err(JobError::Storage);
        }
        let result = self.journal.save(&next, admitting);
        if result == Err(JobError::QueueFull) {
            return result;
        }
        if result.is_err() {
            self.storage_failed = true;
            // An in-memory armed job cannot report a definitive outcome when
            // its updated checkpoint may have failed before or after rename.
            for job in &mut self.snapshot.jobs {
                if job.phase == JobPhase::PublicationArmed {
                    job.stop(JobPhase::PublicationUncertain);
                }
            }
            return Err(JobError::Storage);
        }
        self.snapshot = next;
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;

    fn fixture_recipe() -> TransferRecipe {
        let root = LocalIdentity {
            device: 1,
            inode: 1,
        };
        TransferRecipe {
            target: TransferTarget::Sftp {
                profile: None,
                host: "private.example".into(),
                port: 22,
                username: "test-user".into(),
                auth: SshAuth::Ask,
                pin: format!("SHA256:{}", "a".repeat(43)),
            },
            direction: TransferDirection::Download,
            source: "/private.txt".into(),
            destination: "".into(),
            connection_label: "Private SFTP".into(),
            source_label: "Remote /private.txt".into(),
            destination_label: "Documents/private.txt".into(),
            final_name: "private.txt".into(),
            source_size: Some(7),
            local_root: root,
            local_parent: root,
            local_source: None,
        }
    }

    fn store() -> (tempfile::TempDir, std::path::PathBuf, TransferJobs) {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().canonicalize().unwrap();
        let jobs = TransferJobs::open(&path).unwrap();
        (root, path, jobs)
    }

    fn upload_recipe() -> TransferRecipe {
        let mut upload = fixture_recipe();
        upload.direction = TransferDirection::Upload;
        upload.source = "private.txt".into();
        upload.destination = "/".into();
        upload.source_label = "Documents/private.txt".into();
        upload.destination_label = "Remote /private.txt".into();
        upload.local_source = Some(LocalSource {
            identity: LocalIdentity {
                device: 1,
                inode: 3,
            },
            size: 7,
            modified_seconds: 0,
            modified_nanos: 0,
            changed_seconds: 0,
            changed_nanos: 0,
        });
        upload
    }

    fn admit(jobs: &mut TransferJobs) -> ProfileId {
        jobs.admit(vec![fixture_recipe()]).unwrap().pop().unwrap()
    }

    fn arm(jobs: &mut TransferJobs, id: &ProfileId) -> TransferAttempt {
        let attempt = jobs.start(id).unwrap();
        jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
        jobs.update(&attempt, JobUpdate::Streaming).unwrap();
        jobs.update(&attempt, JobUpdate::LocalStage(stage(2)))
            .unwrap();
        jobs.update(&attempt, JobUpdate::ArmPublication).unwrap();
        attempt
    }

    fn stage(inode: u64) -> LocalStage {
        LocalStage {
            name: format!(".festerm-{}.part", ProfileId::generate()),
            identity: LocalIdentity { device: 1, inode },
        }
    }

    fn checkpointed_download(
        jobs: &mut TransferJobs,
    ) -> (ProfileId, TransferAttempt, DownloadCheckpoint) {
        let id = admit(jobs);
        let attempt = jobs.start(&id).unwrap();
        let checkpoint = DownloadCheckpoint {
            stage: stage(73),
            offset: 3,
            total: 7,
            modified: Some(19),
            prefix_sha256: [7; 32],
        };
        jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
        jobs.update(&attempt, JobUpdate::LocalStage(checkpoint.stage.clone()))
            .unwrap();
        jobs.update(&attempt, JobUpdate::Streaming).unwrap();
        jobs.update(&attempt, JobUpdate::DownloadPrefix(checkpoint.clone()))
            .unwrap();
        (id, attempt, checkpoint)
    }

    #[cfg(feature = "host-clients")]
    fn host_recipe(upload: bool, bound: bool) -> TransferRecipe {
        use festerm_host_protocol::{HostId, PrincipalId};
        use festerm_mobile_profiles::{AccountProvider, SecretRef};
        let mut recipe = if upload {
            upload_recipe()
        } else {
            fixture_recipe()
        };
        let account = TunnelAccount {
            id: ProfileId::generate().as_str().into(),
            provider: AccountProvider::Github,
            account_id: 7,
            login: "fixture".into(),
            credential: SecretRef::from_reference(
                &festerm_secret_store::SecretReference::generate(),
            ),
        };
        let scope = HostScope {
            host: HostId::new(),
            installation: HostId::new(),
            epoch: "1".into(),
        };
        let destination = DevTunnelFilesProfile {
            account: account.id.clone(),
            locator: "controlled.fixture".into(),
            host_id: scope.host.to_string(),
            host_key_fingerprint: format!("SHA256:{}", "A".repeat(43)),
            installation: scope.installation.to_string(),
            principal: PrincipalId::new().to_string(),
        };
        recipe.target = TransferTarget::Host {
            account,
            destination,
            scope,
            recovery_binding: bound.then(|| {
                RecoveryBinding::try_from(ProfileId::generate().as_str().replace('-', "")).unwrap()
            }),
        };
        recipe
    }

    #[test]
    fn started_uncheckpointed_work_requires_explicit_restart_after_transport_or_process_loss() {
        let recipes = vec![fixture_recipe(), upload_recipe()];
        #[cfg(feature = "host-clients")]
        let recipes = {
            let mut recipes = recipes;
            recipes.extend([host_recipe(false, false), host_recipe(true, true)]);
            recipes
        };
        for recipe in recipes {
            let (_temp, path, mut jobs) = store();
            let id = jobs.admit(vec![recipe]).unwrap().remove(0);
            let attempt = jobs.start(&id).unwrap();
            jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
            jobs.update(&attempt, JobUpdate::Retry).unwrap();
            assert_eq!(
                jobs.jobs()[0].phase,
                JobPhase::Paused(PauseReason::ReviewNeeded)
            );
            jobs.resume(&id).unwrap();
            let attempt = jobs.start(&id).unwrap();
            jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
            drop(jobs);
            let mut jobs = TransferJobs::open(&path).unwrap();
            assert!(jobs.recover_interrupted().unwrap().is_empty());
            assert_eq!(
                jobs.jobs()[0].phase,
                JobPhase::Paused(PauseReason::ReviewNeeded)
            );
            jobs.resume(&id).unwrap();
            assert_eq!(jobs.jobs()[0].phase, JobPhase::Queued);
        }
    }

    #[test]
    fn verified_prefix_keeps_automatic_recovery_and_first_execution_stays_automatic() {
        let (_temp, path, mut jobs) = store();
        let clean = admit(&mut jobs);
        let (id, attempt, checkpoint) = checkpointed_download(&mut jobs);
        jobs.update(&attempt, JobUpdate::Retry).unwrap();
        assert_eq!(jobs.jobs()[1].phase, JobPhase::Queued);
        assert_eq!(jobs.jobs()[1].download_resume.as_ref(), Some(&checkpoint));
        drop(jobs);
        let mut jobs = TransferJobs::open(&path).unwrap();
        assert_eq!(jobs.recover_interrupted().unwrap(), vec![clean, id]);
    }

    #[test]
    fn legacy_started_download_cannot_silently_recover_at_zero() {
        let (_temp, path, mut jobs) = store();
        let id = admit(&mut jobs);
        let attempt = jobs.start(&id).unwrap();
        jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
        drop(jobs);
        let file = path.join("transfer-jobs/jobs.json");
        let mut old: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        old["version"] = 1.into();
        let row = old["jobs"][0].as_object_mut().unwrap();
        row.remove("download_resume");
        row.remove("restart_required");
        // A V1 attempt could clean its stage and requeue after streaming, so
        // neither an empty stage list nor Queued/Running proves fresh work.
        old["jobs"][0]["local_stage_settled"] = true.into();
        for phase in [
            serde_json::json!({ "phase": "paused", "reason": "interrupted" }),
            serde_json::json!({ "phase": "queued" }),
            serde_json::json!({ "phase": "running" }),
        ] {
            old["jobs"][0]["phase"] = phase;
            fs::write(&file, serde_json::to_vec(&old).unwrap()).unwrap();
            let mut jobs = TransferJobs::open(&path).unwrap();
            assert!(jobs.recover_interrupted().unwrap().is_empty());
            assert_eq!(
                jobs.jobs()[0].phase,
                JobPhase::Paused(PauseReason::ReviewNeeded)
            );
        }
    }

    #[test]
    fn durable_download_prefix_survives_lock_and_process_loss_without_new_stage() {
        let (_temp, path, mut jobs) = store();
        let (id, first, checkpoint) = checkpointed_download(&mut jobs);
        jobs.update(&first, JobUpdate::Pause(PauseReason::DeviceLocked))
            .unwrap();
        drop(jobs);
        let mut jobs = TransferJobs::open(&path).unwrap();
        assert_eq!(jobs.jobs()[0].download_resume.as_ref(), Some(&checkpoint));
        assert_eq!(
            jobs.jobs()[0].phase,
            JobPhase::Paused(PauseReason::DeviceLocked)
        );
        jobs.resume(&id).unwrap();
        let second = jobs.start(&id).unwrap();
        assert_eq!(
            jobs.update(&first, JobUpdate::DownloadPrefix(checkpoint.clone())),
            Err(JobError::Stale)
        );
        jobs.update(&second, JobUpdate::BeginStage).unwrap();
        assert_eq!(
            jobs.update(&second, JobUpdate::LocalStage(stage(74))),
            Err(JobError::WrongPhase)
        );
        let mut forged = checkpoint.clone();
        forged.prefix_sha256[0] ^= 1;
        assert_eq!(
            jobs.update(&second, JobUpdate::DownloadAdopted(forged)),
            Err(JobError::WrongPhase)
        );
        jobs.update(&second, JobUpdate::DownloadAdopted(checkpoint.clone()))
            .unwrap();
        assert_eq!(jobs.jobs()[0].local_stages.len(), 1);
        assert_eq!(jobs.jobs()[0].local_stages[0].attempt, second.generation);
        assert_eq!(jobs.jobs()[0].local_stages[0].stage, checkpoint.stage);
        drop(jobs);
        let mut jobs = TransferJobs::open(&path).unwrap();
        assert_eq!(
            jobs.jobs()[0].phase,
            JobPhase::Paused(PauseReason::Interrupted)
        );
        assert_eq!(jobs.jobs()[0].download_resume, Some(checkpoint));
        assert_eq!(jobs.recover_interrupted().unwrap(), vec![id]);
    }

    #[test]
    fn download_prefix_cannot_regress_change_source_or_own_another_stage() {
        let (_temp, _path, mut jobs) = store();
        let (_id, attempt, checkpoint) = checkpointed_download(&mut jobs);
        for kind in 0..5 {
            let mut changed = checkpoint.clone();
            match kind {
                0 => changed.offset -= 1,
                1 => changed.total += 1,
                2 => changed.modified = Some(20),
                3 => changed.prefix_sha256[0] ^= 1,
                _ => changed.stage.identity.inode += 1,
            }
            assert_eq!(
                jobs.update(&attempt, JobUpdate::DownloadPrefix(changed)),
                Err(JobError::WrongPhase)
            );
            assert_eq!(jobs.jobs()[0].download_resume.as_ref(), Some(&checkpoint));
        }
        jobs.update(&attempt, JobUpdate::DownloadPrefix(checkpoint.clone()))
            .unwrap();
        let mut advanced = checkpoint;
        advanced.offset = 7;
        advanced.prefix_sha256 = [9; 32];
        jobs.update(&attempt, JobUpdate::DownloadPrefix(advanced.clone()))
            .unwrap();
        assert_eq!(jobs.jobs()[0].download_resume, Some(advanced));
    }

    #[test]
    fn cancelled_and_armed_downloads_never_retain_a_resumable_prefix() {
        let (_temp, path, mut jobs) = store();
        let (cancelled, _attempt, _checkpoint) = checkpointed_download(&mut jobs);
        jobs.cancel(&cancelled).unwrap();
        assert!(jobs.jobs()[0].download_resume.is_none());
        assert_eq!(jobs.resume(&cancelled), Err(JobError::WrongPhase));
        let (armed, attempt, checkpoint) = checkpointed_download(&mut jobs);
        jobs.update(&attempt, JobUpdate::ArmPublication).unwrap();
        assert!(jobs.jobs()[1].download_resume.is_none());
        assert_eq!(
            jobs.update(&attempt, JobUpdate::DownloadPrefix(checkpoint)),
            Err(JobError::WrongPhase)
        );
        jobs.cancel(&armed).unwrap();
        drop(jobs);
        let mut jobs = TransferJobs::open(&path).unwrap();
        assert_eq!(jobs.jobs()[1].phase, JobPhase::PublicationUncertain);
        assert!(jobs.jobs()[1].download_resume.is_none());
        assert_eq!(jobs.resume(&armed), Err(JobError::WrongPhase));
    }

    #[test]
    fn version_one_journal_migrates_without_inventing_a_resumable_prefix() {
        let (_temp, path, mut jobs) = store();
        let id = admit(&mut jobs);
        drop(jobs);
        let file = path.join("transfer-jobs/jobs.json");
        let mut old: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        old["version"] = 1.into();
        old["jobs"][0]
            .as_object_mut()
            .unwrap()
            .remove("download_resume");
        fs::write(&file, serde_json::to_vec(&old).unwrap()).unwrap();
        let jobs = TransferJobs::open(&path).unwrap();
        assert_eq!(jobs.jobs()[0].id, id);
        assert!(jobs.jobs()[0].download_resume.is_none());
        let migrated: serde_json::Value =
            serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(migrated["version"], 2);
        drop(jobs);
        let mut injected = migrated;
        injected["version"] = 1.into();
        injected["jobs"][0]["download_resume"] = serde_json::json!({
            "stage": { "name": format!(".festerm-{}.part", ProfileId::generate()),
                "identity": { "device": 1, "inode": 73 } },
            "offset": 3, "total": 7, "modified": 19, "prefix_sha256": vec![7u8; 32]
        });
        fs::write(&file, serde_json::to_vec(&injected).unwrap()).unwrap();
        assert!(matches!(TransferJobs::open(&path), Err(JobError::Storage)));
    }

    #[test]
    fn download_prefix_storage_failure_keeps_last_ack_and_preserves_possible_new_commit() {
        let (_temp, path, mut jobs) = store();
        let (_id, attempt, checkpoint) = checkpointed_download(&mut jobs);
        let mut advanced = checkpoint.clone();
        advanced.offset = 5;
        advanced.prefix_sha256 = [8; 32];
        jobs.journal.fail_directory_sync = true;
        assert_eq!(
            jobs.update(&attempt, JobUpdate::DownloadPrefix(advanced.clone())),
            Err(JobError::Storage)
        );
        assert!(!jobs.current(&attempt));
        assert_eq!(jobs.jobs()[0].download_resume.as_ref(), Some(&checkpoint));
        assert_eq!(
            jobs.update(&attempt, JobUpdate::DownloadPrefix(advanced.clone())),
            Err(JobError::Storage)
        );
        drop(jobs);
        // The injected error occurred after rename. A fresh reader must retain
        // the possible later checkpoint rather than erase its private stage.
        let jobs = TransferJobs::open(&path).unwrap();
        assert_eq!(jobs.jobs()[0].download_resume, Some(advanced));
        assert_eq!(
            jobs.jobs()[0].phase,
            JobPhase::Paused(PauseReason::Interrupted)
        );
    }

    #[test]
    fn local_cleanup_settlement_requires_same_terminal_download_and_never_clears_unknown_publication(
    ) {
        let (_temp, _path, mut jobs) = store();
        let id = admit(&mut jobs);
        let attempt = jobs.start(&id).unwrap();
        jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
        let owned = stage(42);
        jobs.update(&attempt, JobUpdate::LocalStage(owned.clone()))
            .unwrap();
        jobs.update(&attempt, JobUpdate::CleanupUncertain).unwrap();
        jobs.cancel(&id).unwrap();
        let old = jobs.jobs()[0].clone();
        jobs.update(&attempt, JobUpdate::LocalStageRemoved(owned))
            .unwrap();
        assert_eq!(jobs.settle_local_cleanup(&old), Err(JobError::Stale));
        let current = jobs.jobs()[0].clone();
        jobs.settle_local_cleanup(&current).unwrap();
        jobs.forget(&id).unwrap();

        let uncertain = admit(&mut jobs);
        arm(&mut jobs, &uncertain);
        jobs.cancel(&uncertain).unwrap();
        let original = jobs.jobs()[0].clone();
        assert_eq!(original.phase, JobPhase::PublicationUncertain);
        assert_eq!(jobs.settle_local_cleanup(&original), Err(JobError::Stale));
        assert_eq!(jobs.jobs()[0], original);
        assert_eq!(jobs.forget(&uncertain), Err(JobError::WrongPhase));

        let upload = jobs.admit(vec![upload_recipe()]).unwrap().remove(0);
        let attempt = jobs.start(&upload).unwrap();
        jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
        jobs.cancel(&upload).unwrap();
        let original = jobs
            .jobs()
            .iter()
            .find(|job| job.id == upload)
            .unwrap()
            .clone();
        assert_eq!(jobs.settle_local_cleanup(&original), Err(JobError::Stale));
    }

    #[test]
    fn restart_pauses_queued_work_and_keeps_publication_uncertainty_sticky() {
        let (_temp, path, mut jobs) = store();
        let armed = admit(&mut jobs);
        let queued = admit(&mut jobs);
        let old_attempt = arm(&mut jobs, &armed);
        drop(jobs);
        let mut jobs = TransferJobs::open(&path).unwrap();
        assert_eq!(jobs.jobs()[0].phase, JobPhase::PublicationUncertain);
        assert_eq!(
            jobs.jobs()[1].phase,
            JobPhase::Paused(PauseReason::Interrupted)
        );
        assert_eq!(
            jobs.update(&old_attempt, JobUpdate::Published),
            Err(JobError::Stale)
        );
        assert_eq!(jobs.resume(&armed), Err(JobError::WrongPhase));
        assert_eq!(jobs.cancel(&armed), Err(JobError::WrongPhase));
        assert_eq!(jobs.forget(&armed), Err(JobError::WrongPhase));
        jobs.resume(&queued).unwrap();
        assert_eq!(jobs.jobs()[1].phase, JobPhase::Queued);
    }

    #[test]
    fn cancellation_does_not_retire_the_publication_barrier() {
        let (_temp, path, mut jobs) = store();
        let id = admit(&mut jobs);
        let attempt = arm(&mut jobs, &id);
        jobs.cancel(&id).unwrap();
        assert_eq!(jobs.jobs()[0].phase, JobPhase::PublicationUncertain);
        assert_eq!(
            jobs.update(&attempt, JobUpdate::Published),
            Err(JobError::Stale)
        );
        drop(jobs);
        assert_eq!(
            TransferJobs::open(&path).unwrap().jobs()[0].phase,
            JobPhase::PublicationUncertain
        );
    }

    #[test]
    fn native_batch_cancel_preserves_terminal_results_and_fences_all_selected_attempts() {
        let (_temp, path, mut jobs) = store();
        let armed = admit(&mut jobs);
        let running = admit(&mut jobs);
        let paused = admit(&mut jobs);
        let queued = admit(&mut jobs);
        let completed = admit(&mut jobs);
        let unrelated = admit(&mut jobs);
        let armed_attempt = arm(&mut jobs, &armed);
        let running_attempt = jobs.start(&running).unwrap();
        jobs.pause_queued(std::slice::from_ref(&paused), PauseReason::SystemStopped)
            .unwrap();
        let completed_attempt = arm(&mut jobs, &completed);
        jobs.update(&completed_attempt, JobUpdate::Published)
            .unwrap();
        let ids = [armed, running, paused, queued, completed];
        jobs.cancel_many(&ids).unwrap();
        assert_eq!(jobs.jobs()[0].phase, JobPhase::PublicationUncertain);
        assert_eq!(
            jobs.jobs()[1..4]
                .iter()
                .map(|job| job.phase)
                .collect::<Vec<_>>(),
            [JobPhase::Cancelled; 3]
        );
        assert_eq!(jobs.jobs()[4].phase, JobPhase::Completed);
        assert_eq!(jobs.jobs()[5].id, unrelated);
        assert_eq!(jobs.jobs()[5].phase, JobPhase::Queued);
        assert!(!jobs.current(&running_attempt));
        assert_eq!(
            jobs.update(&armed_attempt, JobUpdate::Published),
            Err(JobError::Stale)
        );
        jobs.journal.fail_directory_sync = true;
        jobs.cancel_many(&ids).unwrap(); // Duplicate stop does not write a new snapshot.
        drop(jobs);
        let jobs = TransferJobs::open(&path).unwrap();
        assert_eq!(jobs.jobs()[0].phase, JobPhase::PublicationUncertain);
        assert_eq!(
            jobs.jobs()[1..4]
                .iter()
                .map(|job| job.phase)
                .collect::<Vec<_>>(),
            [JobPhase::Cancelled; 3]
        );
        assert_eq!(jobs.jobs()[4].phase, JobPhase::Completed);
    }

    #[test]
    fn retries_are_bounded_and_callbacks_cannot_own_the_next_attempt() {
        let (_temp, _path, mut jobs) = store();
        let id = admit(&mut jobs);
        let mut first = None;
        for delay in [0, 1, 2, 4] {
            let attempt = jobs.start(&id).unwrap();
            assert_eq!(attempt.retry_delay, Duration::from_secs(delay));
            assert!(jobs.current(&attempt));
            if let Some(old) = &first {
                assert!(!jobs.current(old));
                assert_eq!(
                    jobs.update(old, JobUpdate::Pause(PauseReason::DeviceLocked)),
                    Err(JobError::Stale)
                );
            } else {
                first = Some(attempt.clone());
            }
            jobs.update(&attempt, JobUpdate::Retry).unwrap();
        }
        assert_eq!(
            jobs.jobs()[0].phase,
            JobPhase::Paused(PauseReason::RetryLimit)
        );
        jobs.resume(&id).unwrap();
        assert_eq!(jobs.start(&id).unwrap().generation, 5);
    }

    #[test]
    fn interrupted_recovery_cannot_reset_the_retry_budget_or_override_system_stop() {
        let (_temp, path, mut jobs) = store();
        let id = admit(&mut jobs);
        let stopped = admit(&mut jobs);
        let stop_attempt = jobs.start(&stopped).unwrap();
        jobs.update(&stop_attempt, JobUpdate::Pause(PauseReason::SystemStopped))
            .unwrap();
        for generation in 1..=u64::from(MAX_ATTEMPTS) {
            assert_eq!(jobs.start(&id).unwrap().generation, generation);
            drop(jobs);
            jobs = TransferJobs::open(&path).unwrap();
            let remaining = jobs.recover_interrupted().unwrap();
            if generation == u64::from(MAX_ATTEMPTS) {
                assert!(remaining.is_empty());
                assert_eq!(
                    jobs.jobs()[0].phase,
                    JobPhase::Paused(PauseReason::RetryLimit)
                );
            } else {
                assert_eq!(remaining.as_slice(), std::slice::from_ref(&id));
            }
            assert_eq!(
                jobs.jobs()[1].phase,
                JobPhase::Paused(PauseReason::SystemStopped)
            );
        }
    }

    #[test]
    fn confirmed_stage_refusal_does_not_create_or_clear_cleanup_uncertainty() {
        let (_temp, _path, mut jobs) = store();
        let ids = jobs.admit(vec![upload_recipe(), upload_recipe()]).unwrap();
        for (index, id) in ids.iter().enumerate() {
            let attempt = jobs.start(id).unwrap();
            assert_eq!(
                jobs.update(&attempt, JobUpdate::StageRefused),
                Err(JobError::WrongPhase)
            );
            if index == 1 {
                jobs.update(&attempt, JobUpdate::CleanupUncertain).unwrap();
            }
            jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
            jobs.update(&attempt, JobUpdate::StageRefused).unwrap();
            assert_eq!(jobs.jobs()[index].phase, JobPhase::Running);
            jobs.update(&attempt, JobUpdate::Pause(PauseReason::ReviewNeeded))
                .unwrap();
            assert_eq!(jobs.jobs()[index].cleanup_uncertain, index == 1);
        }
    }

    #[test]
    fn cold_sftp_upload_needs_review_of_the_remote_destination() {
        let (_temp, path, mut jobs) = store();
        jobs.admit(vec![upload_recipe()]).unwrap();
        drop(jobs);
        let mut jobs = TransferJobs::open(&path).unwrap();
        assert!(jobs.recover_interrupted().unwrap().is_empty());
        assert_eq!(
            jobs.jobs()[0].phase,
            JobPhase::Paused(PauseReason::ReviewNeeded)
        );
    }

    #[test]
    fn interrupted_download_preserves_bounded_stage_ownership_across_generations() {
        let (_temp, path, mut jobs) = store();
        let id = admit(&mut jobs);
        let stages: Vec<_> = (2..=5).map(stage).collect();
        let mut retired = None;
        for (index, stage) in stages.iter().enumerate() {
            let attempt = jobs.start(&id).unwrap();
            jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
            jobs.update(&attempt, JobUpdate::Streaming).unwrap();
            assert_eq!(
                jobs.update(&attempt, JobUpdate::ArmPublication),
                Err(JobError::WrongPhase)
            );
            jobs.update(&attempt, JobUpdate::LocalStage(stage.clone()))
                .unwrap();
            jobs.update(&attempt, JobUpdate::Retry).unwrap();
            assert_eq!(
                jobs.jobs()[0].phase,
                JobPhase::Paused(PauseReason::ReviewNeeded)
            );
            if index + 1 < stages.len() {
                // No uncheckpointed prefix may be silently discarded. Each
                // new empty stage here represents an explicit Restart action.
                jobs.resume(&id).unwrap();
            }
            retired = Some(attempt);
        }
        drop(jobs);
        let mut jobs = TransferJobs::open(&path).unwrap();
        assert_eq!(jobs.jobs()[0].local_stages.len(), MAX_LOCAL_STAGES);
        jobs.resume(&id).unwrap();
        let attempt = jobs.start(&id).unwrap();
        jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
        jobs.update(&attempt, JobUpdate::Streaming).unwrap();
        assert_eq!(
            jobs.update(&attempt, JobUpdate::LocalStage(stage(6))),
            Err(JobError::WrongPhase)
        );
        assert_eq!(
            jobs.update(
                &retired.unwrap(),
                JobUpdate::LocalStageRemoved(stages[0].clone())
            ),
            Err(JobError::Stale)
        );
        let mut mismatched = stages[0].clone();
        mismatched.identity.inode = 6;
        assert_eq!(
            jobs.update(&attempt, JobUpdate::LocalStageRemoved(mismatched)),
            Err(JobError::WrongPhase)
        );
        jobs.update(&attempt, JobUpdate::LocalStageRemoved(stages[0].clone()))
            .unwrap();
        jobs.update(&attempt, JobUpdate::LocalStage(stage(6)))
            .unwrap();
        jobs.update(&attempt, JobUpdate::ArmPublication).unwrap();
        jobs.update(&attempt, JobUpdate::Published).unwrap();
        assert_eq!(jobs.jobs()[0].local_stages.len(), 3);
        assert_eq!(jobs.forget(&id), Err(JobError::WrongPhase));
    }

    #[test]
    fn unrecorded_stage_after_interruption_cannot_be_forgotten() {
        let (_temp, path, mut jobs) = store();
        let id = admit(&mut jobs);
        let attempt = jobs.start(&id).unwrap();
        jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
        drop(jobs);
        let mut jobs = TransferJobs::open(&path).unwrap();
        assert!(jobs.jobs()[0].cleanup_uncertain);
        jobs.cancel(&id).unwrap();
        assert_eq!(jobs.forget(&id), Err(JobError::WrongPhase));
    }

    #[test]
    fn failed_worker_launch_pauses_only_queued_work_without_consuming_attempts() {
        let (_temp, path, mut jobs) = store();
        let active = admit(&mut jobs);
        let waiting = admit(&mut jobs);
        let unrelated = admit(&mut jobs);
        let running = jobs.start(&active).unwrap();
        jobs.pause_queued(&[active, waiting.clone()], PauseReason::RuntimeUnavailable)
            .unwrap();
        assert!(jobs.current(&running));
        assert_eq!(
            jobs.jobs()[1].phase,
            JobPhase::Paused(PauseReason::RuntimeUnavailable)
        );
        assert_eq!(jobs.jobs()[2].id, unrelated);
        assert_eq!(jobs.jobs()[2].phase, JobPhase::Queued);
        drop(jobs);
        let mut jobs = TransferJobs::open(&path).unwrap();
        assert_eq!(
            jobs.jobs()[1].phase,
            JobPhase::Paused(PauseReason::RuntimeUnavailable)
        );
        jobs.resume(&waiting).unwrap();
        let attempt = jobs.start(&waiting).unwrap();
        assert_eq!(attempt.generation, 1);
        assert_eq!(attempt.retry_delay, Duration::ZERO);
    }

    #[cfg(feature = "host-clients")]
    #[test]
    fn cold_host_upload_is_eligible_only_with_prepared_root_binding() {
        use festerm_host_protocol::{HostId, PrincipalId};
        use festerm_mobile_profiles::{AccountProvider, SecretRef};
        let (_temp, path, mut jobs) = store();
        let scope = HostScope {
            host: HostId::new(),
            installation: HostId::new(),
            epoch: "1".into(),
        };
        let account = TunnelAccount {
            id: "account".into(),
            provider: AccountProvider::Github,
            account_id: 1,
            login: "owner".into(),
            credential: SecretRef::parse(ProfileId::generate().as_str()).unwrap(),
        };
        let destination = DevTunnelFilesProfile {
            account: account.id.clone(),
            locator: "owned.example".into(),
            host_id: scope.host.to_string(),
            host_key_fingerprint: format!("SHA256:{}", "a".repeat(43)),
            installation: scope.installation.to_string(),
            principal: PrincipalId::new().to_string(),
        };
        let binding =
            RecoveryBinding::try_from(ProfileId::generate().as_str().replace('-', "")).unwrap();
        let recipes = [None, Some(binding)]
            .into_iter()
            .map(|recovery_binding| {
                let mut upload = upload_recipe();
                upload.target = TransferTarget::Host {
                    account: account.clone(),
                    destination: destination.clone(),
                    scope: scope.clone(),
                    recovery_binding,
                };
                upload
            })
            .collect();
        let ids = jobs.admit(recipes).unwrap();
        drop(jobs);
        let mut jobs = TransferJobs::open(&path).unwrap();
        assert_eq!(jobs.recover_interrupted().unwrap(), ids[1..]);
        assert_eq!(
            jobs.jobs()[0].phase,
            JobPhase::Paused(PauseReason::ReviewNeeded)
        );
    }

    #[test]
    fn invalid_batch_and_modified_stage_cannot_replace_durable_intent() {
        let (_temp, _path, mut jobs) = store();
        let mut invalid = fixture_recipe();
        invalid.final_name = "../elsewhere".into();
        assert_eq!(
            jobs.admit(vec![fixture_recipe(), invalid]),
            Err(JobError::InvalidRecipe)
        );
        assert!(jobs.jobs().is_empty());
        let id = admit(&mut jobs);
        let attempt = jobs.start(&id).unwrap();
        jobs.update(&attempt, JobUpdate::Streaming).unwrap();
        let original = stage(3);
        let mut invalid = original.clone();
        invalid.name = "../private.txt".into();
        assert_eq!(
            jobs.update(&attempt, JobUpdate::LocalStage(invalid)),
            Err(JobError::WrongPhase)
        );
        jobs.update(&attempt, JobUpdate::LocalStage(original.clone()))
            .unwrap();
        assert_eq!(
            jobs.update(&attempt, JobUpdate::LocalStage(stage(4))),
            Err(JobError::WrongPhase)
        );
        assert_eq!(jobs.jobs()[0].local_stages[0].stage, original);
        assert!(!format!("{:?}", jobs.jobs()[0]).contains("private"));
    }

    #[test]
    fn captured_labels_round_trip_without_becoming_authority_or_diagnostics() {
        let (_temp, path, mut jobs) = store();
        for invalid in [
            "a\nfolder".into(),
            "a\u{202e}folder".into(),
            "x".repeat(MAX_PATH_BYTES + 1),
        ] {
            let mut recipe = fixture_recipe();
            recipe.destination_label = invalid;
            assert_eq!(jobs.admit(vec![recipe]), Err(JobError::InvalidRecipe));
        }
        for invalid in [
            "a\rhost".into(),
            "a\u{202e}host".into(),
            "x".repeat(MAX_CONNECTION_LABEL_BYTES + 1),
        ] {
            let mut recipe = fixture_recipe();
            recipe.connection_label = invalid;
            assert_eq!(jobs.admit(vec![recipe]), Err(JobError::InvalidRecipe));
        }
        let mut recipe = fixture_recipe();
        recipe.connection_label = "Visible Connection".into();
        recipe.source_label = "Remote /Visible School Files/notes.txt".into();
        recipe.destination_label = "Documents/notes.txt".into();
        jobs.admit(vec![recipe.clone()]).unwrap();
        drop(jobs);
        let jobs = TransferJobs::open(&path).unwrap();
        let restored = &jobs.jobs()[0].recipe;
        assert_eq!(restored.connection_label, recipe.connection_label);
        assert_eq!(restored.source_label, recipe.source_label);
        assert_eq!(restored.destination_label, recipe.destination_label);
        assert_eq!(restored.source, "/private.txt");
        assert_eq!(restored.final_name, "private.txt");
        let debug = format!("{restored:?}");
        assert!(
            !debug.contains("Visible School Files")
                && !debug.contains("notes.txt")
                && !debug.contains("Visible Connection")
        );
    }

    #[test]
    fn serialized_capacity_refusal_preserves_existing_jobs_and_future_admission() {
        let (_temp, path, mut jobs) = store();
        let first = admit(&mut jobs);
        let mut large = fixture_recipe();
        // Exercise JSON escaping at the path and label limits. All entries
        // still pass the journal's per-recipe bounds.
        large.source = format!("/{}", "\u{1}".repeat(MAX_PATH_BYTES - 1));
        large.destination = "\u{1}".repeat(MAX_PATH_BYTES);
        large.source_label = "\"".repeat(MAX_PATH_BYTES);
        large.destination_label = "\"".repeat(MAX_PATH_BYTES);
        let admitted = jobs.admit(vec![large.clone(); 56]).unwrap();
        let journal = path.join("transfer-jobs/jobs.json");
        let original = fs::read(&journal).unwrap();
        assert_eq!(jobs.admit(vec![large; 7]), Err(JobError::QueueFull));
        assert_eq!(fs::read(&journal).unwrap(), original);
        assert_eq!(jobs.jobs().len(), admitted.len() + 1);
        assert!(jobs.start(&first).is_ok());
        assert_eq!(jobs.admit(vec![fixture_recipe()]).unwrap().len(), 1);
    }

    #[test]
    fn directory_sync_failure_refuses_new_operations_and_never_resolves_armed_state() {
        let (_temp, _path, mut jobs) = store();
        let id = admit(&mut jobs);
        let attempt = arm(&mut jobs, &id);
        jobs.journal.fail_directory_sync = true;
        assert_eq!(
            jobs.update(&attempt, JobUpdate::Published),
            Err(JobError::Storage)
        );
        assert_eq!(jobs.jobs()[0].phase, JobPhase::PublicationUncertain);
        jobs.journal.fail_directory_sync = false;
        assert_eq!(jobs.admit(vec![fixture_recipe()]), Err(JobError::Storage));
    }

    #[test]
    fn validates_existing_storage_without_overwriting_corrupt_or_linked_files() {
        use std::os::unix::fs::symlink;
        let (_temp, path, mut jobs) = store();
        let id = admit(&mut jobs);
        let journal = path.join("transfer-jobs/jobs.json");
        let original = fs::read(&journal).unwrap();
        let sibling = journal.with_file_name("unrelated");
        fs::hard_link(&journal, &sibling).unwrap();
        assert_eq!(jobs.start(&id), Err(JobError::Storage));
        assert!(matches!(TransferJobs::open(&path), Err(JobError::Storage)));
        fs::remove_file(&journal).unwrap();
        symlink(&sibling, &journal).unwrap();
        assert!(matches!(TransferJobs::open(&path), Err(JobError::Storage)));
        assert_eq!(fs::read(&sibling).unwrap(), original);
        fs::remove_file(&journal).unwrap();
        fs::rename(&sibling, &journal).unwrap();
        let invalid = br#"{"version":1,"jobs":[],"unexpected":true}"#;
        fs::write(&journal, invalid).unwrap();
        assert!(matches!(TransferJobs::open(&path), Err(JobError::Storage)));
        assert_eq!(fs::read(&journal).unwrap(), invalid);
        fs::OpenOptions::new()
            .write(true)
            .open(&journal)
            .unwrap()
            .set_len(8 * 1024 * 1024)
            .unwrap();
        assert!(matches!(TransferJobs::open(&path), Err(JobError::Storage)));
    }
}
