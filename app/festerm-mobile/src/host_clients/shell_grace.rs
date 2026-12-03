//! One finite inactivity episode for exact, already-adopted HOST shells.
use super::*;
use std::{
    sync::atomic::{AtomicBool, AtomicU8},
    time::{Duration, Instant},
};

const LIVE: u8 = 0;
const RETURNED: u8 = 1;
const STOPPED: u8 = 2;

/// Only process-local ordinals and finite transition facts survive the episode.
/// This contains no session, account guard, native task or terminal content.
pub(super) struct Observation {
    id: u64,
    started: Instant,
    budget_ms: u64,
    members: [u64; festerm_host_protocol::MAX_CLIENTS],
    member_count: usize,
    admission: AtomicU8,
    end: AtomicU64,
    resumed: AtomicU64,
}

#[derive(Clone, Copy)]
#[repr(u8)]
enum End {
    LocalDeadline = 1,
    OsExpiration,
    ProtectedDataLoss,
    AdmissionRefused,
    PrivacyCut,
    PolicyTightened,
    MembersRetired,
    Returned,
    Dropped,
}

impl Observation {
    fn new(started: Instant, budget: Duration, sessions: &[Arc<HostSession>]) -> Arc<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut members = [0; festerm_host_protocol::MAX_CLIENTS];
        for (slot, session) in members.iter_mut().zip(sessions) {
            *slot = session.id().get();
        }
        Arc::new(Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            started,
            budget_ms: budget.min(Duration::from_secs(30)).as_millis() as u64,
            members,
            member_count: sessions.len(),
            admission: AtomicU8::new(0),
            end: AtomicU64::new(0),
            resumed: AtomicU64::new(0),
        })
    }

    fn ended(&self, reason: End) {
        let elapsed = self.started.elapsed().as_millis().min(u128::from(u32::MAX)) as u64;
        // One atomic publishes the first coherent reason/time without a UI frame.
        let _ = self.end.compare_exchange(
            0,
            (elapsed << 8) | reason as u64,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    fn summary(&self) -> String {
        let admission = match self.admission.load(Ordering::Acquire) {
            0 => "not_requested",
            1 => "requested",
            2 => "granted",
            10 => "main_thread",
            11 => "app_state",
            12 => "protected_data",
            13 => "identifiers_exhausted",
            14 => "deadline",
            15 => "schedule",
            16 => "os_refused",
            17 => "expired_during_admission",
            18 => "unsupported",
            19 => "policy_zero",
            20 => "no_established_attachment",
            _ => "unknown",
        };
        let end = self.end.load(Ordering::Acquire);
        let reason = match end as u8 {
            0 => "live",
            1 => "local_deadline",
            2 => "os_expiration",
            3 => "protected_data_loss",
            4 => "admission_refused",
            5 => "privacy_cut",
            6 => "policy_tightened",
            7 => "members_retired",
            8 => "returned",
            9 => "dropped",
            _ => "unknown",
        };
        let members: Vec<_> = self
            .members
            .iter()
            .copied()
            .take(self.member_count)
            .collect();
        format!("episode={} budget_ms={} admission={admission} end={reason} elapsed_ms={} attachments={members:?} resumed_mask={} omitted={}", self.id, self.budget_ms, end >> 8, self.resumed.load(Ordering::Acquire), self.member_count.saturating_sub(self.members.len()))
    }
}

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
    pub(super) observation: Arc<Observation>,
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
        let started = Instant::now();
        let deadline = started + budget.min(Duration::from_secs(30));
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
        let observation = Observation::new(started, budget, &sessions);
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
            observation,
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
            self.stop_with_reason(End::LocalDeadline);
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
        self.observation.admission.store(1, Ordering::Release);
        let task = festerm_ios_window::ShellBackgroundTask::start_until(
            self.deadline,
            Arc::new(move |reason| {
                if let Some(owner) = weak.upgrade() {
                    owner.native_stopped(reason);
                }
            }),
        );
        match task {
            Ok(task) => {
                self.observation.admission.store(2, Ordering::Release);
                let mut slot = self.native.lock().unwrap_or_else(|e| e.into_inner());
                if self.state.load(Ordering::Acquire) == LIVE {
                    *slot = Some(task);
                }
                // A synchronous expiry/lock or foreground return retires a late grant.
            }
            Err(error) => {
                use festerm_ios_window::ShellBackgroundFailure as Failure;
                let code = match error {
                    Failure::MainThread => 10,
                    Failure::AppState => 11,
                    Failure::ProtectedData => 12,
                    Failure::IdentifiersExhausted => 13,
                    Failure::Deadline => 14,
                    Failure::Schedule => 15,
                    Failure::OsRefused => 16,
                    Failure::ExpiredDuringAdmission => 17,
                    Failure::Unsupported => 18,
                };
                self.observation.admission.store(code, Ordering::Release);
                self.stop_with_reason(End::AdmissionRefused);
            }
        }
    }

    pub(super) fn native_stopped(&self, reason: festerm_ios_window::ShellBackgroundStop) {
        use festerm_ios_window::ShellBackgroundStop;
        self.stop_with_reason(match reason {
            ShellBackgroundStop::LocalDeadline => End::LocalDeadline,
            ShellBackgroundStop::OsExpiration => End::OsExpiration,
            ShellBackgroundStop::ProtectedDataLoss => End::ProtectedDataLoss,
        });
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
            self.observation.ended(End::MembersRetired);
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
        self.stop_with_reason(End::PrivacyCut);
    }

    fn stop_with_reason(&self, reason: End) {
        if self
            .state
            .compare_exchange(LIVE, STOPPED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            self.observation.ended(reason);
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
            self.observation.ended(End::Returned);
            self.finish_native();
            // Refresh validates the original worker/account guard. No replacement
            // session or input replay is possible through this exact Arc.
            for (index, member) in self.sessions.iter().enumerate() {
                if member.retained.swap(false, Ordering::AcqRel) {
                    if member.session.resume_from_background() {
                        if index < self.observation.members.len() {
                            self.observation
                                .resumed
                                .fetch_or(1 << index, Ordering::AcqRel);
                        }
                    } else {
                        member.session.cancel();
                    }
                }
            }
        }
    }
}

