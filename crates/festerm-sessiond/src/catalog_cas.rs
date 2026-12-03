//! Exact, non-authorizing catalog preflight for a protected composition caller.
use super::*;

/// Opaque selected-profile comparison, including namespace, issuance and every
/// selected session/grant/binding/operation. It grants no authority.
#[derive(Clone)]
pub struct CatalogProfileSnapshot {
    root: PathBuf,
    logical: LogicalSessionId,
    consent: String,
    digest: Option<[u8; 32]>,
    enabled: Option<bool>,
    profile: Option<ProfileRecord>,
    session: Option<Record>,
    namespace: Option<(Option<OperationId>, Epoch)>,
    operations: [u8; 32],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogReconciliation {
    ConfirmedApplied,
    ConfirmedNotApplied,
    Changed,
}

impl fmt::Debug for CatalogProfileSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CatalogProfileSnapshot { .. }")
    }
}

impl CatalogProfileSnapshot {
    pub fn enabled(&self) -> Option<bool> {
        self.enabled
    }
    pub fn matches_identity(&self, logical: &LogicalSessionId, consent: &str) -> bool {
        &self.logical == logical && self.consent == consent
    }
    pub fn permits_registration(&self, enabled: bool) -> bool {
        self.session.as_ref().is_none_or(|session| {
            matches!(session.phase, Phase::Running | Phase::Absent)
                && (!enabled || !session.revoked)
        })
    }
}

fn digest(value: &impl Serialize) -> Result<[u8; 32], ControlError> {
    Ok(Sha256::digest(serde_json::to_vec(value).map_err(|_| ControlError::Storage)?).into())
}

fn operations_digest(state: &State, logical: &LogicalSessionId) -> Result<[u8; 32], ControlError> {
    digest(
        &state
            .operations
            .iter()
            .filter(|(_, operation)| &operation.logical == logical)
            .collect::<Vec<_>>(),
    )
}

fn state_digest(state: &State, logical: &LogicalSessionId) -> Result<[u8; 32], ControlError> {
    digest(&(
        &state.namespace,
        state.issuance_epoch,
        state.profiles.get(logical),
        state.sessions.get(logical),
        operations_digest(state, logical)?,
    ))
}

impl SessionControl {
    /// Noninitializing/nonreconciling preflight. Missing state stays missing.
    pub fn catalog_profile_snapshot(
        &self,
        logical: &LogicalSessionId,
        consent: &str,
    ) -> Result<CatalogProfileSnapshot, ControlError> {
        if !valid_profile_consent(consent) {
            return Err(ControlError::Invalid);
        }
        let tx = self.transaction_with_initialization(false)?;
        let (observed_digest, enabled) = match tx.as_ref() {
            None => (None, None),
            Some(tx) => {
                let profile = tx.state.profiles.get(logical);
                if profile.is_none() && tx.state.profiles.len() >= MAX_SESSIONS {
                    return Err(ControlError::Busy);
                }
                if profile.is_some_and(|profile| profile.consent != consent)
                    || profile.is_none() && tx.state.sessions.contains_key(logical)
                {
                    return Err(ControlError::Denied);
                }
                (
                    Some(state_digest(&tx.state, logical)?),
                    profile.map(|profile| profile.enabled),
                )
            }
        };
        Ok(CatalogProfileSnapshot {
            root: self.root.clone(),
            logical: logical.clone(),
            consent: consent.into(),
            digest: observed_digest,
            enabled,
            profile: tx
                .as_ref()
                .and_then(|tx| tx.state.profiles.get(logical).cloned()),
            session: tx
                .as_ref()
                .and_then(|tx| tx.state.sessions.get(logical).cloned()),
            namespace: tx
                .as_ref()
                .map(|tx| (tx.state.namespace.clone(), tx.state.issuance_epoch)),
            operations: match tx.as_ref() {
                Some(tx) => operations_digest(&tx.state, logical)?,
                None => digest(&Vec::<u8>::new())?,
            },
        })
    }

