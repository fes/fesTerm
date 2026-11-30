//! OS runtime for a user-initiated file transfer. The caller owns authorization,
//! cancellation of I/O, and durable job state.

use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackgroundTransferCapability {
    Unsupported,
    Finite,
    Continued,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackgroundTransferStop {
    /// The OS ended the assertion. Some platforms use this for system UI Cancel too.
    SystemStopped,
    /// UIKit ended the app's finite background assertion.
    FiniteTimeExpired,
    /// iOS ended continued processing. Its callback can also mean system UI Cancel.
    ContinuedProcessingExpired,
    UserCancelled,
    DeviceLocked,
}

type StopCallback = Arc<dyn Fn(BackgroundTransferStop) + Send + Sync>;

#[cfg(target_os = "ios")]
#[path = "background_transfer_ios.rs"]
mod ios;

#[cfg(target_os = "android")]
use festerm_android_platform::background_transfer as platform;
#[cfg(target_os = "ios")]
use ios as platform;

/// Holds one OS assertion. Drop releases an unfinished assertion as failed.
pub struct BackgroundTransferTask {
    #[cfg(any(target_os = "ios", target_os = "android"))]
    native: platform::BackgroundTransferTask,
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    _unsupported: (),
}

/// A native request already submitted during foreground admission.
pub struct PendingBackgroundTransferTask {
    #[cfg(target_os = "ios")]
    native: platform::BackgroundTransferTask,
    #[cfg(target_os = "android")]
    native: platform::PendingBackgroundTransferTask,
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    _unsupported: (),
}

impl PendingBackgroundTransferTask {
    /// Waits for native acknowledgement on the transfer worker.
    pub fn wait(self) -> Result<BackgroundTransferTask, &'static str> {
        #[cfg(target_os = "ios")]
        return Ok(BackgroundTransferTask {
            native: self.native,
        });
        #[cfg(target_os = "android")]
        return self
            .native
            .wait()
            .map(|native| BackgroundTransferTask { native });
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        Err("Background transfers are unavailable on this platform")
    }
}

impl BackgroundTransferTask {
    /// Requests runtime immediately after an explicit foreground transfer action.
    /// Call on a worker thread. The stop callback must return promptly and may
    /// run before `start` returns.
    pub fn start(stop: StopCallback) -> Result<Self, &'static str> {
        Self::request(stop)?.wait()
    }

    /// Issues the native request in the explicit foreground action. UIKit
    /// grants its assertion synchronously on the main thread. Android only
    /// submits the service request here and acknowledges after promotion.
    pub fn request(stop: StopCallback) -> Result<PendingBackgroundTransferTask, &'static str> {
        #[cfg(target_os = "ios")]
        return platform::BackgroundTransferTask::start(stop, true)
            .map(|native| PendingBackgroundTransferTask { native });
        #[cfg(target_os = "android")]
        return platform::BackgroundTransferTask::request(Arc::new(move |reason| {
            stop(match reason {
                platform::BackgroundTransferStop::SystemStopped => {
                    BackgroundTransferStop::SystemStopped
                }
                platform::BackgroundTransferStop::UserCancelled => {
                    BackgroundTransferStop::UserCancelled
                }
                platform::BackgroundTransferStop::DeviceLocked => {
                    BackgroundTransferStop::DeviceLocked
                }
            })
        }))
        .map(|native| PendingBackgroundTransferTask { native });
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            drop(stop);
            Err("Background transfers are unavailable on this platform")
        }
    }

    /// Requests runtime for recovery admitted in the foreground after a process
    /// restart. iOS uses a finite UIKit assertion for this automatic workload.
    pub fn start_recovery(stop: StopCallback) -> Result<Self, &'static str> {
        #[cfg(target_os = "ios")]
        return platform::BackgroundTransferTask::start(stop, false).map(|native| Self { native });
        #[cfg(not(target_os = "ios"))]
        Self::start(stop)
    }

    /// Describes the OS mechanism available to the app. Each request can still fail.
    pub fn capability() -> BackgroundTransferCapability {
        #[cfg(target_os = "ios")]
        return platform::capability();
        #[cfg(target_os = "android")]
        return match platform::capability() {
            platform::BackgroundTransferCapability::Unsupported => {
                BackgroundTransferCapability::Unsupported
            }
            platform::BackgroundTransferCapability::Finite => BackgroundTransferCapability::Finite,
            platform::BackgroundTransferCapability::Continued => {
                BackgroundTransferCapability::Continued
            }
        };
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        BackgroundTransferCapability::Unsupported
    }

    /// Reports actual transferred bytes. Unknown totals remain indeterminate.
    pub fn update_progress(&self, completed: u64, total: Option<u64>) {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        self.native.update_progress(completed, total);
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        let _ = (completed, total);
    }

    pub fn finish(&self, success: bool) {
        #[cfg(any(target_os = "ios", target_os = "android"))]
        self.native.finish(success);
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        let _ = success;
    }
}

