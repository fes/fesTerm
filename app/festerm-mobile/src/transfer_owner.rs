//! View-independent execution of explicitly admitted, journaled transfer jobs.

use super::files::{RowState, TransferRow};
use super::transfer_jobs::{
    DownloadCheckpoint, JobError, JobPhase, JobUpdate, LocalStage, PauseReason, TransferAttempt,
    TransferJobs, TransferRecipe,
};
use super::transfer_time::{StartFailure, Stop, TimeLease, TransferTime};
use festerm_mobile_profiles::ProfileId;
use festerm_sftp::CancelToken;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};

mod cleanup;

const MAX_BATCHES: usize = 4;
const MAX_BATCH: usize = 32;
type ProgressMap = Arc<Mutex<HashMap<ProfileId, (u64, Option<u64>)>>>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ClearStatus {
    Idle,
    Pending,
    Blocked,
    StorageFailed,
}

impl ClearStatus {
    pub(super) fn message(self) -> Option<&'static str> {
        match self {
            Self::Idle => None,
            Self::Pending => Some("Cleaning up temporary files…"),
            Self::Blocked => Some("Some temporary files still need cleanup."),
            Self::StorageFailed => {
                Some("Couldn't update transfer history. Restart fesTerm to retry.")
            }
        }
    }
}

type WakeRelay = Arc<Mutex<eframe::egui::Context>>;

fn repaint(wake: &WakeRelay) {
    let context = wake.lock().unwrap_or_else(|p| p.into_inner()).clone();
    context.request_repaint();
}

pub(super) enum AttemptFailure {
    Transport,
    Review,
    Authority,
    Locked,
    Uncertain,
    Stopped(super::transfer_time::Stop),
}

#[cfg(all(test, not(any(target_os = "ios", target_os = "android"))))]
mod tests {
    use super::*;
    use crate::transfer_jobs::{TransferDirection, TransferTarget};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn native_progress_has_a_real_fraction_when_a_listing_omitted_size() {
        assert_eq!(
            native_progress(32, Some(64), 0, 1),
            (500_000, Some(1_000_000))
        );
        assert_eq!(
            native_progress(0, Some(0), 1, 2),
            (1_000_000, Some(2_000_000))
        );
        assert_eq!(
            native_progress(u64::MAX, Some(u64::MAX), 0, 1),
            (1_000_000, Some(1_000_000))
        );
        assert_eq!(
            native_progress(32, Some(64), 1, 2),
            (1_500_000, Some(2_000_000))
        );
        assert_eq!(native_progress(0, None, 0, 2), (0, Some(2_000_000)));
    }

