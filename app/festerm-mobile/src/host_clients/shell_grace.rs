//! One finite inactivity episode for exact, already-adopted HOST shells.
use super::*;
use std::{
    sync::atomic::{AtomicBool, AtomicU8},
    time::{Duration, Instant},
};

const LIVE: u8 = 0;
const RETURNED: u8 = 1;
const STOPPED: u8 = 2;

struct Member {
    session: Arc<HostSession>,
    retained: AtomicBool,
}

pub(super) struct Episode {
    state: AtomicU8,
    deadline: Instant,
    sessions: Vec<Member>,
    lifetimes: Vec<Arc<CancellationToken>>,
    native: Mutex<Option<festerm_ios_window::ShellBackgroundTask>>,
}

impl Episode {
    pub(super) fn prepare(
        sessions: &[Weak<HostSession>],
        lifetimes: &[(Weak<HostSession>, Weak<CancellationToken>)],
        budget: Duration,
    ) -> Option<Arc<Self>> {
        if budget.is_zero() {
            return None;
        }
        let deadline = Instant::now() + budget.min(Duration::from_secs(30));
        let sessions: Vec<_> = sessions
            .iter()
            .filter_map(Weak::upgrade)
            .filter(|session| session.pause_for_background())
            .collect();
        if sessions.is_empty() {
            return None;
        }
        let lifetimes = lifetimes
            .iter()
            .filter_map(|(owner, token)| {
                let owner = owner.upgrade()?;
                sessions
                    .iter()
                    .any(|session| Arc::ptr_eq(session, &owner))
                    .then(|| token.upgrade())
                    .flatten()
            })
            .collect();
        let episode = Arc::new(Self {
            state: AtomicU8::new(LIVE),
            deadline,
            sessions: sessions
                .into_iter()
                .map(|session| Member {
                    session,
                    retained: AtomicBool::new(true),
                })
                .collect(),
            lifetimes,
            native: Mutex::new(None),
        });
        for member in &episode.sessions {
            let owner = Arc::downgrade(&episode);
            let id = member.session.id();
            member.session.on_background_retired(Arc::new(move || {
                if let Some(owner) = owner.upgrade() {
                    owner.retire(id);
                }
            }));
        }
        Some(episode)
    }

    pub(super) fn live(&self) -> bool {
        if Instant::now() >= self.deadline {
            self.stop();
        }
        self.state.load(Ordering::Acquire) == LIVE
    }

    pub(super) fn retains_session(&self, session: &Arc<HostSession>) -> bool {
        self.live()
            && self.sessions.iter().any(|current| {
                current.retained.load(Ordering::Acquire) && Arc::ptr_eq(&current.session, session)
            })
    }

    pub(super) fn retains_token(&self, token: &Arc<CancellationToken>) -> bool {
        self.live()
            && self
                .lifetimes
                .iter()
                .any(|current| Arc::ptr_eq(current, token))
    }

    pub(super) fn start_native(self: &Arc<Self>) {
        if !self.live() {
            return;
        }
        let weak = Arc::downgrade(self);
        let task = festerm_ios_window::ShellBackgroundTask::start_until(
            self.deadline,
            Arc::new(move || {
                if let Some(owner) = weak.upgrade() {
                    owner.stop();
                }
            }),
        );
        match task {
            Ok(task) => {
                let mut slot = self.native.lock().unwrap_or_else(|e| e.into_inner());
                if self.state.load(Ordering::Acquire) == LIVE {
                    *slot = Some(task);
                }
                // A synchronous expiry/lock or foreground return retires a late grant.
            }
            Err(_) => self.stop(),
        }
    }

    fn retire(&self, id: festerm_session::SessionId) {
        for member in &self.sessions {
            if member.session.id() == id {
                member.retained.store(false, Ordering::Release);
            }
        }
        if self
            .sessions
            .iter()
            .all(|member| !member.retained.load(Ordering::Acquire))
            && self
                .state
                .compare_exchange(LIVE, RETURNED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            // Close/detach may still be settling; release runtime without
            // cancelling the operation or its original account guard.
            self.finish_native();
        }
    }

    fn finish_native(&self) {
        let task = self.native.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(task) = task {
            task.finish();
        }
    }

    pub(super) fn stop(&self) {
        if self
            .state
            .compare_exchange(LIVE, STOPPED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            for member in &self.sessions {
                if member.retained.swap(false, Ordering::AcqRel) {
                    member.session.cancel();
                }
            }
            for token in &self.lifetimes {
                token.cancel();
            }
            self.finish_native();
        }
    }

    fn resume(&self) {
        if !self.live() {
            return;
        }
        if self
            .state
            .compare_exchange(LIVE, RETURNED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            self.finish_native();
            // Refresh validates the original worker/account guard. No replacement
            // session or input replay is possible through this exact Arc.
            for member in &self.sessions {
                if member.retained.swap(false, Ordering::AcqRel)
                    && !member.session.resume_from_background()
                {
                    member.session.cancel();
                }
            }
        }
    }
}

impl Drop for Episode {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Privacy {
    pub(crate) fn set_shell_grace_budget(&self, policy: Option<Duration>) {
        let millis = policy
            .unwrap_or(Duration::from_secs(30))
            .min(Duration::from_secs(30))
            .as_millis() as u64;
        let previous = self.shell_grace_millis.swap(millis, Ordering::AcqRel);
        if millis < previous {
            let mut owners = self.owners.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(grace) = owners.grace.take() {
                grace.stop();
            }
        }
    }

    pub(super) fn shell_lifetime(
        &self,
        session: &Arc<HostSession>,
        token: Option<&Arc<CancellationToken>>,
    ) {
        if let Some(token) = token {
            let mut owners = self.owners.lock().unwrap_or_else(|e| e.into_inner());
            owners
                .shell_lifetimes
                .push((Arc::downgrade(session), Arc::downgrade(token)));
        }
    }

    pub(crate) fn retains_shell(&self, session: &Arc<HostSession>) -> bool {
        let owners = self.owners.lock().unwrap_or_else(|e| e.into_inner());
        owners
            .grace
            .as_ref()
            .is_some_and(|episode| episode.retains_session(session))
    }

    pub(super) fn resume_shell_grace(&self) {
        let mut owners = self.owners.lock().unwrap_or_else(|e| e.into_inner());
        owners.inactive = false;
        if let Some(grace) = owners.grace.take() {
            grace.resume();
        }
    }
}
