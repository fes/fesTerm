//! A separate, finite UIKit assertion for an already-running shell.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const MAX_GRACE: Duration = Duration::from_secs(30);

#[cfg(any(target_os = "ios", test))]
fn remaining_grace(deadline: Instant, now: Instant) -> Result<Duration, &'static str> {
    deadline
        .checked_duration_since(now)
        .filter(|remaining| !remaining.is_zero())
        .map(|remaining| remaining.min(MAX_GRACE))
        .ok_or("The shell background grace deadline has expired")
}

#[cfg(any(target_os = "ios", test))]
type StopCallback = Arc<dyn Fn() + Send + Sync>;

#[cfg(target_os = "ios")]
#[path = "shell_background_ios.rs"]
mod ios;

/// Best-effort shell grace, bounded locally to 30 seconds and possibly shorter
/// at iOS's discretion. This grants no file-transfer or continued-processing
/// runtime. The caller must retire the task on foreground return.
pub struct ShellBackgroundTask {
    #[cfg(target_os = "ios")]
    native: ios::ShellBackgroundTask,
    #[cfg(not(target_os = "ios"))]
    _unsupported: (),
}

impl ShellBackgroundTask {
    /// Acquire on the main thread while Active or Inactive, before Background.
    /// The stop callback must return promptly and may run on any thread, even
    /// before this call returns. Expiration or protected-data lock calls it once.
    pub fn start(stop: Arc<dyn Fn() + Send + Sync>) -> Result<Self, &'static str> {
        Self::start_until(Instant::now() + MAX_GRACE, stop)
    }

    /// Preserve the episode's original absolute deadline. Deadlines beyond 30
    /// seconds are clamped at admission; expired deadlines acquire no assertion.
    pub fn start_until(
        deadline: Instant,
        stop: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, &'static str> {
        #[cfg(target_os = "ios")]
        return ios::ShellBackgroundTask::start_until(deadline, stop).map(|native| Self { native });
        #[cfg(not(target_os = "ios"))]
        {
            let _ = (deadline, stop);
            Err("Shell background grace is unavailable on this platform")
        }
    }

    /// Release promptly, without invoking the stop callback. Drop also releases.
    pub fn finish(&self) {
        #[cfg(target_os = "ios")]
        self.native.finish();
    }
}

#[cfg(test)]
#[test]
fn deadline_preserves_remaining_time_and_clamps_admission() {
    let now = Instant::now();
    assert!(remaining_grace(now, now).is_err());
    assert!(remaining_grace(now - Duration::from_secs(1), now).is_err());
    assert_eq!(
        remaining_grace(now + Duration::from_secs(4), now),
        Ok(Duration::from_secs(4))
    );
    assert_eq!(
        remaining_grace(now + Duration::from_secs(90), now),
        Ok(MAX_GRACE)
    );
}

#[cfg(any(target_os = "ios", test))]
mod ownership {
    use super::StopCallback;
    use std::sync::Mutex;

    /// One owner per assertion; delayed callbacks retain only a Weak reference.
    pub(super) struct Owner(Mutex<Option<StopCallback>>);

    impl Owner {
        pub(super) fn new(stop: StopCallback) -> Self {
            Self(Mutex::new(Some(stop)))
        }

        pub(super) fn take(&self) -> Option<StopCallback> {
            self.0.lock().unwrap().take()
        }

        pub(super) fn is_live(&self) -> bool {
            self.0.lock().unwrap().is_some()
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc, Barrier,
        };

        #[test]
        fn expiration_and_lock_stop_once() {
            let calls = Arc::new(AtomicUsize::new(0));
            let count = calls.clone();
            let owner = Owner::new(Arc::new(move || {
                count.fetch_add(1, Ordering::SeqCst);
            }));
            let barrier = Barrier::new(2);
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    barrier.wait();
                    if let Some(stop) = owner.take() {
                        stop();
                    }
                });
                barrier.wait();
                if let Some(stop) = owner.take() {
                    stop();
                }
            });
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            assert!(!owner.is_live());
        }

        #[test]
        fn finish_and_late_expiration_do_not_stop_replacement() {
            let old = Arc::new(Owner::new(Arc::new(|| panic!("finished owner stopped"))));
            let timer = Arc::downgrade(&old);
            drop(old.take()); // The same transition used by finish and Drop.
            assert!(timer.upgrade().unwrap().take().is_none());
            drop(old);
            let replacement = Owner::new(Arc::new(|| panic!("replacement stopped")));
            assert!(timer.upgrade().is_none());
            assert!(replacement.is_live());
        }

        #[test]
        fn dropped_owner_does_not_remain_alive_for_timer() {
            let timer = {
                let owner = Arc::new(Owner::new(Arc::new(|| panic!("dropped owner stopped"))));
                Arc::downgrade(&owner)
            };
            assert!(timer.upgrade().is_none());
        }
    }
}

#[cfg(all(test, not(target_os = "ios")))]
#[test]
fn unsupported_platform_does_not_start_or_call_stop() {
    assert!(ShellBackgroundTask::start(Arc::new(|| panic!("unsupported stop"))).is_err());
}
