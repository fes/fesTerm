//! Lifetime of one established Files transport. Parking never admits a request.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

const MAX_IDLE: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Phase {
    Active,
    Parked(Instant),
    Checking(Instant),
    Closed,
}

struct State {
    phase: Phase,
    grace: Duration,
    pending: usize,
}

pub(in crate::host_files) struct Work(Arc<Idle>);

impl Drop for Work {
    fn drop(&mut self) {
        self.0.state.lock().unwrap().pending -= 1;
    }
}

pub(crate) struct Idle {
    cancel: Arc<CancellationToken>,
    state: Mutex<State>,
    changed: Notify,
}

impl Idle {
    #[cfg(any(unix, test))]
    pub(crate) fn new() -> Self {
        Self {
            cancel: Arc::new(CancellationToken::new()),
            state: Mutex::new(State {
                phase: Phase::Active,
                grace: Duration::ZERO,
                pending: 0,
            }),
            changed: Notify::new(),
        }
    }

    pub(crate) fn token(&self) -> Arc<CancellationToken> {
        self.cancel.clone()
    }

    pub(crate) fn arm(&self, grace: Option<Duration>) {
        let mut state = self.state.lock().unwrap();
        if state.phase == Phase::Active {
            state.grace = grace.unwrap_or(MAX_IDLE).min(MAX_IDLE);
        }
    }

    pub(crate) fn disarm(&self) {
        self.arm(Some(Duration::ZERO));
    }

    pub(crate) fn inactive(&self) {
        let mut state = self.state.lock().unwrap();
        match state.phase {
            Phase::Active if state.pending == 0 && !state.grace.is_zero() => {
                state.phase = Phase::Parked(Instant::now() + state.grace);
                state.grace = Duration::ZERO;
                self.changed.notify_one();
            }
            Phase::Parked(_) => {}
            _ => self.close(&mut state),
        }
    }

    pub(crate) fn retire(&self) {
        self.close(&mut self.state.lock().unwrap());
    }

    fn close(&self, state: &mut State) {
        state.phase = Phase::Closed;
        self.cancel.cancel();
        self.changed.notify_one();
    }

    pub(super) fn phase(&self) -> Phase {
        let mut state = self.state.lock().unwrap();
        if self.cancel.is_cancelled()
            || matches!(state.phase, Phase::Parked(until) | Phase::Checking(until) if Instant::now() >= until)
        {
            self.close(&mut state);
        }
        state.phase
    }

    pub(crate) fn waiting(&self) -> bool {
        matches!(self.phase(), Phase::Parked(_) | Phase::Checking(_))
    }

    #[cfg(any(unix, test))]
    pub(crate) fn parked(&self) -> bool {
        matches!(self.phase(), Phase::Parked(_))
    }

    #[cfg(any(unix, test))]
    pub(crate) fn validate_on_return(&self) {
        let mut state = self.state.lock().unwrap();
        if let Phase::Parked(until) = state.phase {
            if self.cancel.is_cancelled() || Instant::now() >= until {
                self.close(&mut state);
            } else {
                state.phase = Phase::Checking(until);
                self.changed.notify_one();
            }
        }
    }

    pub(super) fn validation_finished(&self, valid: bool) {
        let mut state = self.state.lock().unwrap();
        if valid
            && !self.cancel.is_cancelled()
            && matches!(state.phase, Phase::Checking(until) if Instant::now() < until)
        {
            state.phase = Phase::Active;
        } else {
            self.close(&mut state);
        }
    }

    pub(super) async fn changed(&self) {
        self.changed.notified().await;
    }

    pub(super) fn admit(self: &Arc<Self>) -> Option<Work> {
        let mut state = self.state.lock().unwrap();
        if state.phase != Phase::Active || self.cancel.is_cancelled() {
            return None;
        }
        state.pending += 1;
        Some(Work(self.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_view_requires_validation_and_duplicate_inactive_does_not_extend_grace() {
        let idle = Arc::new(Idle::new());
        idle.arm(None);
        let before = Instant::now();
        idle.inactive();
        let Phase::Parked(until) = idle.phase() else {
            panic!("idle view did not park");
        };
        assert!(until >= before + MAX_IDLE);
        assert!(until <= Instant::now() + MAX_IDLE);
        idle.inactive();
        assert_eq!(idle.phase(), Phase::Parked(until));
        assert!(idle.admit().is_none());
        assert!(!idle.token().is_cancelled());

        idle.validate_on_return();
        assert_eq!(idle.phase(), Phase::Checking(until));
        assert!(idle.admit().is_none());
        idle.validation_finished(true);
        assert!(idle.admit().is_some());
    }

    #[test]
    fn idle_view_never_parks_busy_unarmed_or_immediate_lock_and_cannot_revive_after_lock() {
        let busy = Arc::new(Idle::new());
        busy.arm(None);
        let queued = busy.admit().unwrap();
        busy.inactive();
        drop(queued);
        assert!(busy.token().is_cancelled());
        assert!(busy.admit().is_none());

        for immediate in [false, true] {
            let idle = Idle::new();
            if immediate {
                idle.arm(Some(Duration::ZERO));
            }
            idle.inactive();
            assert!(idle.token().is_cancelled());
        }

        let locked = Arc::new(Idle::new());
        locked.arm(Some(Duration::from_secs(1)));
        locked.inactive();
        let Phase::Parked(until) = locked.phase() else {
            panic!("short grace did not park");
        };
        assert!(until <= Instant::now() + Duration::from_secs(1));
        locked.validate_on_return();
        locked.retire();
        locked.validation_finished(true);
        assert!(locked.token().is_cancelled());
        assert!(locked.admit().is_none());
    }

    #[test]
    fn idle_view_retires_after_deadline_or_failed_ping() {
        let expired = Idle::new();
        expired.state.lock().unwrap().phase = Phase::Parked(Instant::now());
        expired.validate_on_return();
        assert!(expired.token().is_cancelled());

        let failed = Idle::new();
        failed.arm(None);
        failed.inactive();
        failed.validate_on_return();
        failed.validation_finished(false);
        assert!(failed.token().is_cancelled());
    }
}