    /// Compare under the catalog lock BEFORE any grant/journal publication.
    /// The trusted caller must retain the current lifecycle/policy lease across
    /// preflight, conditional configuration commit and this one-shot operation.
    pub fn set_profile_if_current(
        &self,
        expected: &CatalogProfileSnapshot,
        name: &str,
        recipe: Recipe,
        enabled: bool,
    ) -> Result<Epoch, ControlError> {
        if self.root != expected.root {
            return Err(ControlError::Stale);
        }
        self.set_profile_checked(
            expected.logical.clone(),
            &expected.consent,
            name,
            recipe,
            enabled,
            None,
            || true,
            Transaction::save,
            expected.digest.is_none(),
            |state, initialized| match expected.digest {
                None if initialized => Ok(()),
                Some(digest)
                    if !initialized && state_digest(state, &expected.logical)? == digest =>
                {
                    Ok(())
                }
                _ => Err(ControlError::Stale),
            },
        )
    }

    /// Explicit read-only reconciliation. No initialization, save, native
    /// reconciliation, attachment or retry. Unrelated rows are never inspected
    /// as permission to apply the selected intent.
    pub fn reconcile_catalog_profile(
        &self,
        expected: &CatalogProfileSnapshot,
        name: &str,
        recipe: &Recipe,
        enabled: bool,
        known_no_effect: bool,
    ) -> Result<CatalogReconciliation, ControlError> {
        use CatalogReconciliation::*;
        if self.root != expected.root {
            return Err(ControlError::Stale);
        }
        let Some(tx) = self.transaction_with_initialization(false)? else {
            return Ok(if known_no_effect && expected.digest.is_none() {
                ConfirmedNotApplied
            } else {
                Changed
            });
        };
        let state = &tx.state;
        if known_no_effect
            && (expected.digest == Some(state_digest(state, &expected.logical)?)
                || expected.digest.is_none()
                    && !state.profiles.contains_key(&expected.logical)
                    && !state.sessions.contains_key(&expected.logical)
                    && !state
                        .operations
                        .values()
                        .any(|op| op.logical == expected.logical))
        {
            return Ok(
                if self.catalog_grant_matches(state.sessions.get(&expected.logical))? {
                    ConfirmedNotApplied
                } else {
                    Changed
                },
            );
        }
        if expected
            .namespace
            .as_ref()
            .is_some_and(|namespace| namespace != &(state.namespace.clone(), state.issuance_epoch))
            || expected.namespace.is_none() && state.issuance_epoch.get() != 1
            || operations_digest(state, &expected.logical)? != expected.operations
        {
            return Ok(Changed);
        }
        let unchanged = expected.profile.as_ref().is_some_and(|profile| {
            profile.name == name && profile.recipe == *recipe && profile.enabled == enabled
        });
        let revision = match expected.profile.as_ref() {
            Some(profile) if unchanged => profile.revision,
            Some(profile) => profile.revision.next().map_err(|_| ControlError::Storage)?,
            None => Epoch::new(1).map_err(|_| ControlError::Storage)?,
        };
        let desired = ProfileRecord {
            consent: expected.consent.clone(),
            revision,
            name: name.into(),
            recipe: recipe.clone(),
            enabled,
        };
        if digest(&state.profiles.get(&expected.logical))? != digest(&Some(&desired))? {
            return Ok(Changed);
        }
        match (&expected.session, state.sessions.get(&expected.logical)) {
            (None, None) => Ok(ConfirmedApplied),
            (Some(prior), Some(current)) => {
                let mut desired = prior.clone();
                desired.profile_revision = Some(revision);
                desired.profile_enabled = enabled;
                if prior.profile_enabled != enabled && !prior.artifacts_retired {
                    if current.epoch.get() < prior.epoch.get() {
                        return Ok(Changed);
                    }
                    desired.epoch = current.epoch;
                }
                if digest(&desired)? != digest(current)? {
                    return Ok(Changed);
                }
                Ok(if self.catalog_grant_matches(Some(current))? {
                    ConfirmedApplied
                } else {
                    Changed
                })
            }
            _ => Ok(Changed),
        }
    }

