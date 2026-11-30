//! A native time assertion never grants account, root or publication authority.
//! This separate lease allows an admitted transfer to survive view inactivity
//! while ordinary inventory/session leases continue to retire on suspension.

use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use festerm_ios_window::{
    BackgroundTransferStop, BackgroundTransferTask, PendingBackgroundTransferTask,
};

const MAX_ATTEMPTS: usize = 32;
type NativeStop = Arc<dyn Fn(BackgroundTransferStop) + Send + Sync>;

pub(crate) fn process_time() -> Arc<TransferTime> {
    #[cfg(any(target_os = "ios", target_os = "android"))]
    {
        static TIME: std::sync::OnceLock<Arc<TransferTime>> = std::sync::OnceLock::new();
        TIME.get_or_init(|| Arc::new(TransferTime::default()))
            .clone()
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    Arc::new(TransferTime::default())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Stop {
    DeviceLocked,
    PrivacyExpired,
    AuthorityChanged,
    UserCancelled,
    SystemStopped,
    FiniteTimeExpired,
    ContinuedProcessingExpired,
    Completed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StartFailure {
    Unavailable,
    Stopped(Stop),
}

struct AttemptState {
    stopped: Option<Stop>,
    deadline: Option<Instant>,
}

struct Attempt {
    state: Mutex<AttemptState>,
    changed: Condvar,
    cancel: Arc<dyn Fn() + Send + Sync>,
}

impl Attempt {
    fn stop(&self, reason: Stop) -> Stop {
        let (first, actual) = {
            let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(actual) = state.stopped {
                (false, actual)
            } else {
                let reason = if reason == Stop::Completed
                    && state
                        .deadline
                        .is_some_and(|deadline| Instant::now() >= deadline)
                {
                    Stop::PrivacyExpired
                } else {
                    reason
                };
                state.stopped = Some(reason);
                self.changed.notify_all();
                (true, reason)
            }
        };
        // Callbacks only fence/cancel; never invoke an AppLock or journal here.
        if first && actual != Stop::Completed {
            (self.cancel)();
        }
        actual
    }

    fn check_at(&self, now: Instant) -> Result<(), Stop> {
        let state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(reason) = state.stopped {
            return Err(reason);
        }
        if state.deadline.is_some_and(|deadline| now >= deadline) {
            drop(state);
            self.stop(Stop::PrivacyExpired);
            return Err(Stop::PrivacyExpired);
        }
        Ok(())
    }

    fn watch(self: Arc<Self>) {
        let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if state.stopped.is_some() {
                return;
            }
            if let Some(deadline) = state.deadline {
                let now = Instant::now();
                if now >= deadline {
                    drop(state);
                    self.stop(Stop::PrivacyExpired);
                    return;
                }
                state = self
                    .changed
                    .wait_timeout(state, deadline - now)
                    .unwrap_or_else(|p| p.into_inner())
                    .0;
            } else {
                state = self.changed.wait(state).unwrap_or_else(|p| p.into_inner());
            }
        }
    }
}

struct Policy {
    foreground_epoch: u64,
    foreground: bool,
    unlocked: bool,
    grace: Option<Duration>,
    attempts: Vec<Weak<Attempt>>,
}

/// Shared with native lock callbacks; never calls back into the lock handle.
pub(crate) struct TransferTime(Mutex<Policy>);

impl Default for TransferTime {
    fn default() -> Self {
        Self(Mutex::new(Policy {
            foreground_epoch: 0,
            foreground: false,
            unlocked: false,
            grace: Some(Duration::ZERO),
            attempts: Vec::new(),
        }))
    }
}

impl TransferTime {
    /// Captured before checking the independent native AppLock state.
    pub(crate) fn foreground_epoch(&self) -> u64 {
        self.0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .foreground_epoch
    }

    /// Admit a fresh unlocked frame only if its privacy snapshot is current.
    /// `None` means AppLock has no inactivity deadline, not unlimited OS time.
    pub(crate) fn foreground_if_current(&self, epoch: u64, grace: Option<Duration>) -> bool {
        let mut policy = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if epoch != policy.foreground_epoch || epoch == u64::MAX {
            return false;
        }
        if !policy.foreground || !policy.unlocked {
            policy.foreground_epoch = policy.foreground_epoch.saturating_add(1);
            if policy.foreground_epoch == u64::MAX {
                return false;
            }
        }
        policy.foreground = true;
        policy.unlocked = true;
        policy.grace = grace;
        let mut expired = Vec::new();
        policy.attempts.retain(|weak| {
            if let Some(attempt) = weak.upgrade() {
                let mut state = attempt.state.lock().unwrap_or_else(|p| p.into_inner());
                if state
                    .deadline
                    .is_some_and(|deadline| Instant::now() >= deadline)
                {
                    expired.push(attempt.clone());
                } else {
                    state.deadline = None;
                }
                attempt.changed.notify_all();
                true
            } else {
                false
            }
        });
        drop(policy);
        for attempt in expired {
            attempt.stop(Stop::PrivacyExpired);
        }
        true
    }

    #[cfg(test)]
    pub(crate) fn foreground(&self, grace: Option<Duration>) {
        assert!(self.foreground_if_current(self.foreground_epoch(), grace));
    }

    pub(crate) fn inactive(&self) {
        let mut policy = self.0.lock().unwrap_or_else(|p| p.into_inner());
        policy.foreground_epoch = policy.foreground_epoch.saturating_add(1);
        if !policy.foreground {
            return;
        }
        policy.foreground = false;
        let deadline = policy
            .grace
            .and_then(|grace| Instant::now().checked_add(grace));
        policy.attempts.retain(|weak| {
            if let Some(attempt) = weak.upgrade() {
                attempt
                    .state
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .deadline = deadline;
                attempt.changed.notify_all();
                true
            } else {
                false
            }
        });
    }

    pub(crate) fn invalidate(&self, reason: Stop) {
        let attempts = {
            let mut policy = self.0.lock().unwrap_or_else(|p| p.into_inner());
            policy.foreground = false;
            policy.unlocked = false;
            policy.foreground_epoch = policy.foreground_epoch.saturating_add(1);
            policy
                .attempts
                .drain(..)
                .filter_map(|weak| weak.upgrade())
                .collect::<Vec<_>>()
        };
        for attempt in attempts {
            attempt.stop(reason);
        }
    }

    /// Local housekeeping needs fresh foreground/unlock, not a background task.
    pub(crate) fn local_cleanup_epoch(&self) -> Option<u64> {
        let policy = self.0.lock().ok()?;
        (policy.foreground && policy.unlocked && policy.foreground_epoch != u64::MAX)
            .then_some(policy.foreground_epoch)
    }

    fn admit(&self, cancel: Arc<dyn Fn() + Send + Sync>) -> Result<Arc<Attempt>, &'static str> {
        let mut policy = self.0.lock().unwrap_or_else(|p| p.into_inner());
        policy.attempts.retain(|weak| weak.strong_count() != 0);
        if !policy.foreground || !policy.unlocked || policy.foreground_epoch == u64::MAX {
            return Err("Unlock fesTerm before starting a background transfer");
        }
        if policy.attempts.len() >= MAX_ATTEMPTS {
            return Err("The background transfer queue is full");
        }
        let attempt = Arc::new(Attempt {
            state: Mutex::new(AttemptState {
                stopped: None,
                deadline: None,
            }),
            changed: Condvar::new(),
            cancel,
        });
        policy.attempts.push(Arc::downgrade(&attempt));
        Ok(attempt)
    }

    /// Starts native admission as part of the foreground action. The worker
    /// still needs to consume the native acknowledgement before it may do I/O.
    pub(crate) fn request(
        &self,
        cancel: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<PendingTimeLease, StartFailure> {
        let (attempt, native) = self.request_runtime(cancel, BackgroundTransferTask::request)?;
        Ok(PendingTimeLease { attempt, native })
    }

    pub(crate) fn start_recovery(
        &self,
        cancel: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<TimeLease, StartFailure> {
        let (attempt, native) =
            self.request_runtime(cancel, BackgroundTransferTask::start_recovery)?;
        TimeLease::start_watcher(attempt, native)
    }

    fn request_runtime<T>(
        &self,
        cancel: Arc<dyn Fn() + Send + Sync>,
        request: impl FnOnce(NativeStop) -> Result<T, &'static str>,
    ) -> Result<(Arc<Attempt>, T), StartFailure> {
        let attempt = self.admit(cancel).map_err(|_| StartFailure::Unavailable)?;
        let weak = Arc::downgrade(&attempt);
        let stop: NativeStop = Arc::new(move |reason| {
            if let Some(attempt) = weak.upgrade() {
                attempt.stop(match reason {
                    BackgroundTransferStop::SystemStopped => Stop::SystemStopped,
                    BackgroundTransferStop::FiniteTimeExpired => Stop::FiniteTimeExpired,
                    BackgroundTransferStop::ContinuedProcessingExpired => {
                        Stop::ContinuedProcessingExpired
                    }
                    BackgroundTransferStop::UserCancelled => Stop::UserCancelled,
                    BackgroundTransferStop::DeviceLocked => Stop::DeviceLocked,
                });
            }
        });
        let native = checked_start(&attempt, || request(stop))?;
        Ok((attempt, native))
    }
}

fn checked_start<T>(
    attempt: &Attempt,
    start: impl FnOnce() -> Result<T, &'static str>,
) -> Result<T, StartFailure> {
    attempt
        .check_at(Instant::now())
        .map_err(StartFailure::Stopped)?;
    let result = start();
    attempt
        .check_at(Instant::now())
        .map_err(StartFailure::Stopped)?;
    result.map_err(|_| match attempt.stop(Stop::SystemStopped) {
        Stop::SystemStopped => StartFailure::Unavailable,
        stopped => StartFailure::Stopped(stopped),
    })
}

pub(crate) struct PendingTimeLease {
    attempt: Arc<Attempt>,
    native: PendingBackgroundTransferTask,
}

impl PendingTimeLease {
    pub(crate) fn wait(self) -> Result<TimeLease, StartFailure> {
        let Self { attempt, native } = self;
        let native = checked_start(&attempt, || native.wait())?;
        TimeLease::start_watcher(attempt, native)
    }
}

pub(crate) struct TimeLease {
    attempt: Arc<Attempt>,
    native: BackgroundTransferTask,
}

impl TimeLease {
    fn start_watcher(
        attempt: Arc<Attempt>,
        native: BackgroundTransferTask,
    ) -> Result<Self, StartFailure> {
        let watcher = attempt.clone();
        if std::thread::Builder::new()
            .name("festerm-transfer-time".into())
            .spawn(move || watcher.watch())
            .is_err()
        {
            native.finish(false);
            attempt.stop(Stop::SystemStopped);
            return Err(StartFailure::Unavailable);
        }
        Ok(Self { attempt, native })
    }

    pub(crate) fn stop_reason(&self) -> Option<Stop> {
        let _ = self.check();
        self.attempt
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .stopped
    }
    pub(crate) fn check(&self) -> Result<(), Stop> {
        self.attempt.check_at(Instant::now())
    }
    pub(crate) fn progress(&self, done: u64, total: Option<u64>) {
        if self.check().is_ok() {
            self.native.update_progress(done, total);
        }
    }
    pub(crate) fn finish(&self, success: bool) {
        let completed = self.attempt.stop(Stop::Completed) == Stop::Completed;
        self.native.finish(success && completed);
    }
}

impl Drop for TimeLease {
    fn drop(&mut self) {
        self.attempt.stop(Stop::SystemStopped);
        self.native.finish(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_cleanup_foreground_epoch_never_revives_after_lock_or_app_switch() {
        let time = TransferTime::default();
        assert_eq!(time.local_cleanup_epoch(), None);
        time.foreground(None);
        let first = time.local_cleanup_epoch().unwrap();
        time.foreground(None);
        assert_eq!(time.local_cleanup_epoch(), Some(first));
        time.inactive();
        assert_eq!(time.local_cleanup_epoch(), None);
        time.foreground(None);
        assert_ne!(time.local_cleanup_epoch(), Some(first));
        let second = time.local_cleanup_epoch().unwrap();
        time.invalidate(Stop::DeviceLocked);
        time.foreground(None);
        assert_ne!(time.local_cleanup_epoch(), Some(second));
        time.0.lock().unwrap().foreground_epoch = u64::MAX;
        assert_eq!(time.local_cleanup_epoch(), None);
    }

    #[test]
    fn stale_foreground_frame_cannot_admit_cleanup_or_transfers_after_native_cut() {
        for was_foreground in [false, true] {
            for device_locked in [false, true] {
                let time = TransferTime::default();
                if was_foreground {
                    time.foreground(None);
                }
                // The frame has captured its epoch and read unlocked AppLock
                // state. The native cut then wins before the frame admits.
                let stale = time.foreground_epoch();
                if device_locked {
                    time.invalidate(Stop::DeviceLocked);
                } else {
                    time.inactive();
                }
                assert!(!time.foreground_if_current(stale, None));
                assert_eq!(time.local_cleanup_epoch(), None);
                assert!(time.admit(Arc::new(|| {})).is_err());

                let fresh = time.foreground_epoch();
                assert!(time.foreground_if_current(fresh, None));
                assert!(time.local_cleanup_epoch().is_some());
                assert!(time.admit(Arc::new(|| {})).is_ok());
            }
        }
    }

    #[test]
    fn repeated_inactive_cuts_fence_new_frames_without_renewing_grace() {
        let time = TransferTime::default();
        time.foreground(Some(Duration::from_secs(30)));
        let attempt = time.admit(Arc::new(|| {})).unwrap();
        time.inactive();
        let deadline = attempt.state.lock().unwrap().deadline;
        assert!(deadline.is_some());

        let stale = time.foreground_epoch();
        time.inactive();
        assert!(!time.foreground_if_current(stale, None));
        assert_eq!(attempt.state.lock().unwrap().deadline, deadline);
    }
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn admitted(policy: &TransferTime) -> (Arc<Attempt>, Arc<AtomicUsize>) {
        let count = Arc::new(AtomicUsize::new(0));
        let seen = count.clone();
        let attempt = policy
            .admit(Arc::new(move || {
                seen.fetch_add(1, Ordering::SeqCst);
            }))
            .unwrap();
        (attempt, count)
    }

    #[test]
    fn inactivity_preserves_only_admitted_work_until_monotonic_deadline() {
        let policy = TransferTime::default();
        assert!(policy.admit(Arc::new(|| {})).is_err());
        policy.foreground(Some(Duration::from_secs(15)));
        let (attempt, count) = admitted(&policy);
        policy.inactive();
        assert!(policy.admit(Arc::new(|| {})).is_err());
        assert_eq!(attempt.check_at(Instant::now()), Ok(()));
        assert_eq!(
            attempt.check_at(Instant::now() + Duration::from_secs(16)),
            Err(Stop::PrivacyExpired)
        );
        policy.foreground(None);
        assert_eq!(attempt.check_at(Instant::now()), Err(Stop::PrivacyExpired));
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn foreground_request_survives_inactivity_while_the_worker_waits_for_acknowledgement() {
        let policy = TransferTime::default();
        policy.foreground(Some(Duration::from_secs(30)));
        let (acknowledge, pending) = std::sync::mpsc::channel();
        let (attempt, pending) = policy
            .request_runtime(Arc::new(|| {}), |_| Ok(pending))
            .unwrap();

        // Home arrives before the transfer worker is even scheduled.
        policy.inactive();
        assert!(matches!(
            policy.request_runtime::<()>(Arc::new(|| {}), |_| panic!("new request while inactive")),
            Err(StartFailure::Unavailable)
        ));
        let (waiting, started_waiting) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            checked_start(&attempt, || {
                waiting.send(()).unwrap();
                pending.recv().map_err(|_| "OS acknowledgement missing")
            })
        });
        started_waiting.recv().unwrap();
        assert!(!worker.is_finished());
        acknowledge.send(()).unwrap();
        assert_eq!(worker.join().unwrap(), Ok(()));
    }

    #[test]
    fn unacknowledged_or_revoked_requests_cannot_yield_a_transfer_lease() {
        let policy = TransferTime::default();
        policy.foreground(None);
        assert!(matches!(
            policy.request_runtime::<()>(Arc::new(|| {}), |_| Err("OS refused startup")),
            Err(StartFailure::Unavailable)
        ));
        for (native, expected) in [
            (BackgroundTransferStop::UserCancelled, Stop::UserCancelled),
            (
                BackgroundTransferStop::FiniteTimeExpired,
                Stop::FiniteTimeExpired,
            ),
            (
                BackgroundTransferStop::ContinuedProcessingExpired,
                Stop::ContinuedProcessingExpired,
            ),
        ] {
            let (attempt, pending) = policy.request_runtime(Arc::new(|| {}), Ok).unwrap();
            assert_eq!(
                checked_start(&attempt, || {
                    pending(native);
                    Ok(())
                }),
                Err(StartFailure::Stopped(expected))
            );
        }
        let (attempt, ()) = policy.request_runtime(Arc::new(|| {}), |_| Ok(())).unwrap();
        policy.invalidate(Stop::DeviceLocked);
        assert_eq!(
            checked_start::<()>(&attempt, || panic!(
                "revoked startup waited for native time"
            )),
            Err(StartFailure::Stopped(Stop::DeviceLocked))
        );
    }

    #[test]
    fn old_callback_cannot_cancel_successor_and_loss_is_one_way() {
        let policy = TransferTime::default();
        policy.foreground(None);
        let (first, first_count) = admitted(&policy);
        policy.invalidate(Stop::AuthorityChanged);
        policy.foreground(None);
        let (second, second_count) = admitted(&policy);
        first.stop(Stop::UserCancelled);
        assert_eq!(second.check_at(Instant::now()), Ok(()));
        assert_eq!(first_count.load(Ordering::SeqCst), 1);
        assert_eq!(second_count.load(Ordering::SeqCst), 0);
        policy.invalidate(Stop::DeviceLocked);
        assert_eq!(second.check_at(Instant::now()), Err(Stop::DeviceLocked));
    }

    #[test]
    fn cancellation_runs_outside_policy_and_attempt_mutexes() {
        let policy = Arc::new(TransferTime::default());
        policy.foreground(None);
        let weak = Arc::downgrade(&policy);
        let attempt = policy
            .admit(Arc::new(move || {
                weak.upgrade().unwrap().inactive();
            }))
            .unwrap();
        policy.invalidate(Stop::DeviceLocked);
        assert_eq!(attempt.check_at(Instant::now()), Err(Stop::DeviceLocked));
    }

    #[test]
    fn queue_bound_retires_dead_weak_owners() {
        let policy = TransferTime::default();
        policy.foreground(None);
        let attempts = (0..MAX_ATTEMPTS)
            .map(|_| admitted(&policy).0)
            .collect::<Vec<_>>();
        assert!(policy.admit(Arc::new(|| {})).is_err());
        drop(attempts);
        assert!(policy.admit(Arc::new(|| {})).is_ok());
    }
}
