//! Automatic retirement of local download partials; never contacts a host.
use super::*;
use crate::transfer_jobs::{TransferDirection, TransferJob};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct CleanupState {
    pub(super) running: bool,
    checking: Vec<ProfileId>,
    pub(super) checked: HashMap<ProfileId, (u64, u64, bool, TransferJob)>,
    pub(super) clear_ids: Vec<ProfileId>,
}

fn needs_cleanup(job: &TransferJob) -> bool {
    job.recipe.direction == TransferDirection::Download
        && matches!(job.phase, JobPhase::Completed | JobPhase::Cancelled)
        && (job.cleanup_uncertain || !job.local_stages.is_empty())
}

fn clear_requested(
    state: &mut State,
    journal: &mut TransferJobs,
    progress: &ProgressMap,
    current: impl Fn() -> bool,
) {
    for id in std::mem::take(&mut state.cleanup.clear_ids) {
        if !current() {
            state.cleanup.clear_ids.push(id);
            continue;
        }
        if journal.forget(&id).is_ok() {
            state.ids.remove(&id);
            if let Ok(mut progress) = progress.lock() {
                progress.remove(&id);
            }
        } else if journal
            .jobs()
            .iter()
            .any(|job| job.id == id && needs_cleanup(job))
        {
            state.cleanup.clear_ids.push(id);
        }
    }
}

struct Worker {
    journal: Arc<Mutex<TransferJobs>>,
    state: Arc<Mutex<State>>,
    time: Arc<TransferTime>,
    root: PathBuf,
    wake: WakeRelay,
    progress: ProgressMap,
    foreground: u64,
    mutation: u64,
}

impl Worker {
    fn current(&self) -> bool {
        self.time.local_cleanup_epoch() == Some(self.foreground)
    }

    fn run(&self, selected: &[TransferJob]) {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut attempted = 0;
        let mut busy = false;
        let mut checked_at = HashMap::new();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if !self.current() {
                return;
            }
            if selected.is_empty() {
                return;
            }
            let wake = self.wake.clone();
            let Ok(mut permit) =
                festerm_ios_window::try_local_file_cleanup(Arc::new(move || repaint(&wake)))
            else {
                attempted = selected.len();
                busy = true;
                return;
            };
            let current = || self.current() && Instant::now() < deadline;
            let mut ready = Vec::new();
            // Remove all selected known partials before checking their folders:
            // two cancelled rows in one folder must not block one another.
            for job in selected {
                if !current() {
                    break;
                }
                attempted += 1;
                checked_at.insert(
                    job.id.clone(),
                    festerm_ios_window::local_file_mutation_epoch(),
                );
                let unowned = self
                    .state
                    .lock()
                    .is_ok_and(|state| !state.jobs.contains_key(&job.id));
                let original = self
                    .journal
                    .lock()
                    .is_ok_and(|jobs| jobs.jobs().iter().find(|row| row.id == job.id) == Some(job));
                if !unowned || !original {
                    continue;
                }
                let mut removed = true;
                for stage in &job.local_stages {
                    match crate::transfer_local::remove_stage_current(
                        &self.root,
                        &job.recipe,
                        &stage.stage,
                        current,
                    ) {
                        Ok(true) => permit.mark_changed(),
                        Ok(false) => {}
                        Err(_) => {
                            removed = false;
                            break;
                        }
                    }
                }
                if removed {
                    ready.push(job);
                }
            }
            for job in ready {
                if !current() {
                    break;
                }
                if job.cleanup_uncertain
                    && crate::transfer_local::confirm_no_stages(&self.root, &job.recipe).is_err()
                {
                    continue;
                }
                if let Ok(mut journal) = self.journal.lock() {
                    if current() {
                        let _ = journal.settle_local_cleanup(job);
                    }
                }
            }
        }));
        if let Ok(mut state) = self.state.lock() {
            for (index, job) in selected.iter().enumerate() {
                if index < attempted {
                    let mutation = checked_at.get(&job.id).copied().unwrap_or(self.mutation);
                    state.cleanup.checked.insert(
                        job.id.clone(),
                        (self.foreground, mutation, busy, job.clone()),
                    );
                } else {
                    state.cleanup.checked.remove(&job.id);
                }
            }
            state.cleanup.running = false;
            state.cleanup.checking.clear();
            if let Ok(mut journal) = self.journal.lock() {
                if self.current() {
                    clear_requested(&mut state, &mut journal, &self.progress, || {
                        self.current() && Instant::now() < deadline
                    });
                }
            }
        }
        repaint(&self.wake);
    }
}