#[cfg(any(target_os = "ios", test))]
mod construction {
    use std::{sync::mpsc::SyncSender, time::Instant};

    /// Acknowledge only after the worker invokes the scheduler. The request
    /// remains on that worker. Acknowledgment is separate from OS acceptance.
    pub(super) fn issue_and_acknowledge<T>(
        deadline: Instant,
        ready: SyncSender<()>,
        is_live: impl Fn() -> bool,
        construct: impl FnOnce() -> Option<T>,
        issue: impl FnOnce(T, &dyn Fn() -> bool) -> bool,
    ) {
        let current = || Instant::now() < deadline && is_live();
        if !current() {
            return;
        }
        let Some(request) = construct() else { return };
        if current() && issue(request, &current) && current() {
            let _ = ready.send(());
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{cell::Cell, sync::mpsc, time::Duration};

        const TEST_BUDGET: Duration = Duration::from_secs(5);

        #[test]
        fn foreground_acknowledges_only_after_scheduler_invocation_returns() {
            let (ready, receive) = mpsc::sync_channel(1);
            let (entered, issuing) = mpsc::sync_channel(1);
            let (returned, return_gate) = mpsc::sync_channel(1);
            std::thread::scope(|scope| {
                scope.spawn(move || {
                    issue_and_acknowledge(
                        Instant::now() + TEST_BUDGET,
                        ready,
                        || true,
                        || Some(7),
                        |request, current| {
                            assert_eq!(request, 7);
                            assert!(current());
                            entered.send(()).unwrap();
                            return_gate.recv_timeout(TEST_BUDGET).unwrap();
                            true
                        },
                    );
                });
                issuing.recv_timeout(TEST_BUDGET).unwrap();
                assert_eq!(receive.try_recv(), Err(mpsc::TryRecvError::Empty));
                returned.send(()).unwrap();
                receive.recv_timeout(TEST_BUDGET).unwrap();
            });
        }

        #[test]
        fn expired_cancelled_or_unissued_requests_are_not_acknowledged() {
            let (ready, receive) = mpsc::sync_channel(1);
            issue_and_acknowledge(
                Instant::now(),
                ready,
                || true,
                || -> Option<()> { panic!("expired request constructed") },
                |_, _| panic!("expired request submitted"),
            );
            assert_eq!(receive.try_recv(), Err(mpsc::TryRecvError::Disconnected));

            for cancel_in_constructor in [false, true] {
                let (ready, receive) = mpsc::sync_channel(1);
                let live = Cell::new(true);
                issue_and_acknowledge(
                    Instant::now() + TEST_BUDGET,
                    ready,
                    || live.get(),
                    || {
                        if cancel_in_constructor {
                            live.set(false);
                            Some(())
                        } else {
                            None
                        }
                    },
                    |_, _| panic!("failed or cancelled construction submitted"),
                );
                assert_eq!(receive.try_recv(), Err(mpsc::TryRecvError::Disconnected));
            }

            for issued_before_cancellation in [false, true] {
                let (ready, receive) = mpsc::sync_channel(1);
                let entered = Cell::new(false);
                let live = Cell::new(true);
                issue_and_acknowledge(
                    Instant::now() + TEST_BUDGET,
                    ready,
                    || live.get(),
                    || Some(()),
                    |_, _| {
                        entered.set(true);
                        if issued_before_cancellation {
                            live.set(false);
                        }
                        issued_before_cancellation
                    },
                );
                assert!(entered.get());
                assert_eq!(receive.try_recv(), Err(mpsc::TryRecvError::Disconnected));
            }
        }
    }
}

#[cfg(any(target_os = "ios", test))]
mod lease {
    use super::StopCallback;
    use std::sync::{Arc, Mutex};