    pub(super) struct Engine(AtomicUsize);
    impl JobEngine for Engine {
        fn run(&self, _: &TransferRecipe, _: &AttemptContext) -> Result<(), AttemptFailure> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Err(AttemptFailure::Review)
        }
    }

    pub(super) fn fixture() -> (
        tempfile::TempDir,
        Arc<TransferOwner>,
        TransferRecipe,
        Arc<Engine>,
    ) {
        let directory = tempfile::tempdir().unwrap();
        let documents = directory.path().join("Documents");
        std::fs::create_dir(&documents).unwrap();
        std::fs::write(documents.join("source.txt"), b"source").unwrap();
        let binding =
            crate::transfer_local::capture(&documents, TransferDirection::Upload, "source.txt")
                .unwrap();
        let recipe = TransferRecipe {
            connection_label: "Test SFTP".into(),
            target: TransferTarget::Sftp {
                profile: None,
                host: "localhost".into(),
                port: 22,
                username: "test".into(),
                auth: festerm_mobile_profiles::SshAuth::Ask,
                pin: format!("SHA256:{}", "A".repeat(43)),
            },
            direction: TransferDirection::Upload,
            source: "source.txt".into(),
            destination: "/uploads".into(),
            final_name: "source.txt".into(),
            source_label: "Documents/source.txt".into(),
            destination_label: "/uploads".into(),
            local_root: binding.root,
            local_parent: binding.parent,
            local_source: binding.source,
            source_size: binding.source.map(|source| source.size),
        };
        let engine = Arc::new(Engine(AtomicUsize::new(0)));
        let time = Arc::new(TransferTime::default());
        time.foreground(None);
        let jobs = TransferJobs::open(directory.path()).unwrap();
        let owner = Arc::new(TransferOwner::new(jobs, time, engine.clone(), documents));
        (directory, owner, recipe, engine)
    }

    #[test]
    fn unavailable_native_time_never_starts_transfer_io_and_retains_a_resumable_job() {
        let (_directory, owner, recipe, engine) = fixture();
        let ids = owner
            .enqueue(vec![recipe], &eframe::egui::Context::default())
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while owner.state.lock().unwrap().batches != 0 && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(owner.state.lock().unwrap().batches, 0);
        assert_eq!(engine.0.load(Ordering::SeqCst), 0);
        let jobs = owner.journal.lock().unwrap();
        let job = jobs.jobs().iter().find(|job| job.id == ids[0]).unwrap();
        assert_eq!(job.phase, JobPhase::Paused(PauseReason::RuntimeUnavailable));
    }

    fn reserve_for_worker(owner: &TransferOwner, ids: &[ProfileId]) -> Vec<CancelToken> {
        let mut state = owner.state.lock().unwrap();
        state.batches += 1;
        ids.iter()
            .map(|id| {
                let cancel = CancelToken::new();
                assert!(state.jobs.insert(id.clone(), cancel.clone()).is_none());
                cancel
            })
            .collect()
    }

    #[test]
    fn panicking_worker_releases_capacity_and_leaves_its_jobs_for_explicit_resume() {
        let (directory, owner, mut recipe, _) = fixture();
        recipe.direction = TransferDirection::Download;
        recipe.source = "/source.txt".into();
        recipe.destination = String::new();
        recipe.local_parent = recipe.local_root;
        recipe.local_source = None;
        let ids = owner
            .journal
            .lock()
            .unwrap()
            .admit(vec![recipe.clone(), recipe])
            .unwrap();
        let tokens = reserve_for_worker(&owner, &ids);
        let stage = crate::transfer_jobs::LocalStage {
            name: format!(".festerm-{}.part", ProfileId::generate()),
            identity: crate::transfer_jobs::LocalIdentity {
                device: 1,
                inode: 2,
            },
        };
        run_batch_worker(&ids, &owner.journal, &owner.state, &owner.wake, |_| {
            {
                let mut jobs = owner.journal.lock().unwrap();
                let attempt = jobs.start(&ids[0]).unwrap();
                jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
                jobs.update(&attempt, JobUpdate::LocalStage(stage.clone()))
                    .unwrap();
                jobs.update(&attempt, JobUpdate::Streaming).unwrap();
            }
            panic!("injected engine worker panic");
        });
        assert!(tokens.iter().all(CancelToken::is_cancelled));
        assert_eq!(owner.state.lock().unwrap().batches, 0);
        assert!(owner.state.lock().unwrap().jobs.is_empty());
        drop(owner);
        let mut jobs = TransferJobs::open(directory.path()).unwrap();
        assert!(jobs
            .jobs()
            .iter()
            .all(|job| job.phase == JobPhase::Paused(PauseReason::WorkerInterrupted)));
        assert_eq!(jobs.jobs()[0].local_stages[0].stage, stage);
        assert!(jobs.recover_interrupted().unwrap().is_empty());
        jobs.resume(&ids[0]).unwrap();
        assert_eq!(jobs.start(&ids[0]).unwrap().generation, 2);
    }

    #[test]
    fn worker_panic_after_arming_publication_preserves_uncertainty_and_other_batches() {
        let (directory, owner, recipe, _) = fixture();
        let ids = owner
            .journal
            .lock()
            .unwrap()
            .admit(vec![recipe.clone(), recipe.clone(), recipe.clone(), recipe])
            .unwrap();
        let current = &ids[..3];
        let unrelated = &ids[3..];
        let tokens = reserve_for_worker(&owner, current);
        let unrelated_tokens = reserve_for_worker(&owner, unrelated);
        let unrelated_attempt = {
            let mut jobs = owner.journal.lock().unwrap();
            jobs.cancel(&current[1]).unwrap();
            let completed = jobs.start(&current[2]).unwrap();
            jobs.update(&completed, JobUpdate::Streaming).unwrap();
            jobs.update(&completed, JobUpdate::ArmPublication).unwrap();
            jobs.update(&completed, JobUpdate::Published).unwrap();
            jobs.start(&unrelated[0]).unwrap()
        };
        run_batch_worker(current, &owner.journal, &owner.state, &owner.wake, |_| {
            {
                let mut jobs = owner.journal.lock().unwrap();
                let attempt = jobs.start(&current[0]).unwrap();
                jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
                jobs.update(&attempt, JobUpdate::Streaming).unwrap();
                jobs.update(&attempt, JobUpdate::ArmPublication).unwrap();
            }
            panic!("injected panic after publication intent");
        });
        {
            let state = owner.state.lock().unwrap();
            assert_eq!(state.batches, 1);
            assert_eq!(state.jobs.len(), 1);
            assert!(state.jobs.contains_key(&unrelated[0]));
        }
        assert!(tokens.iter().all(CancelToken::is_cancelled));
        assert!(!unrelated_tokens[0].is_cancelled());
        assert!(owner.journal.lock().unwrap().current(&unrelated_attempt));
        drop(owner);
        let mut jobs = TransferJobs::open(directory.path()).unwrap();
        let phases: Vec<_> = jobs.jobs().iter().map(|job| job.phase).collect();
        assert_eq!(
            phases[..3],
            [
                JobPhase::PublicationUncertain,
                JobPhase::Cancelled,
                JobPhase::Completed
            ]
        );
        assert_eq!(jobs.resume(&current[0]), Err(JobError::WrongPhase));
    }

    #[test]
    fn cancel_fences_io_before_waiting_for_a_durable_checkpoint() {
        let (_directory, owner, recipe, _) = fixture();
        let id = owner
            .journal
            .lock()
            .unwrap()
            .admit(vec![recipe])
            .unwrap()
            .remove(0);
        let token = CancelToken::new();
        owner
            .state
            .lock()
            .unwrap()
            .jobs
            .insert(id.clone(), token.clone());
        let held = owner.journal.lock().unwrap();
        let worker = {
            let owner = owner.clone();
            std::thread::spawn(move || owner.cancel(&id))
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !token.is_cancelled() && std::time::Instant::now() < deadline {
            std::thread::yield_now();
        }
        assert!(token.is_cancelled());
        drop(held);
        worker.join().unwrap().unwrap();
    }

    #[test]
    fn unknown_publication_has_no_resume_or_cancel_action() {
        let (_directory, owner, recipe, _) = fixture();
        let mut jobs = owner.journal.lock().unwrap();
        let id = jobs.admit(vec![recipe]).unwrap().remove(0);
        let attempt = jobs.start(&id).unwrap();
        jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
        jobs.update(&attempt, JobUpdate::Streaming).unwrap();
        jobs.update(&attempt, JobUpdate::ArmPublication).unwrap();
        jobs.update(&attempt, JobUpdate::Uncertain).unwrap();
        drop(jobs);
        let row = owner.rows().remove(0);
        assert_eq!(owner.row_actions(row.id), (false, false));
        assert!(owner
            .resume_row(row.id, &eframe::egui::Context::default())
            .is_err());
        owner.clear_finished().unwrap();
        assert_eq!(owner.rows().len(), 1);
    }

    #[test]
    fn resume_cannot_requeue_a_retiring_worker() {
        let (_directory, owner, recipe, _) = fixture();
        let mut jobs = owner.journal.lock().unwrap();
        let id = jobs.admit(vec![recipe]).unwrap().remove(0);
        let attempt = jobs.start(&id).unwrap();
        jobs.update(&attempt, JobUpdate::Pause(PauseReason::SystemStopped))
            .unwrap();
        drop(jobs);
        owner
            .state
            .lock()
            .unwrap()
            .jobs
            .insert(id, CancelToken::new());
        let row = owner.rows().remove(0);
        assert!(owner
            .resume_row(row.id, &eframe::egui::Context::default())
            .is_err());
        assert_eq!(
            owner.journal.lock().unwrap().jobs()[0].phase,
            JobPhase::Paused(PauseReason::SystemStopped)
        );
    }

    #[test]
    fn recovery_labels_and_rows_keep_only_verified_download_progress() {
        use std::os::unix::fs::PermissionsExt;
        let (_directory, owner, upload, _) = fixture();
        let mut download = upload.clone();
        download.direction = TransferDirection::Download;
        download.source = "/download.bin".into();
        download.destination.clear();
        download.final_name = "download.bin".into();
        download.local_source = None;
        let mut jobs = owner.journal.lock().unwrap();
        let ids = jobs.admit(vec![upload, download]).unwrap();
        jobs.pause_queued(&ids[..1], PauseReason::SystemStopped)
            .unwrap();
        let attempt = jobs.start(&ids[1]).unwrap();
        jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
        let name = format!(".festerm-{}.part", ProfileId::generate());
        let path = owner.local_root.join(&name);
        std::fs::write(&path, b"ab").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let stage = LocalStage {
            name,
            identity: super::super::transfer_jobs::LocalIdentity::capture(
                &std::fs::File::open(path).unwrap(),
            )
            .unwrap(),
        };
        jobs.update(&attempt, JobUpdate::LocalStage(stage.clone()))
            .unwrap();
        jobs.update(&attempt, JobUpdate::Streaming).unwrap();
        use sha2::Digest;
        jobs.update(
            &attempt,
            JobUpdate::DownloadPrefix(DownloadCheckpoint {
                stage,
                offset: 2,
                total: 6,
                modified: None,
                prefix_sha256: sha2::Sha256::digest(b"ab").into(),
            }),
        )
        .unwrap();
        jobs.update(&attempt, JobUpdate::Pause(PauseReason::DeviceLocked))
            .unwrap();
        drop(jobs);
        owner
            .progress
            .lock()
            .unwrap()
            .insert(ids[1].clone(), (0, Some(6)));
        let rows = owner.rows();
        assert_eq!(owner.recovery_action_label(rows[0].id), "Restart transfer");
        assert_eq!(owner.recovery_action_label(rows[1].id), "Resume");
        assert_eq!((rows[1].done, rows[1].total), (2, Some(6)));
        assert!(!rows[1].error.as_deref().unwrap_or("").contains("cleanup"));
    }

    #[test]
    fn clearing_finished_jobs_releases_ui_identifiers_and_progress() {
        let (_directory, owner, recipe, _) = fixture();
        for _ in 0..70 {
            let id = owner
                .journal
                .lock()
                .unwrap()
                .admit(vec![recipe.clone()])
                .unwrap()
                .remove(0);
            owner
                .progress
                .lock()
                .unwrap()
                .insert(id.clone(), (6, Some(6)));
            assert_eq!(owner.rows().len(), 1);
            owner.cancel(&id).unwrap();
            owner.clear_finished().unwrap();
            assert!(owner.state.lock().unwrap().ids.is_empty());
            assert!(owner.progress.lock().unwrap().is_empty());
            assert!(owner.journal.lock().unwrap().jobs().is_empty());
        }
    }

    #[test]
    fn cancelled_upload_explains_retained_cleanup_and_clear_refusal() {
        let (_directory, owner, recipe, _) = fixture();
        let mut jobs = owner.journal.lock().unwrap();
        let id = jobs.admit(vec![recipe]).unwrap().remove(0);
        let attempt = jobs.start(&id).unwrap();
        jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
        jobs.update(&attempt, JobUpdate::Streaming).unwrap();
        jobs.cancel(&id).unwrap();
        drop(jobs);
        let row = owner.rows().remove(0);
        assert_eq!(row.state, RowState::Cancelled);
        assert!(row
            .error
            .as_deref()
            .unwrap()
            .contains("cleanup on the server"));
        assert!(owner.clear_finished().is_err());
        assert_eq!(owner.rows().len(), 1);
    }

    #[test]
    fn recreated_ui_reuses_live_jobs_and_rebinds_only_the_repaint_target() {
        let (directory, original, recipe, engine) = fixture();
        let root = directory.path().join("native-profile");
        std::fs::create_dir(&root).unwrap();
        let time = original.time.clone();
        let documents = original.local_root.clone();
        let mut slot = ProcessSlot::default();
        let (first, created) = slot
            .attach(
                &root,
                time.clone(),
                engine.clone(),
                documents.clone(),
                &eframe::egui::Context::default(),
            )
            .unwrap();
        assert!(created);
        let id = first
            .journal
            .lock()
            .unwrap()
            .admit(vec![recipe])
            .unwrap()
            .remove(0);
        let attempt = first.journal.lock().unwrap().start(&id).unwrap();
        let new_context = eframe::egui::Context::default();
        new_context.data_mut(|data| data.insert_temp(eframe::egui::Id::new("generation"), 2_u32));
        let (second, created) = slot
            .attach(&root, time, engine, documents, &new_context)
            .unwrap();
        assert!(!created);
        assert!(Arc::ptr_eq(&first, &second));
        assert!(second.journal.lock().unwrap().current(&attempt));
        assert_eq!(
            second
                .wake
                .lock()
                .unwrap()
                .data(|data| data.get_temp::<u32>(eframe::egui::Id::new("generation"))),
            Some(2)
        );
    }

    #[test]
    fn recreated_ui_refuses_a_substituted_profile_root_without_adopting_it() {
        let (directory, original, _, engine) = fixture();
        let root = directory.path().join("native-profile");
        std::fs::create_dir(&root).unwrap();
        let mut slot = ProcessSlot::default();
        let (first, _) = slot
            .attach(
                &root,
                original.time.clone(),
                engine.clone(),
                original.local_root.clone(),
                &eframe::egui::Context::default(),
            )
            .unwrap();
        std::fs::rename(&root, directory.path().join("original-profile")).unwrap();
        std::fs::create_dir(&root).unwrap();
        assert!(slot
            .attach(
                &root,
                original.time.clone(),
                engine,
                original.local_root.clone(),
                &eframe::egui::Context::default()
            )
            .is_err());
        assert!(Arc::ptr_eq(&slot.retained.as_ref().unwrap().2, &first));
        assert!(!root.join("background-transfers-v1").exists());
    }
}