    fn catalog_grant_matches(&self, record: Option<&Record>) -> Result<bool, ControlError> {
        let Some(record) = record.filter(|record| !record.artifacts_retired) else {
            return Ok(true);
        };
        let guard = LeaseGuard::acquire(record.root(&self.root), record.generation)
            .map_err(storage_error)?;
        let lease = guard.read().map_err(storage_error)?;
        Ok(record.lease_matches(&lease)
            && same_grant(&lease.grant, &record.grant())
            && lease.remote_revoked == (record.revoked || !record.profile_enabled)
            && lease.publication_paused
                == (record.binding.is_some() && !record.revoked && !record.profile_enabled)
            && (record.profile_enabled || lease.pending.is_none()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn catalog_cas_reconciliation_checks_actual_selected_native_grant_without_repair() {
        let (_fixture, control, _owner, target) =
            super::super::end_confirmation_tests::observed_fixture();
        let consent = OperationId::new().to_string();
        let mut tx = control.transaction().unwrap();
        tx.state.profiles.insert(
            target.logical.clone(),
            ProfileRecord {
                consent: consent.clone(),
                revision: Epoch::new(1).unwrap(),
                name: "before".into(),
                recipe: Recipe::default(),
                enabled: true,
            },
        );
        tx.state
            .sessions
            .get_mut(&target.logical)
            .unwrap()
            .profile_revision = Some(Epoch::new(1).unwrap());
        tx.save().unwrap();
        drop(tx);
        let prior = control
            .catalog_profile_snapshot(&target.logical, &consent)
            .unwrap();
        control
            .set_profile_if_current(&prior, "after", Recipe::default(), false)
            .unwrap();
        let before = std::fs::read(control.root.join(STATE_FILE)).unwrap();
        assert_eq!(
            control
                .reconcile_catalog_profile(&prior, "after", &Recipe::default(), false, false)
                .unwrap(),
            CatalogReconciliation::ConfirmedApplied
        );
        let guard = LeaseGuard::acquire(&control.root, target.generation).unwrap();
        let mut lease = guard.read().unwrap();
        lease.grant.revision = Epoch::new(99).unwrap();
        guard.replace(&mut lease).unwrap();
        drop(guard);
        assert_eq!(
            control
                .reconcile_catalog_profile(&prior, "after", &Recipe::default(), false, false)
                .unwrap(),
            CatalogReconciliation::Changed
        );
        assert_eq!(
            std::fs::read(control.root.join(STATE_FILE)).unwrap(),
            before
        );
    }

    #[cfg(unix)]
    #[test]
    fn catalog_cas_merges_unrelated_session_operation_and_generation_counter() {
        let (_fixture, control, _owner, target) =
            super::super::end_confirmation_tests::observed_fixture();
        let consent = OperationId::new().to_string();
        let mut tx = control.transaction().unwrap();
        tx.state.profiles.insert(
            target.logical.clone(),
            ProfileRecord {
                consent: consent.clone(),
                revision: Epoch::new(1).unwrap(),
                name: "before".into(),
                recipe: Recipe::default(),
                enabled: true,
            },
        );
        tx.state
            .sessions
            .get_mut(&target.logical)
            .unwrap()
            .profile_revision = Some(Epoch::new(1).unwrap());
        tx.save().unwrap();
        drop(tx);
        let prior = control
            .catalog_profile_snapshot(&target.logical, &consent)
            .unwrap();
        let other = LogicalSessionId::new();
        let operation = OperationId::new();
        let mut tx = control.transaction().unwrap();
        let mut record = tx.state.sessions[&target.logical].clone();
        record.logical = other.clone();
        record.name = native_slot(1);
        record.generation = GenerationId::new(2).unwrap();
        record.profile_revision = None;
        tx.state.last_generation = 2;
        tx.state.operations.insert(
            operation.clone(),
            Operation {
                owner: record.owner.clone(),
                logical: other.clone(),
                intent: "0".repeat(64),
                generation: record.generation,
                created: true,
                recreated: false,
            },
        );
        tx.state.sessions.insert(other.clone(), record);
        tx.save().unwrap();
        drop(tx);
        control
            .set_profile_if_current(&prior, "after", Recipe::default(), true)
            .unwrap();
        let tx = control
            .transaction_with_initialization(false)
            .unwrap()
            .unwrap();
        assert_eq!(tx.state.last_generation, 2);
        assert_eq!(tx.state.sessions[&other].generation.get(), 2);
        assert!(tx.state.operations.contains_key(&operation));
        assert_eq!(tx.state.profiles[&target.logical].name, "after");
    }

    #[test]
    fn catalog_cas_reconciliation_distinguishes_applied_not_applied_and_changed_without_writes() {
        let fixture = storage::private_test_directory();
        let root = fixture.path().join("catalog");
        let control = SessionControl::retained_namespace(&root).unwrap();
        let logical = LogicalSessionId::new();
        let consent = OperationId::new().to_string();
        let absent = control
            .catalog_profile_snapshot(&logical, &consent)
            .unwrap();
        assert_eq!(
            control
                .reconcile_catalog_profile(&absent, "desired", &Recipe::default(), true, true)
                .unwrap(),
            CatalogReconciliation::ConfirmedNotApplied
        );
        assert_eq!(
            control
                .reconcile_catalog_profile(&absent, "desired", &Recipe::default(), true, false)
                .unwrap(),
            CatalogReconciliation::Changed
        );
        assert!(!root.exists());
        let control = SessionControl::existing_only(&root).unwrap();
        control
            .set_profile_if_current(&absent, "desired", Recipe::default(), true)
            .unwrap();
        let before = std::fs::read(root.join(STATE_FILE)).unwrap();
        assert_eq!(
            control
                .reconcile_catalog_profile(&absent, "desired", &Recipe::default(), true, false)
                .unwrap(),
            CatalogReconciliation::ConfirmedApplied
        );
        assert_eq!(std::fs::read(root.join(STATE_FILE)).unwrap(), before);
        let prior = control
            .catalog_profile_snapshot(&logical, &consent)
            .unwrap();
        assert_eq!(
            control
                .reconcile_catalog_profile(&prior, "different", &Recipe::default(), false, true)
                .unwrap(),
            CatalogReconciliation::ConfirmedNotApplied
        );
        assert_eq!(
            control
                .reconcile_catalog_profile(&prior, "different", &Recipe::default(), false, false)
                .unwrap(),
            CatalogReconciliation::Changed
        );
        control
            .set_profile(logical, &consent, "third", Recipe::default(), true)
            .unwrap();
        let changed = std::fs::read(root.join(STATE_FILE)).unwrap();
        assert_eq!(
            control
                .reconcile_catalog_profile(&prior, "different", &Recipe::default(), false, true)
                .unwrap(),
            CatalogReconciliation::Changed
        );
        assert_eq!(std::fs::read(root.join(STATE_FILE)).unwrap(), changed);
    }

    #[test]
    fn catalog_cas_selected_generation_and_revocation_change_refuse_before_native_effects() {
        for revoke in [false, true] {
            let fixture = storage::private_test_directory();
            let control = SessionControl::existing_only(fixture.path()).unwrap();
            let logical = LogicalSessionId::new();
            let consent = OperationId::new().to_string();
            control
                .set_profile(
                    logical.clone(),
                    &consent,
                    "selected",
                    Recipe::default(),
                    true,
                )
                .unwrap();
            let mut tx = control.transaction().unwrap();
            tx.state.last_generation = 1;
            tx.state.sessions.insert(
                logical.clone(),
                Record {
                    owner: PrincipalId::new(),
                    logical: logical.clone(),
                    display_name: "controlled".into(),
                    recipe: Recipe::default(),
                    effective_recipe: Recipe::default(),
                    lifetime: Lifetime::Persistent {},
                    epoch: Epoch::new(1).unwrap(),
                    revoked: false,
                    name: native_slot(0),
                    launch: OperationId::new(),
                    generation: GenerationId::new(1).unwrap(),
                    fingerprint: "0".repeat(64),
                    phase: Phase::Absent,
                    identity: Some(Identity {
                        pid: 1,
                        endpoint: "never-contacted".into(),
                    }),
                    artifacts_retired: false,
                    binding: None,
                    profile_revision: Some(Epoch::new(1).unwrap()),
                    profile_enabled: true,
                },
            );
            tx.save().unwrap();
            drop(tx);
            let snapshot = control
                .catalog_profile_snapshot(&logical, &consent)
                .unwrap();
            let mut tx = control.transaction().unwrap();
            if revoke {
                tx.state.sessions.get_mut(&logical).unwrap().revoked = true;
            } else {
                tx.state.last_generation = 2;
                tx.state.sessions.get_mut(&logical).unwrap().generation =
                    GenerationId::new(2).unwrap();
            }
            tx.save().unwrap();
            drop(tx);
            let before = std::fs::read(fixture.path().join(STATE_FILE)).unwrap();
            assert_eq!(
                control.set_profile_if_current(&snapshot, "new", Recipe::default(), false),
                Err(ControlError::Stale)
            );
            assert_eq!(
                std::fs::read(fixture.path().join(STATE_FILE)).unwrap(),
                before
            );
            assert!(
                !fixture.path().join("host-daemon-1.lock").exists(),
                "CAS refusal must not touch native grant files"
            );
        }
    }

    #[test]
    fn catalog_cas_absence_is_read_only_and_never_substitutes_a_new_namespace() {
        let fixture = storage::private_test_directory();
        let root = fixture.path().join("catalog");
        let control = SessionControl::retained_namespace(&root).unwrap();
        let logical = LogicalSessionId::new();
        let consent = OperationId::new().to_string();
        let snapshot = control
            .catalog_profile_snapshot(&logical, &consent)
            .unwrap();
        assert!(!root.exists());
        let control = SessionControl::existing_only(&root).unwrap();
        control
            .set_profile(
                LogicalSessionId::new(),
                &OperationId::new().to_string(),
                "other",
                Recipe::default(),
                false,
            )
            .unwrap();
        let before = std::fs::read(root.join(STATE_FILE)).unwrap();
        assert_eq!(
            control.set_profile_if_current(&snapshot, "selected", Recipe::default(), true),
            Err(ControlError::Stale)
        );
        assert_eq!(std::fs::read(root.join(STATE_FILE)).unwrap(), before);
    }

    #[test]
    fn catalog_cas_preserves_unrelated_rows_and_refuses_exact_target_changes() {
        for selected in [false, true] {
            let fixture = storage::private_test_directory();
            let control = SessionControl::existing_only(fixture.path()).unwrap();
            let logical = LogicalSessionId::new();
            let consent = OperationId::new().to_string();
            control
                .set_profile(logical.clone(), &consent, "before", Recipe::default(), true)
                .unwrap();
            let snapshot = control
                .catalog_profile_snapshot(&logical, &consent)
                .unwrap();
            let changed = if selected {
                logical.clone()
            } else {
                LogicalSessionId::new()
            };
            let changed_consent = if selected {
                consent.clone()
            } else {
                OperationId::new().to_string()
            };
            control
                .set_profile(
                    changed.clone(),
                    &changed_consent,
                    "changed",
                    Recipe::default(),
                    false,
                )
                .unwrap();
            let before = std::fs::read(fixture.path().join(STATE_FILE)).unwrap();
            let result =
                control.set_profile_if_current(&snapshot, "after", Recipe::default(), false);
            if selected {
                assert_eq!(result, Err(ControlError::Stale));
                assert_eq!(
                    std::fs::read(fixture.path().join(STATE_FILE)).unwrap(),
                    before
                );
            } else {
                assert!(result.is_ok());
                assert!(
                    !control
                        .profile_status(&changed, &changed_consent)
                        .unwrap()
                        .unwrap()
                        .1
                );
            }
        }
    }

    #[test]
    fn catalog_cas_known_snapshot_commits_once_and_old_snapshot_never_replays() {
        let fixture = storage::private_test_directory();
        let root = fixture.path().join("catalog");
        let control = SessionControl::retained_namespace(&root).unwrap();
        let logical = LogicalSessionId::new();
        let consent = OperationId::new().to_string();
        let snapshot = control
            .catalog_profile_snapshot(&logical, &consent)
            .unwrap();
        let control = SessionControl::existing_only(&root).unwrap();
        assert_eq!(
            control.set_profile_if_current(&snapshot, "selected", Recipe::default(), true),
            Epoch::new(1).map_err(|_| ControlError::Invalid)
        );
        assert_eq!(
            control.set_profile_if_current(&snapshot, "selected", Recipe::default(), true),
            Err(ControlError::Stale)
        );
        assert!(control
            .catalog_profile_snapshot(&logical, &OperationId::new().to_string())
            .is_err());
    }
}