impl Drop for Episode {
    fn drop(&mut self) {
        self.stop_with_reason(End::Dropped);
    }
}

impl Privacy {
    pub(super) fn observe_shell_episode(
        &self,
        owners: &mut Owners,
        episode: Option<&Arc<Episode>>,
    ) {
        let observation = episode
            .map(|episode| episode.observation.clone())
            .unwrap_or_else(|| {
                let budget = Duration::from_millis(self.shell_grace_millis.load(Ordering::Acquire));
                let observation = Observation::new(Instant::now(), budget, &[]);
                observation
                    .admission
                    .store(if budget.is_zero() { 19 } else { 20 }, Ordering::Release);
                observation.ended(End::AdmissionRefused);
                observation
            });
        owners.grace_observations.rotate_right(1);
        owners.grace_observations[0] = Some(observation);
    }

    /// Formatting happens only on foreground observation, never a native/session callback.
    pub(crate) fn shell_grace_diagnostics(&self) -> Vec<(String, String)> {
        let observations = self
            .owners
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .grace_observations
            .clone();
        let mut rows = vec![(
            "Shell grace policy".into(),
            format!(
                "budget_ms={}",
                self.shell_grace_millis.load(Ordering::Acquire)
            ),
        )];
        for (index, observation) in observations.into_iter().enumerate() {
            if let Some(observation) = observation {
                rows.push((
                    format!(
                        "Shell grace {}",
                        if index == 0 { "latest" } else { "previous" }
                    ),
                    observation.summary(),
                ));
            }
        }
        rows
    }

    pub(crate) fn set_shell_grace_budget(&self, policy: Option<Duration>) {
        let millis = policy
            .unwrap_or(Duration::from_secs(30))
            .min(Duration::from_secs(30))
            .as_millis() as u64;
        let previous = self.shell_grace_millis.swap(millis, Ordering::AcqRel);
        if millis < previous {
            let mut owners = self.owners.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(grace) = owners.grace.take() {
                grace.stop_with_reason(End::PolicyTightened);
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

#[cfg(test)]
mod diagnostic_tests {
    use super::*;

    #[test]
    fn shell_grace_diagnostics_keep_first_timed_cause_and_bound_history() {
        let privacy = Privacy::default();
        privacy.set_shell_grace_budget(None);
        let old = Observation::new(
            Instant::now() - Duration::from_millis(10),
            Duration::from_secs(90),
            &[],
        );
        old.ended(End::OsExpiration);
        let first = old.summary();
        old.ended(End::LocalDeadline);
        assert_eq!(
            old.summary(),
            first,
            "a later deadline cannot relabel OS expiry"
        );
        assert!(first.contains("budget_ms=30000") && first.contains("end=os_expiration"));
        {
            let mut owners = privacy.owners.lock().unwrap();
            owners.grace_observations[0] = Some(old.clone());
            for _ in 0..3 {
                privacy.observe_shell_episode(&mut owners, None);
            }
            assert_eq!(owners.grace_observations.iter().flatten().count(), 2);
        }
        let current = privacy.shell_grace_diagnostics();
        old.ended(End::Dropped);
        assert_eq!(
            privacy.shell_grace_diagnostics(),
            current,
            "old owner cannot alter replacement facts"
        );
        assert_eq!(current.len(), 3);
        assert!(current.iter().all(|(_, value)| value.len() < 400));
        assert!(current
            .iter()
            .any(|(_, value)| value.contains("no_established_attachment")));
    }

    #[test]
    fn shell_grace_diagnostic_stop_race_publishes_one_coherent_reason_and_time() {
        let observed = Observation::new(
            Instant::now() - Duration::from_millis(10),
            Duration::from_secs(30),
            &[],
        );
        std::thread::scope(|scope| {
            scope.spawn(|| observed.ended(End::ProtectedDataLoss));
            observed.ended(End::LocalDeadline);
        });
        let fact = observed.end.load(Ordering::Acquire);
        assert!([End::ProtectedDataLoss as u8, End::LocalDeadline as u8].contains(&(fact as u8)));
        assert!(fact >> 8 >= 10);
        observed.ended(End::OsExpiration);
        assert_eq!(observed.end.load(Ordering::Acquire), fact);
    }
}