// A batch can know its file count before remote Stat has supplied byte totals.
// File-weighted units keep native progress determinate without inventing bytes.
const FILE_PROGRESS_UNITS: u64 = 1_000_000;
fn native_progress(
    done: u64,
    current_total: Option<u64>,
    file_index: u64,
    file_count: u64,
) -> (u64, Option<u64>) {
    let total = file_count.max(1).saturating_mul(FILE_PROGRESS_UNITS);
    let fraction = current_total.filter(|size| *size > 0).map_or(0, |size| {
        ((u128::from(done.min(size)) * u128::from(FILE_PROGRESS_UNITS)) / u128::from(size)) as u64
    });
    (
        file_index
            .saturating_mul(FILE_PROGRESS_UNITS)
            .saturating_add(fraction)
            .min(total),
        Some(total),
    )
}

/// Implementations connect afresh to the captured target. They must verify
/// account, host, root, source and destination before each side effect. Success
/// means their publication checkpoint durably recorded the observed result.
pub(super) trait JobEngine: Send + Sync + 'static {
    fn run(&self, recipe: &TransferRecipe, attempt: &AttemptContext) -> Result<(), AttemptFailure>;
}

#[derive(Clone)]
pub(super) struct AttemptContext {
    pub attempt: TransferAttempt,
    pub cancel: CancelToken,
    pub batch_cancel: CancelToken,
    journal: Arc<Mutex<TransferJobs>>,
    time: Arc<TimeLease>,
    local_root: PathBuf,
    wake: WakeRelay,
    progress: ProgressMap,
    progress_index: u64,
    progress_count: u64,
}