impl TransferOwner {
    pub fn cleanup_finished(&self) {
        let Some(foreground) = self.time.local_cleanup_epoch() else {
            return;
        };
        let mutation = festerm_ios_window::local_file_mutation_epoch();
        let active = festerm_ios_window::local_file_io_active();
        let Ok(mut state) = self.state.try_lock() else {
            return;
        };
        if state.cleanup.running {
            return;
        }
        let Ok(journal) = self.journal.try_lock() else {
            return;
        };
        state
            .cleanup
            .checked
            .retain(|id, _| journal.jobs().iter().any(|job| job.id == *id));
        let selected = journal
            .jobs()
            .iter()
            .filter(|job| {
                needs_cleanup(job)
                    && !state.jobs.contains_key(&job.id)
                    && !state.cleanup.checked.get(&job.id).is_some_and(
                        |(epoch, changed, busy, original)| {
                            *epoch == foreground
                                && *changed == mutation
                                && *busy == active
                                && original == *job
                        },
                    )
            })
            .take(MAX_BATCH)
            .cloned()
            .collect::<Vec<_>>();
        if selected.is_empty() {
            let ready = journal.jobs().iter().any(|job| {
                state.cleanup.clear_ids.contains(&job.id)
                    && matches!(job.phase, JobPhase::Completed | JobPhase::Cancelled)
                    && !job.cleanup_uncertain
                    && job.local_stages.is_empty()
            });
            if !ready {
                return;
            }
        }
        drop(journal);
        state.cleanup.running = true;
        state.cleanup.checking = selected.iter().map(|job| job.id.clone()).collect();
        for job in &selected {
            state
                .cleanup
                .checked
                .insert(job.id.clone(), (foreground, mutation, active, job.clone()));
        }
        drop(state);
        let worker = Worker {
            journal: self.journal.clone(),
            state: self.state.clone(),
            time: self.time.clone(),
            root: self.local_root.clone(),
            wake: self.wake.clone(),
            progress: self.progress.clone(),
            foreground,
            mutation,
        };
        if std::thread::Builder::new()
            .name("festerm-transfer-cleanup".into())
            .spawn(move || worker.run(&selected))
            .is_err()
        {
            if let Ok(mut state) = self.state.lock() {
                state.cleanup.running = false;
                state.cleanup.checking.clear();
            }
        }
    }
}

pub(super) fn message(state: &State, id: &ProfileId) -> &'static str {
    if state.cleanup.checking.contains(id) {
        "Cleaning up…"
    } else {
        "Cleanup pending."
    }
}

#[cfg(all(test, not(any(target_os = "ios", target_os = "android"))))]
mod tests {
    use super::*;
    use crate::transfer_jobs::{LocalIdentity, LocalStage};
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn cancelled_download(
        recorded: bool,
        remove_before_cleanup: bool,
    ) -> (tempfile::TempDir, Arc<TransferOwner>, ProfileId, PathBuf) {
        let (directory, owner, mut recipe, _) = super::super::tests::fixture();
        let destination = owner.local_root.join("download");
        fs::create_dir(&destination).unwrap();
        let binding = crate::transfer_local::capture(
            &owner.local_root,
            TransferDirection::Download,
            "download",
        )
        .unwrap();
        recipe.direction = TransferDirection::Download;
        recipe.source = "/remote/copy.bin".into();
        recipe.destination = "download".into();
        recipe.final_name = "copy.bin".into();
        recipe.local_root = binding.root;
        recipe.local_parent = binding.parent;
        recipe.local_source = None;
        let mut jobs = owner.journal.lock().unwrap();
        let id = jobs.admit(vec![recipe]).unwrap().remove(0);
        let attempt = jobs.start(&id).unwrap();
        jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
        let stage = destination.join(format!(".festerm-{}.part", ProfileId::generate()));
        if recorded {
            fs::write(&stage, b"partial").unwrap();
            fs::set_permissions(&stage, fs::Permissions::from_mode(0o600)).unwrap();
            let file = fs::File::open(&stage).unwrap();
            jobs.update(
                &attempt,
                JobUpdate::LocalStage(LocalStage {
                    name: stage.file_name().unwrap().to_str().unwrap().into(),
                    identity: LocalIdentity::capture(&file).unwrap(),
                }),
            )
            .unwrap();
            if remove_before_cleanup {
                fs::remove_file(&stage).unwrap();
            }
        }
        jobs.update(&attempt, JobUpdate::CleanupUncertain).unwrap();
        jobs.cancel(&id).unwrap();
        drop(jobs);
        (directory, owner, id, stage)
    }