    pub(super) type Progress = (u64, Option<u64>);

    /// Scheduler registrations can outlive the worker lease. Keep only its
    /// terminal result for a late launch callback.
    #[derive(Clone, Default)]
    pub(super) struct Completion(Arc<Mutex<Option<bool>>>);

    impl Completion {
        pub(super) fn outcome(&self) -> Option<bool> {
            *self.0.lock().unwrap()
        }
    }

    #[derive(Default)]
    struct State {
        stop: Option<StopCallback>,
        progress: Progress,
        progress_pending: bool,
    }

    /// Taking the callback is the single transition out of a live lease.
    pub(super) struct Lease {
        state: Mutex<State>,
        completion: Completion,
    }

    impl Lease {
        pub(super) fn new(stop: StopCallback) -> Self {
            Self {
                state: Mutex::new(State {
                    stop: Some(stop),
                    ..State::default()
                }),
                completion: Completion::default(),
            }
        }

        pub(super) fn is_live(&self) -> bool {
            self.state.lock().unwrap().stop.is_some()
        }

        pub(super) fn end(&self, success: bool) -> Option<StopCallback> {
            let mut state = self.state.lock().unwrap();
            let callback = state.stop.take()?;
            *self.completion.0.lock().unwrap() = Some(success);
            Some(callback)
        }

        pub(super) fn completion(&self) -> Completion {
            self.completion.clone()
        }

        pub(super) fn progress(&self) -> Progress {
            self.state.lock().unwrap().progress
        }

        pub(super) fn queue_progress(&self, completed: u64, total: Option<u64>) -> bool {
            let mut state = self.state.lock().unwrap();
            if state.stop.is_none() {
                return false;
            }
            state.progress = (completed, total);
            !std::mem::replace(&mut state.progress_pending, true)
        }

        pub(super) fn take_progress(&self) -> Option<Progress> {
            let mut state = self.state.lock().unwrap();
            state.progress_pending = false;
            state.stop.as_ref().map(|_| state.progress)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::BackgroundTransferStop;
        use std::sync::{Arc, Barrier};

        #[test]
        fn expiration_and_worker_completion_can_only_end_the_lease_once() {
            let lease = Arc::new(Lease::new(Arc::new(|_| {})));
            let barrier = Barrier::new(2);
            std::thread::scope(|scope| {
                let expiration = scope.spawn(|| {
                    barrier.wait();
                    lease
                        .end(false)
                        .map(|stop| stop(BackgroundTransferStop::SystemStopped))
                });
                barrier.wait();
                let completed = lease.end(true).is_some();
                assert_ne!(completed, expiration.join().unwrap().is_some());
                assert_eq!(lease.completion().outcome(), Some(completed));
            });
            assert!(!lease.is_live());
            assert!(lease.end(false).is_none());
        }

        #[test]
        fn a_late_scheduler_launch_keeps_only_the_real_outcome_after_worker_drop() {
            for success in [false, true] {
                let completion = {
                    let lease = Lease::new(Arc::new(|_| {}));
                    let completion = lease.completion();
                    assert_eq!(completion.outcome(), None);
                    assert!(lease.end(success).is_some());
                    assert!(lease.end(!success).is_none());
                    completion
                };
                assert_eq!(completion.outcome(), Some(success));
            }
        }

        #[test]
        fn progress_is_coalesced_and_ends_with_the_lease() {
            let lease = Lease::new(Arc::new(|_| {}));
            assert!(lease.queue_progress(1, None));
            assert!(!lease.queue_progress(2, Some(7)));
            assert_eq!(lease.take_progress(), Some((2, Some(7))));
            assert!(lease.queue_progress(3, Some(7)));
            drop(lease.end(false));
            assert!(!lease.queue_progress(4, Some(7)));
            assert_eq!(lease.take_progress(), None);
            assert_eq!(lease.progress(), (3, Some(7)));
        }
    }
}