impl AttemptContext {
    pub fn repaint(&self) {
        repaint(&self.wake);
    }
    pub fn phase(&self) -> Option<JobPhase> {
        let jobs = self.journal.lock().ok()?;
        if !jobs.current(&self.attempt) {
            return None;
        }
        jobs.jobs()
            .iter()
            .find(|job| job.id == self.attempt.id)
            .map(|job| job.phase)
    }
    pub fn cleanup_local_stages(&self, recipe: &TransferRecipe) -> Result<(), AttemptFailure> {
        let retained = self.download_resume().map(|checkpoint| checkpoint.stage);
        let stages = self
            .local_stages()
            .into_iter()
            .filter(|stage| retained.as_ref() != Some(stage))
            .collect::<Vec<_>>();
        if stages.is_empty() {
            return Ok(());
        }
        #[cfg(any(target_os = "ios", target_os = "android"))]
        let _permit = {
            let wake = self.wake.clone();
            festerm_ios_window::try_local_file_mutation(Arc::new(move || repaint(&wake)))
                .map_err(|_| AttemptFailure::Review)?
        };
        for stage in stages {
            self.check(recipe)?;
            super::transfer_local::remove_stage(&self.local_root, recipe, &stage)
                .map_err(|_| AttemptFailure::Review)?;
            self.checkpoint(JobUpdate::LocalStageRemoved(stage))
                .map_err(|_| AttemptFailure::Authority)?;
        }
        Ok(())
    }

    pub fn download_resume(&self) -> Option<DownloadCheckpoint> {
        let jobs = self.journal.lock().ok()?;
        jobs.jobs()
            .iter()
            .find(|job| job.id == self.attempt.id && jobs.current(&self.attempt))?
            .download_resume
            .clone()
    }

    /// The engine calls this only after reopening and verifying both prefixes.
    pub fn adopt_download_stage(
        &self,
        checkpoint: &DownloadCheckpoint,
    ) -> Result<(), AttemptFailure> {
        self.download_checkpoint_update(JobUpdate::DownloadAdopted(checkpoint.clone()))?;
        self.progress(checkpoint.offset, Some(checkpoint.total));
        Ok(())
    }

    /// Bytes and their containing private stage must be synced before this call.
    pub fn record_download_prefix(
        &self,
        checkpoint: DownloadCheckpoint,
    ) -> Result<(), AttemptFailure> {
        self.download_checkpoint_update(JobUpdate::DownloadPrefix(checkpoint))
    }

    fn download_checkpoint_update(&self, update: JobUpdate) -> Result<(), AttemptFailure> {
        let mut jobs = self.journal.lock().map_err(|_| AttemptFailure::Review)?;
        self.time.check().map_err(AttemptFailure::Stopped)?;
        if self.cancel.is_cancelled() || self.batch_cancel.is_cancelled() {
            return Err(AttemptFailure::Authority);
        }
        let result = jobs.update(&self.attempt, update);
        drop(jobs);
        if result.is_err() {
            self.cancel.cancel();
        }
        self.repaint();
        result.map_err(|_| AttemptFailure::Review)
    }

    /// Retention does no I/O and grants no current access. Lock/OS interruption
    /// may leave the already-durable checkpoint for a fresh authorized attempt.
    pub fn retain_download_partial(&self, stage: &LocalStage) -> bool {
        self.journal.lock().is_ok_and(|jobs| {
            jobs.jobs().iter().any(|job| {
                job.belongs_to_attempt(&self.attempt)
                    && !matches!(
                        job.phase,
                        JobPhase::Cancelled
                            | JobPhase::Completed
                            | JobPhase::PublicationArmed
                            | JobPhase::PublicationUncertain
                    )
                    && job
                        .download_resume
                        .as_ref()
                        .is_some_and(|checkpoint| checkpoint.stage == *stage)
            })
        })
    }
    pub fn local_stages(&self) -> Vec<super::transfer_jobs::LocalStage> {
        self.journal
            .lock()
            .ok()
            .and_then(|jobs| {
                jobs.jobs()
                    .iter()
                    .find(|job| job.id == self.attempt.id)
                    .map(|job| {
                        job.local_stages
                            .iter()
                            .map(|owned| owned.stage.clone())
                            .collect()
                    })
            })
            .unwrap_or_default()
    }
    pub fn check(&self, recipe: &TransferRecipe) -> Result<(), AttemptFailure> {
        if let Some(reason) = self.time.stop_reason() {
            return Err(AttemptFailure::Stopped(reason));
        }
        if self.cancel.is_cancelled() || self.batch_cancel.is_cancelled() {
            return Err(AttemptFailure::Authority);
        }
        self.time.check().map_err(|_| AttemptFailure::Locked)?;
        super::transfer_local::check(&self.local_root, recipe)
            .map_err(|_| AttemptFailure::Review)?;
        let jobs = self.journal.lock().map_err(|_| AttemptFailure::Authority)?;
        if !jobs.current(&self.attempt) {
            return Err(AttemptFailure::Authority);
        }
        Ok(())
    }

    pub fn checkpoint(&self, update: JobUpdate) -> Result<(), JobError> {
        let result = self
            .journal
            .lock()
            .map_err(|_| JobError::Storage)?
            .update(&self.attempt, update);
        if result.is_err() {
            self.cancel.cancel();
        }
        self.repaint();
        result
    }

    pub fn progress(&self, mut done: u64, total: Option<u64>) {
        let Ok(jobs) = self.journal.lock() else {
            return;
        };
        if !jobs.current(&self.attempt) || self.time.check().is_err() {
            return;
        }
        let mut total = total;
        if let Some(saved) = jobs.jobs().iter().find_map(|job| {
            (job.id == self.attempt.id
                && matches!(job.phase, JobPhase::Running | JobPhase::StagePending))
            .then_some(job.download_resume.as_ref())
            .flatten()
        }) {
            // Revalidation does not discard already-synced bytes. The engine
            // must adopt their proof before writing a suffix or publishing.
            done = saved.offset;
            total = Some(saved.total);
        }
        if let Ok(mut progress) = self.progress.lock() {
            total = total.or_else(|| progress.get(&self.attempt.id).and_then(|(_, total)| *total));
            progress.insert(self.attempt.id.clone(), (done, total));
        }
        let (completed, total) =
            native_progress(done, total, self.progress_index, self.progress_count);
        self.time.progress(completed, total);
        self.repaint();
    }
}

struct State {
    cleanup: cleanup::CleanupState,
    jobs: HashMap<ProfileId, CancelToken>,
    batches: usize,
    ids: HashMap<ProfileId, u64>,
    next: u64,
}

