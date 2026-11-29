//! A native time assertion never grants account, root or publication authority.
//! This separate lease allows an admitted transfer to survive view inactivity
//! while ordinary inventory/session leases continue to retire on suspension.

use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::{Duration, Instant};

use festerm_ios_window::{BackgroundTransferStop, BackgroundTransferTask};

const MAX_ATTEMPTS: usize = 32;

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
    Completed,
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
            foreground: false,
            unlocked: false,
            grace: Some(Duration::ZERO),
            attempts: Vec::new(),
        }))
    }
}

impl TransferTime {
    /// Called only after fresh foreground/unlock policy has been established.
    /// `None` means AppLock has no inactivity deadline, not unlimited OS time.
    pub(crate) fn foreground(&self, grace: Option<Duration>) {
        let mut policy = self.0.lock().unwrap_or_else(|p| p.into_inner());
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
    }

    pub(crate) fn inactive(&self) {
        let mut policy = self.0.lock().unwrap_or_else(|p| p.into_inner());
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

    fn admit(&self, cancel: Arc<dyn Fn() + Send + Sync>) -> Result<Arc<Attempt>, &'static str> {
        let mut policy = self.0.lock().unwrap_or_else(|p| p.into_inner());
        policy.attempts.retain(|weak| weak.strong_count() != 0);
        if !policy.foreground || !policy.unlocked {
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

    /// Worker-thread admission. No transfer I/O is allowed before this returns.
    pub(crate) fn start(
        &self,
        cancel: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<TimeLease, &'static str> {
        self.start_mode(cancel, false)
    }

    pub(crate) fn start_recovery(
        &self,
        cancel: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<TimeLease, &'static str> {
        self.start_mode(cancel, true)
    }

    fn start_mode(
        &self,
        cancel: Arc<dyn Fn() + Send + Sync>,
        recovery: bool,
    ) -> Result<TimeLease, &'static str> {
        let attempt = self.admit(cancel)?;
        let weak = Arc::downgrade(&attempt);
        let stop: Arc<dyn Fn(BackgroundTransferStop) + Send + Sync> = Arc::new(move |reason| {
            if let Some(attempt) = weak.upgrade() {
                attempt.stop(match reason {
                    BackgroundTransferStop::SystemStopped => Stop::SystemStopped,
                    BackgroundTransferStop::UserCancelled => Stop::UserCancelled,
                    BackgroundTransferStop::DeviceLocked => Stop::DeviceLocked,
                });
            }
        });
        let native = match if recovery {
            BackgroundTransferTask::start_recovery(stop)
        } else {
            BackgroundTransferTask::start(stop)
        } {
            Ok(native) => native,
            Err(error) => {
                attempt.stop(Stop::SystemStopped);
                return Err(error);
            }
        };
        if attempt.check_at(Instant::now()).is_err() {
            native.finish(false);
            return Err("Background transfer admission ended");
        }
        let watcher = attempt.clone();
        if std::thread::Builder::new()
            .name("festerm-transfer-time".into())
            .spawn(move || watcher.watch())
            .is_err()
        {
            attempt.stop(Stop::SystemStopped);
            native.finish(false);
            return Err("Background transfer monitoring is unavailable");
        }
        Ok(TimeLease { attempt, native })
    }
}

pub(crate) struct TimeLease {
    attempt: Arc<Attempt>,
    native: BackgroundTransferTask,
}

impl TimeLease {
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