    fn wait(owner: &TransferOwner, done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !done() && Instant::now() < deadline {
            owner.cleanup_finished();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(done(), "bounded cleanup did not settle");
    }

    #[test]
    fn automatic_cleanup_settles_legacy_missing_and_recorded_partials_without_network() {
        for (recorded, missing) in [(false, false), (true, true), (true, false)] {
            let (_directory, owner, id, stage) = cancelled_download(recorded, missing);
            let _ = owner.clear_finished();
            wait(&owner, || {
                !owner
                    .journal
                    .lock()
                    .unwrap()
                    .jobs()
                    .iter()
                    .any(|job| job.id == id)
            });
            assert!(!stage.exists());
            assert_eq!(
                fs::read(owner.local_root.join("source.txt")).unwrap(),
                b"source"
            );
            assert!(owner.state.lock().unwrap().ids.is_empty());
            assert!(owner.progress.lock().unwrap().is_empty());
        }
    }

    #[test]
    fn unrecorded_partial_is_preserved_and_clear_retries_after_it_is_gone() {
        let (_directory, owner, id, unknown) = cancelled_download(false, false);
        fs::write(&unknown, b"not this job's recorded file").unwrap();
        let _ = owner.clear_finished();
        wait(&owner, || {
            let state = owner.state.lock().unwrap();
            !state.cleanup.running && state.cleanup.checked.contains_key(&id)
        });
        assert!(unknown.exists());
        assert!(owner.journal.lock().unwrap().jobs()[0].cleanup_uncertain);
        fs::remove_file(&unknown).unwrap();
        let _ = owner.clear_finished();
        wait(&owner, || owner.journal.lock().unwrap().jobs().is_empty());
    }

    #[test]
    fn locked_foreground_does_not_remove_or_settle_a_partial() {
        let (_directory, owner, id, stage) = cancelled_download(true, false);
        owner.time.invalidate(Stop::DeviceLocked);
        owner.cleanup_finished();
        assert!(stage.exists());
        assert!(owner.journal.lock().unwrap().jobs()[0].cleanup_uncertain);
        assert!(!owner.state.lock().unwrap().cleanup.running);
        owner.time.foreground(None);
        wait(&owner, || {
            !owner
                .journal
                .lock()
                .unwrap()
                .jobs()
                .iter()
                .find(|job| job.id == id)
                .unwrap()
                .cleanup_uncertain
        });
        assert!(!stage.exists());
    }

    #[test]
    fn two_cancelled_jobs_in_one_folder_clear_together() {
        let (_directory, owner, _id, first) = cancelled_download(true, false);
        let mut jobs = owner.journal.lock().unwrap();
        let recipe = jobs.jobs()[0].recipe.clone();
        let second = first
            .parent()
            .unwrap()
            .join(format!(".festerm-{}.part", ProfileId::generate()));
        fs::write(&second, b"second").unwrap();
        fs::set_permissions(&second, fs::Permissions::from_mode(0o600)).unwrap();
        let id = jobs.admit(vec![recipe]).unwrap().remove(0);
        let attempt = jobs.start(&id).unwrap();
        jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
        jobs.update(
            &attempt,
            JobUpdate::LocalStage(LocalStage {
                name: second.file_name().unwrap().to_str().unwrap().into(),
                identity: LocalIdentity::capture(&fs::File::open(&second).unwrap()).unwrap(),
            }),
        )
        .unwrap();
        jobs.update(&attempt, JobUpdate::CleanupUncertain).unwrap();
        jobs.cancel(&id).unwrap();
        drop(jobs);
        let _ = owner.clear_finished();
        wait(&owner, || owner.journal.lock().unwrap().jobs().is_empty());
        assert!(!first.exists() && !second.exists());
    }

    #[test]
    fn current_worker_ownership_defers_terminal_partial_cleanup() {
        let (_directory, owner, id, stage) = cancelled_download(true, false);
        owner
            .state
            .lock()
            .unwrap()
            .jobs
            .insert(id.clone(), CancelToken::new());
        owner.cleanup_finished();
        assert!(stage.exists());
        assert!(!owner.state.lock().unwrap().cleanup.running);
        owner.state.lock().unwrap().jobs.remove(&id);
        wait(&owner, || {
            !owner.journal.lock().unwrap().jobs()[0].cleanup_uncertain
        });
        assert!(!stage.exists());
    }
}