fn run_batch_worker(
    ids: &[ProfileId],
    journal: &Mutex<TransferJobs>,
    state: &Mutex<State>,
    wake: &WakeRelay,
    work: impl FnOnce(&mut Option<Arc<TimeLease>>),
) {
    let mut active_time = None;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&mut active_time)));
    if result.is_err() {
        // Keep these reservations while fencing I/O and settling the journal.
        // An explicit Resume cannot adopt the same ID before this finishes.
        {
            let state = state.lock().unwrap_or_else(|error| error.into_inner());
            for cancel in ids.iter().filter_map(|id| state.jobs.get(id)) {
                cancel.cancel();
            }
        }
        if let Some(time) = active_time.take() {
            // Engine callbacks may retain clones of the lease after unwinding.
            time.finish(false);
        }
        let settled = journal
            .lock()
            .is_ok_and(|mut jobs| jobs.interrupt_worker(ids).is_ok());
        if !settled {
            log::warn!("Could not settle a stopped background transfer worker");
        }
    }
    {
        let mut state = state.lock().unwrap_or_else(|error| error.into_inner());
        state.batches = state.batches.saturating_sub(1);
        for id in ids {
            state.jobs.remove(id);
        }
    }
    repaint(wake);
}

pub(super) struct TransferOwner {
    journal: Arc<Mutex<TransferJobs>>,
    time: Arc<TransferTime>,
    engine: Mutex<Arc<dyn JobEngine>>,
    state: Arc<Mutex<State>>,
    local_root: PathBuf,
    progress: ProgressMap,
    wake: WakeRelay,
}

#[cfg(any(target_os = "ios", target_os = "android", test))]
#[derive(Default)]
struct ProcessSlot {
    retained: Option<(
        PathBuf,
        super::transfer_jobs::LocalIdentity,
        Arc<TransferOwner>,
    )>,
}

#[cfg(any(target_os = "ios", target_os = "android", test))]
impl ProcessSlot {
    fn attach(
        &mut self,
        profile_root: &std::path::Path,
        time: Arc<TransferTime>,
        engine: Arc<dyn JobEngine>,
        documents: PathBuf,
        wake: &eframe::egui::Context,
    ) -> Result<(Arc<TransferOwner>, bool), String> {
        let current = super::transfer_local::open_root(profile_root)
            .map_err(|_| "Transfer storage is unavailable")?;
        let identity = super::transfer_jobs::LocalIdentity::capture(&current)
            .map_err(|_| "Transfer storage is unavailable")?;
        if let Some((path, original, owner)) = self.retained.as_ref() {
            if path != profile_root || *original != identity || !Arc::ptr_eq(&owner.time, &time) {
                return Err("The original transfer storage or privacy owner changed".into());
            }
            *owner
                .engine
                .lock()
                .map_err(|_| "Transfers are unavailable")? = engine;
            *owner
                .wake
                .lock()
                .map_err(|_| "Transfer display is unavailable")? = wake.clone();
            return Ok((owner.clone(), false));
        }
        let jobs = TransferJobs::open(profile_root).map_err(|error| error.to_string())?;
        let owner = Arc::new(TransferOwner::new(jobs, time, engine, documents));
        *owner
            .wake
            .lock()
            .map_err(|_| "Transfer display is unavailable")? = wake.clone();
        self.retained = Some((profile_root.to_owned(), identity, owner.clone()));
        Ok((owner, true))
    }
}

impl TransferOwner {
    pub fn new(
        journal: TransferJobs,
        time: Arc<TransferTime>,
        engine: Arc<dyn JobEngine>,
        local_root: PathBuf,
    ) -> Self {
        Self {
            journal: Arc::new(Mutex::new(journal)),
            time,
            engine: Mutex::new(engine),
            state: Arc::new(Mutex::new(State {
                cleanup: cleanup::CleanupState::default(),
                jobs: HashMap::new(),
                batches: 0,
                ids: HashMap::new(),
                next: 1 << 63,
            })),
            local_root,
            progress: Arc::new(Mutex::new(HashMap::new())),
            wake: Arc::new(Mutex::new(eframe::egui::Context::default())),
        }
    }

    pub fn open_process(
        profile_root: &std::path::Path,
        time: Arc<TransferTime>,
        engine: Arc<dyn JobEngine>,
        documents: PathBuf,
        wake: &eframe::egui::Context,
    ) -> Result<(Arc<Self>, bool), String> {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        {
            static OWNER: std::sync::OnceLock<Mutex<ProcessSlot>> = std::sync::OnceLock::new();
            OWNER
                .get_or_init(|| Mutex::new(ProcessSlot::default()))
                .lock()
                .map_err(|_| "Transfer storage is unavailable")?
                .attach(profile_root, time, engine, documents, wake)
        }
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            let jobs = TransferJobs::open(profile_root).map_err(|error| error.to_string())?;
            let owner = Arc::new(Self::new(jobs, time, engine, documents));
            *owner
                .wake
                .lock()
                .map_err(|_| "Transfer display is unavailable")? = wake.clone();
            Ok((owner, true))
        }
    }

    /// Journaling happens before worker admission and before any transfer I/O.
    pub fn enqueue(
        &self,
        recipes: Vec<TransferRecipe>,
        wake: &eframe::egui::Context,
    ) -> Result<Vec<ProfileId>, String> {
        if recipes.is_empty() || recipes.len() > MAX_BATCH {
            return Err("Select at most 32 files at a time".into());
        }
        for recipe in &recipes {
            super::transfer_local::check(&self.local_root, recipe)
                .map_err(|_| "The selected local file or folder changed")?;
        }
        let state = self.state.lock().map_err(|_| "Transfers are unavailable")?;
        if state.batches >= MAX_BATCHES {
            return Err("The background transfer queue is full".into());
        }
        let ids = self
            .journal
            .lock()
            .map_err(|_| "Transfer storage is unavailable")?
            .admit(recipes.clone())
            .map_err(|e| e.to_string())?;
        drop(state);
        if let Err(error) = self.launch(ids.clone(), recipes, wake, false) {
            let _ = self
                .journal
                .lock()
                .map(|mut jobs| jobs.pause_queued(&ids, PauseReason::RuntimeUnavailable));
            return Err(error);
        }
        Ok(ids)
    }

    fn launch(
        &self,
        ids: Vec<ProfileId>,
        recipes: Vec<TransferRecipe>,
        wake: &eframe::egui::Context,
        recovery: bool,
    ) -> Result<(), String> {
        let engine = self
            .engine
            .lock()
            .map_err(|_| "Transfers are unavailable")?
            .clone();
        *self
            .wake
            .lock()
            .map_err(|_| "Transfer display is unavailable")? = wake.clone();
        let mut state = self.state.lock().map_err(|_| "Transfers are unavailable")?;
        if state.batches >= MAX_BATCHES {
            return Err("The background transfer queue is full".into());
        }
        if ids.iter().any(|id| state.jobs.contains_key(id)) {
            return Err("This transfer is already running".into());
        }
        let batch = ids
            .iter()
            .zip(recipes)
            .map(|(id, recipe)| {
                let cancel = CancelToken::new();
                state.jobs.insert(id.clone(), cancel.clone());
                (id.clone(), recipe, cancel)
            })
            .collect::<Vec<_>>();
        state.batches += 1;
        drop(state);
        let journal = self.journal.clone();
        let state = self.state.clone();
        let time = self.time.clone();
        let local_root = self.local_root.clone();
        let progress = self.progress.clone();
        let wake = self.wake.clone();
        let failed_ids = ids.clone();
        let batch_cancel = CancelToken::new();
        let native_cancel = batch_cancel.clone();
        let cancellation: Arc<dyn Fn() + Send + Sync> = Arc::new(move || native_cancel.cancel());
        // The click must issue the native request before another app can
        // take foreground. The worker still waits for OS acknowledgement.
        let requested = (!recovery).then(|| time.request(cancellation.clone()));
        let spawn = std::thread::Builder::new()
            .name("festerm-transfer-jobs".into())
            .spawn(move || {
                run_batch_worker(&ids, &journal, &state, &wake, |active_time| {
                    let native = match requested {
                        Some(requested) => requested.and_then(|pending| pending.wait()),
                        None => time.start_recovery(cancellation),
                    };
                    let mut successful = true;
                    let mut completed_files = 0_u64;
                    match native {
                        Ok(native) => {
                            let native = Arc::new(native);
                            *active_time = Some(native.clone());
                            native.progress(0, Some(batch.len() as u64 * FILE_PROGRESS_UNITS));
                            for (id, recipe, cancel) in &batch {
                                loop {
                                    if cancel.is_cancelled()
                                        || batch_cancel.is_cancelled()
                                        || native.check().is_err()
                                    {
                                        if let Ok(mut jobs) = journal.lock() {
                                            if native.stop_reason()
                                                == Some(super::transfer_time::Stop::UserCancelled)
                                            {
                                                let ids = batch
                                                    .iter()
                                                    .map(|(id, _, _)| id.clone())
                                                    .collect::<Vec<_>>();
                                                let _ = jobs.cancel_many(&ids);
                                            } else if cancel.is_cancelled() {
                                                let _ = jobs.cancel(id);
                                            } else {
                                                let reason = match native.stop_reason() {
                                                Some(
                                                    super::transfer_time::Stop::DeviceLocked
                                                    | super::transfer_time::Stop::PrivacyExpired,
                                                ) => PauseReason::DeviceLocked,
                                                Some(
                                                    super::transfer_time::Stop::AuthorityChanged,
                                                ) => PauseReason::AuthorityChanged,
                                                Some(Stop::FiniteTimeExpired) => PauseReason::FiniteTimeExpired,
                                                Some(Stop::ContinuedProcessingExpired) => PauseReason::ContinuedProcessingExpired,
                                                _ => PauseReason::SystemStopped,
                                            };
                                                let ids = batch
                                                    .iter()
                                                    .map(|(id, _, _)| id.clone())
                                                    .collect::<Vec<_>>();
                                                let _ = jobs.pause_queued(&ids, reason);
                                            }
                                        }
                                        successful = false;
                                        break;
                                    }
                                    let attempt = match journal
                                        .lock()
                                        .ok()
                                        .and_then(|mut jobs| jobs.start(id).ok())
                                    {
                                        Some(attempt) => attempt,
                                        None => {
                                            successful = false;
                                            break;
                                        }
                                    };
                                    let context = AttemptContext {
                                        attempt,
                                        cancel: cancel.clone(),
                                        batch_cancel: batch_cancel.clone(),
                                        journal: journal.clone(),
                                        time: native.clone(),
                                        local_root: local_root.clone(),
                                        wake: wake.clone(),
                                        progress: progress.clone(),
                                        progress_index: completed_files,
                                        progress_count: batch.len() as u64,
                                    };
                                    let result = if context.attempt.retry_delay.is_zero() {
                                        context
                                            .cleanup_local_stages(recipe)
                                            .and_then(|()| engine.run(recipe, &context))
                                    } else {
                                        // Waiting is cancellable and bounded by the durable retry budget.
                                        let until =
                                            std::time::Instant::now() + context.attempt.retry_delay;
                                        while std::time::Instant::now() < until
                                            && context.check(recipe).is_ok()
                                        {
                                            std::thread::park_timeout(
                                                std::time::Duration::from_millis(50),
                                            );
                                        }
                                        context
                                            .cleanup_local_stages(recipe)
                                            .and_then(|()| engine.run(recipe, &context))
                                    };
                                    let update = match result {
                                        Ok(()) => None,
                                        Err(AttemptFailure::Transport) => Some(JobUpdate::Retry),
                                        Err(AttemptFailure::Review) => {
                                            Some(JobUpdate::Pause(PauseReason::ReviewNeeded))
                                        }
                                        Err(AttemptFailure::Authority) => {
                                            Some(JobUpdate::Pause(PauseReason::AuthorityChanged))
                                        }
                                        Err(AttemptFailure::Locked) => {
                                            Some(JobUpdate::Pause(PauseReason::DeviceLocked))
                                        }
                                        Err(AttemptFailure::Uncertain) => {
                                            Some(JobUpdate::Uncertain)
                                        }
                                        Err(AttemptFailure::Stopped(reason)) => {
                                            if reason == super::transfer_time::Stop::UserCancelled {
                                                let ids = batch
                                                    .iter()
                                                    .map(|(id, _, _)| id.clone())
                                                    .collect::<Vec<_>>();
                                                let _ = journal
                                                    .lock()
                                                    .map(|mut jobs| jobs.cancel_many(&ids));
                                                None
                                            } else {
                                                Some(JobUpdate::Pause(match reason {
                                                super::transfer_time::Stop::DeviceLocked
                                                | super::transfer_time::Stop::PrivacyExpired => {
                                                    PauseReason::DeviceLocked
                                                }
                                                super::transfer_time::Stop::AuthorityChanged => {
                                                    PauseReason::AuthorityChanged
                                                }
                                                Stop::FiniteTimeExpired => PauseReason::FiniteTimeExpired,
                                                Stop::ContinuedProcessingExpired => PauseReason::ContinuedProcessingExpired,
                                                _ => PauseReason::SystemStopped,
                                            }))
                                            }
                                        }
                                    };
                                    if let Some(update) = update {
                                        let current = journal
                                            .lock()
                                            .is_ok_and(|jobs| jobs.current(&context.attempt));
                                        if current {
                                            let _ = context.checkpoint(update);
                                        }
                                    }
                                    let phase = journal.lock().ok().and_then(|jobs| {
                                        jobs.jobs()
                                            .iter()
                                            .find(|job| job.id == *id)
                                            .map(|job| job.phase)
                                    });
                                    match phase {
                                        Some(JobPhase::Queued) => continue,
                                        Some(JobPhase::Completed) => {
                                            completed_files += 1;
                                            native.progress(completed_files * FILE_PROGRESS_UNITS, Some(batch.len() as u64 * FILE_PROGRESS_UNITS));
                                        }
                                        Some(
                                            JobPhase::Running
                                            | JobPhase::StagePending
                                            | JobPhase::Streaming,
                                        ) => {
                                            let _ = context.checkpoint(JobUpdate::Pause(
                                                PauseReason::WorkerInterrupted,
                                            ));
                                            successful = false;
                                        }
                                        Some(JobPhase::PublicationArmed) => {
                                            let _ = context.checkpoint(JobUpdate::Uncertain);
                                            successful = false;
                                        }
                                        _ => successful = false,
                                    }
                                    break;
                                }
                            }
                            native.finish(successful);
                        }
                        Err(failure) => {
                            successful = false;
                            if let Ok(mut jobs) = journal.lock() {
                                let reason = match failure {
                                    StartFailure::Unavailable => PauseReason::RuntimeUnavailable,
                                    StartFailure::Stopped(
                                        Stop::DeviceLocked | Stop::PrivacyExpired,
                                    ) => PauseReason::DeviceLocked,
                                    StartFailure::Stopped(Stop::AuthorityChanged) => {
                                        PauseReason::AuthorityChanged
                                    }
                                    StartFailure::Stopped(Stop::UserCancelled) => {
                                        let _ = jobs.cancel_many(&ids);
                                        return;
                                    }
                                    StartFailure::Stopped(Stop::FiniteTimeExpired) => PauseReason::FiniteTimeExpired,
                                    StartFailure::Stopped(Stop::ContinuedProcessingExpired) => PauseReason::ContinuedProcessingExpired,
                                    StartFailure::Stopped(_) => PauseReason::SystemStopped,
                                };
                                let _ = jobs.pause_queued(&ids, reason);
                            }
                        }
                    }
                    let _ = successful;
                });
            });
        if spawn.is_err() {
            let mut state = self.state.lock().map_err(|_| "Transfers are unavailable")?;
            state.batches = state.batches.saturating_sub(1);
            for id in failed_ids {
                state.jobs.remove(&id);
                let _ = self
                    .journal
                    .lock()
                    .map(|mut jobs| jobs.pause_queued(&[id], PauseReason::RuntimeUnavailable));
            }
            return Err("The background transfer worker could not start".into());
        }
        Ok(())
    }

    pub fn cancel(&self, id: &ProfileId) -> Result<(), JobError> {
        // Cancellation may race publication: journal preserves uncertainty.
        let cancel = self
            .state
            .lock()
            .ok()
            .and_then(|state| state.jobs.get(id).cloned());
        if let Some(cancel) = cancel {
            cancel.cancel();
        }
        self.journal
            .lock()
            .map_err(|_| JobError::Storage)?
            .cancel(id)
    }

    pub fn rows(&self) -> Vec<TransferRow> {
        // Snapshot the journal with the row-ID map held. An asynchronous
        // Clear must not forget a row and then have a stale draw recreate it.
        let mut state = match self.state.lock() {
            Ok(state) => state,
            Err(_) => return Vec::new(),
        };
        let jobs = match self.journal.lock() {
            Ok(jobs) => jobs.jobs().to_vec(),
            Err(_) => return Vec::new(),
        };
        let progress = self.progress.lock().ok();
        jobs.into_iter().map(|job| {
            let id = match state.ids.get(&job.id) { Some(id) => *id, None => {
                let id = state.next;
                state.next = state.next.saturating_add(1);
                state.ids.insert(job.id.clone(), id);
                id
            }};
            let retained = job.download_resume.as_ref().map(|checkpoint| {
                (checkpoint.offset, Some(checkpoint.total))
            });
            let observed = progress.as_ref().and_then(|p| p.get(&job.id)).copied();
            let (done, total) = if matches!(job.phase,
                JobPhase::Queued | JobPhase::Running | JobPhase::StagePending | JobPhase::Paused(_)) {
                retained.or(observed)
            } else { observed.or(retained) }.unwrap_or((0, job.recipe.source_size));
            let (row_state, mut error) = match job.phase {
                JobPhase::Queued => (RowState::Queued, None),
                JobPhase::Running | JobPhase::StagePending | JobPhase::Streaming | JobPhase::PublicationArmed => (RowState::Active, None),
                JobPhase::Completed => (RowState::Done, None),
                JobPhase::Cancelled => (RowState::Cancelled, None),
                JobPhase::PublicationUncertain => (RowState::Failed, Some("The destination may already contain this file. Review it before starting another transfer.".into())),
                JobPhase::Paused(reason) => (RowState::Failed, Some(match reason {
                    PauseReason::Interrupted => "Transfer interrupted",
                    PauseReason::WorkerInterrupted => "Transfer interrupted",
                    PauseReason::SystemStopped => "Background time ended",
                    PauseReason::FiniteTimeExpired => "Limited background time ended",
                    PauseReason::ContinuedProcessingExpired => "Background processing ended",
                    PauseReason::DeviceLocked => "Transfer paused while the device was locked",
                    PauseReason::AuthorityChanged => "Review the original account and destination",
                    PauseReason::ReviewNeeded => "Review the source and destination",
                    PauseReason::RetryLimit => "Could not reconnect after several attempts",
                    PauseReason::RuntimeUnavailable => "Background transfer time is unavailable",
                }.into())),
            };
            let cleanup = if job.cleanup_uncertain {
                Some(if job.recipe.direction == super::transfer_jobs::TransferDirection::Download {
                    cleanup::message(&state, &job.id)
                } else { "Couldn't confirm cleanup on the server." })
            } else if !job.local_stages.is_empty()
                && job.download_resume.is_none()
                && !matches!(job.phase, JobPhase::Running | JobPhase::StagePending | JobPhase::Streaming | JobPhase::PublicationArmed)
            {
                Some(cleanup::message(&state, &job.id))
            } else {
                None
            };
            if let Some(cleanup) = cleanup {
                error = Some(match error {
                    Some(message) => format!("{message} {cleanup}"),
                    None => cleanup.into(),
                });
            }
            TransferRow { id, name: festerm_sftp::path::display_name(&job.recipe.final_name), direction: match job.recipe.direction {
                super::transfer_jobs::TransferDirection::Download => festerm_sftp::Direction::Download,
                super::transfer_jobs::TransferDirection::Upload => festerm_sftp::Direction::Upload,
            }, target: format!("{} · {} → {}", job.recipe.connection_label, job.recipe.source_label, job.recipe.destination_label), state: row_state, done, total, rate: 0.0, conflict: None, error }
        }).collect()
    }

    pub fn cancel_row(&self, row: u64) {
        let id = self.state.lock().ok().and_then(|state| {
            state
                .ids
                .iter()
                .find_map(|(id, value)| (*value == row).then(|| id.clone()))
        });
        if let Some(id) = id {
            let _ = self.cancel(&id);
        }
    }

    pub fn row_actions(&self, row: u64) -> (bool, bool) {
        let id = self.state.lock().ok().and_then(|state| {
            state
                .ids
                .iter()
                .find_map(|(id, value)| (*value == row).then(|| id.clone()))
        });
        let Some(id) = id else {
            return (false, false);
        };
        let jobs = match self.journal.lock() {
            Ok(jobs) => jobs,
            Err(_) => return (false, false),
        };
        match jobs
            .jobs()
            .iter()
            .find(|job| job.id == id)
            .map(|job| job.phase)
        {
            Some(JobPhase::Paused(_)) => (true, true),
            Some(
                JobPhase::Queued | JobPhase::Running | JobPhase::StagePending | JobPhase::Streaming,
            ) => (false, true),
            _ => (false, false),
        }
    }

    pub fn recovery_action_label(&self, row: u64) -> &'static str {
        let Some(id) = self.state.lock().ok().and_then(|state| {
            state
                .ids
                .iter()
                .find_map(|(id, value)| (*value == row).then(|| id.clone()))
        }) else {
            return "Restart transfer";
        };
        if self.journal.lock().is_ok_and(|jobs| {
            jobs.jobs()
                .iter()
                .any(|job| job.id == id && job.download_resume.is_some())
        }) {
            "Resume"
        } else {
            "Restart transfer"
        }
    }

    pub fn resume_row(&self, row: u64, wake: &eframe::egui::Context) -> Result<(), String> {
        let state = self.state.lock().map_err(|_| "Transfers are unavailable")?;
        let id = state
            .ids
            .iter()
            .find_map(|(id, value)| (*value == row).then(|| id.clone()))
            .ok_or("This transfer is unavailable")?;
        if state.jobs.contains_key(&id) || state.batches >= MAX_BATCHES {
            return Err("Wait for the current transfer to pause, then try again".into());
        }
        let recipe = {
            let mut jobs = self
                .journal
                .lock()
                .map_err(|_| "Transfer storage is unavailable")?;
            let recipe = jobs
                .jobs()
                .iter()
                .find(|job| job.id == id)
                .map(|job| job.recipe.clone())
                .ok_or("This transfer is unavailable")?;
            super::transfer_local::check(&self.local_root, &recipe).map_err(|_| {
                "The source or folder changed. Start a new transfer after reviewing it."
            })?;
            jobs.resume(&id).map_err(|e| e.to_string())?;
            recipe
        };
        drop(state);
        if let Err(error) = self.launch(vec![id.clone()], vec![recipe], wake, false) {
            let _ = self
                .journal
                .lock()
                .map(|mut jobs| jobs.pause_queued(&[id], PauseReason::RuntimeUnavailable));
            return Err(error);
        }
        Ok(())
    }

    pub fn recover(&self, wake: &eframe::egui::Context) -> Result<(), String> {
        let jobs = {
            let mut journal = self
                .journal
                .lock()
                .map_err(|_| "Transfer storage is unavailable")?;
            let ids = journal.recover_interrupted().map_err(|e| e.to_string())?;
            ids.into_iter()
                .filter_map(|id| {
                    journal
                        .jobs()
                        .iter()
                        .find(|job| job.id == id)
                        .map(|job| (id, job.recipe.clone()))
                })
                .collect::<Vec<_>>()
        };
        for batch in jobs.chunks(MAX_BATCH) {
            if let Err(error) = self.launch(
                batch.iter().map(|(id, _)| id.clone()).collect(),
                batch.iter().map(|(_, recipe)| recipe.clone()).collect(),
                wake,
                true,
            ) {
                let ids = jobs.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
                let _ = self
                    .journal
                    .lock()
                    .map(|mut jobs| jobs.pause_queued(&ids, PauseReason::RuntimeUnavailable));
                return Err(error);
            }
        }
        Ok(())
    }

    pub(super) fn clear_status(&self) -> ClearStatus {
        self.state
            .lock()
            .map(|state| state.cleanup.clear_status())
            .unwrap_or(ClearStatus::StorageFailed)
    }

    pub fn clear_finished(&self) -> Result<(), String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Transfer storage is unavailable")?;
        let cleanup = &mut state.cleanup;
        cleanup.clear_ids.clear();
        cleanup.clear_blocked = false;
        cleanup.clear_storage_failed = false;
        let mut forgotten = Vec::new();
        {
            let mut jobs = self.journal.lock().map_err(|_| {
                cleanup.clear_storage_failed = true;
                "Transfer storage is unavailable"
            })?;
            let finished = jobs
                .jobs()
                .iter()
                .filter(|job| matches!(job.phase, JobPhase::Completed | JobPhase::Cancelled))
                .map(|job| (job.id.clone(), cleanup::needs_cleanup(job)))
                .collect::<Vec<_>>();
            for (id, can_defer_locally) in finished {
                match jobs.forget(&id) {
                    Ok(()) => forgotten.push(id),
                    Err(JobError::WrongPhase) if can_defer_locally => cleanup.clear_ids.push(id),
                    Err(JobError::Storage) => {
                        cleanup.clear_storage_failed = true;
                        cleanup.clear_ids.clear();
                        break;
                    }
                    Err(_) => cleanup.clear_blocked = true,
                }
            }
        }
        let status = if cleanup.clear_storage_failed {
            ClearStatus::StorageFailed
        } else if cleanup.clear_blocked {
            ClearStatus::Blocked
        } else {
            ClearStatus::Idle
        };
        let deferred = !cleanup.clear_ids.is_empty();
        for id in &cleanup.clear_ids {
            cleanup.checked.remove(id);
        }
        for id in &forgotten {
            state.ids.remove(id);
        }
        if let Ok(mut progress) = self.progress.lock() {
            for id in forgotten {
                progress.remove(&id);
            }
        }
        drop(state);
        if deferred {
            self.cleanup_finished();
        }
        status
            .message()
            .map_or(Ok(()), |message| Err(message.into()))
    }
}
