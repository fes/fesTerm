//! Explicit private local generation sharing into the current Desktop host.
//! Consent and recovery use the existing protected SessionControl records.
use crate::{
    enrollment::{OwnerEnrollment, PrivateSessionPolicy},
    lifecycle::{Origin, Phase, Snapshot, Store},
};
use festerm_host_protocol::{Epoch, LogicalSessionId, OperationId};
use festerm_sessiond::{
    host_control::{ControlError, SessionControl},
    native_binding::{self, Binding, Receipt, SourceAuthority},
    private_storage as storage, LocalSessionTarget,
};
use std::{
    io,
    path::Path,
    time::{Duration, Instant},
};

const EXPORT_CONTENTION: Duration = Duration::from_secs(1);

#[derive(Clone, Debug)]
pub struct Consent {
    pub expected: Snapshot,
    pub owner_revision: Epoch,
    pub operation: OperationId,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Unsupported,
    Denied,
    Busy,
    Stale,
    Invalid,
    Conflict,
    Revoked,
    Unknown,
    OutcomeUncertain,
    /// Cancellation can follow partial publication. Look up/release the original operation.
    Cancelled,
}

/// Content-free diagnostic boundaries, never source paths or native error text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExportStage {
    Lookup,
    ProfileStatus,
    CurrentAdmission,
    Publication,
    BindingPreparation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExportFailure {
    pub stage: ExportStage,
    pub error: Error,
    pub may_have_effect: bool,
}

impl From<ControlError> for Error {
    fn from(error: ControlError) -> Self {
        match error {
            ControlError::Busy => Self::Busy,
            ControlError::Stale => Self::Stale,
            ControlError::Revoked => Self::Revoked,
            ControlError::Invalid => Self::Invalid,
            ControlError::RecipeConflict
            | ControlError::OperationConflict
            | ControlError::AlreadyExists => Self::Conflict,
            ControlError::CommittedButNotPublished => Self::OutcomeUncertain,
            ControlError::Cancelled => Self::Cancelled,
            ControlError::Unknown | ControlError::Storage | ControlError::Ended => Self::Unknown,
            ControlError::Denied => Self::Denied,
        }
    }
}

fn authority_error(error: io::Error) -> Error {
    if error.kind() == io::ErrorKind::WouldBlock {
        Error::Busy
    } else {
        Error::Denied
    }
}

fn native_error(error: io::Error) -> Error {
    match error.kind() {
        io::ErrorKind::WouldBlock => Error::Busy,
        io::ErrorKind::Unsupported => Error::Unsupported,
        _ => Error::Unknown,
    }
}

fn control_error(error: Error) -> ControlError {
    match error {
        Error::Busy => ControlError::Busy,
        Error::Stale => ControlError::Stale,
        Error::Cancelled => ControlError::Cancelled,
        Error::Revoked => ControlError::Revoked,
        Error::Invalid => ControlError::Invalid,
        Error::Conflict => ControlError::OperationConflict,
        Error::OutcomeUncertain => ControlError::CommittedButNotPublished,
        Error::Unknown | Error::Unsupported => ControlError::Unknown,
        Error::Denied => ControlError::Denied,
    }
}

pub struct Sharing<'a> {
    owners: OwnerEnrollment<'a>,
    sessions: SessionControl,
    root: std::path::PathBuf,
}

impl<'a> Sharing<'a> {
    /// Existing NativeVault/Desktop authority only; never setup or enrollment.
    pub fn current(store: &'a Store, state: &Path) -> Result<Self, Error> {
        Self::open(
            store,
            state,
            store.owner_enrollment().map_err(authority_error)?,
        )
    }

    pub(crate) fn open(
        store: &'a Store,
        state: &Path,
        owners: OwnerEnrollment<'a>,
    ) -> Result<Self, Error> {
        let selected = storage::private_directory(state, false).map_err(authority_error)?;
        store
            .with_locked(|directory, _| {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt;
                    let actual = directory.metadata()?;
                    let proposed = selected.metadata()?;
                    if (actual.dev(), actual.ino()) != (proposed.dev(), proposed.ino()) {
                        return Err(io::Error::other("sharing.foreign_state"));
                    }
                }
                #[cfg(windows)]
                if !festerm_windows_security::same_file_identity(directory, &selected)? {
                    return Err(io::Error::other("sharing.foreign_state"));
                }
                Ok(())
            })
            .map_err(authority_error)?;
        if store.snapshot().map_err(authority_error)?.origin != Origin::Desktop {
            return Err(Error::Denied);
        }
        let root = state.join("daemon");
        Ok(Self {
            sessions: SessionControl::retained_namespace(&root).map_err(Error::from)?,
            owners,
            root,
        })
    }

    fn policy(&self) -> Result<PrivateSessionPolicy, Error> {
        self.owners
            .private_session_policy(self.root.parent().ok_or(Error::Invalid)?)
            .map_err(authority_error)
    }

    fn policy_for_export(
        &self,
        deadline: Option<Instant>,
        is_current: &mut impl FnMut() -> bool,
    ) -> Result<PrivateSessionPolicy, Error> {
        let Some(deadline) = deadline else {
            return self.policy();
        };
        let mut cancelled = false;
        let result = self.owners.private_session_policy_acquiring(
            self.root.parent().ok_or(Error::Invalid)?,
            |acquire| loop {
                if !is_current() {
                    cancelled = true;
                    return Err(io::Error::new(
                        io::ErrorKind::Interrupted,
                        "sharing.cancelled",
                    ));
                }
                if Instant::now() >= deadline {
                    return Err(io::Error::new(
                        io::ErrorKind::WouldBlock,
                        "sharing.policy_busy",
                    ));
                }
                match acquire() {
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        std::thread::sleep(
                            Duration::from_millis(5)
                                .min(deadline.saturating_duration_since(Instant::now())),
                        );
                    }
                    result => return result,
                }
            },
        );
        if cancelled {
            return Err(Error::Cancelled);
        }
        let policy = result.map_err(authority_error)?;
        if !is_current() {
            return Err(Error::Cancelled);
        }
        if Instant::now() >= deadline {
            return Err(Error::Busy);
        }
        Ok(policy)
    }

    fn consent(&self, consent: &Consent) -> Result<PrivateSessionPolicy, Error> {
        let policy = self.policy()?;
        if policy.installation != consent.expected
            || policy.enrollment.revision != consent.owner_revision
        {
            return Err(Error::Stale);
        }
        active(&policy)?;
        Ok(policy)
    }

    fn admission(&self, binding: &Binding, reduction: bool) -> Result<PrivateSessionPolicy, Error> {
        self.admission_using(binding, reduction, None, &mut || true)
    }

    fn admission_using(
        &self,
        binding: &Binding,
        reduction: bool,
        deadline: Option<Instant>,
        is_current: &mut impl FnMut() -> bool,
    ) -> Result<PrivateSessionPolicy, Error> {
        binding.validate().map_err(|_| Error::Invalid)?;
        if !reduction {
            native_binding::verify_private_source(binding).map_err(native_error)?;
        }
        let policy = self.policy_for_export(deadline, is_current)?;
        self.validate_admission_policy(binding, reduction, &policy)?;
        Ok(policy)
    }

    fn validate_admission_policy(
        &self,
        binding: &Binding,
        reduction: bool,
        policy: &PrivateSessionPolicy,
    ) -> Result<(), Error> {
        binding.validate().map_err(|_| Error::Invalid)?;
        let owner = &policy.enrollment;
        if binding.source_authority.is_legacy()
            || binding.control_root != self.root
            || binding.installation != policy.installation.installation
            || binding.host != owner.binding.host.host
            || binding.host_key_fingerprint != owner.binding.host.host_key_fingerprint
            || binding.principal != owner.binding.principal
            || binding.account != owner.binding.account
        {
            return Err(Error::Denied);
        }
        let epoch = policy
            .installation
            .epoch
            .checked_add(1)
            .ok_or(Error::Invalid)?;
        if owner.revision.get() < binding.owner_epoch.get() || epoch < binding.host_epoch.get() {
            return Err(Error::Stale);
        }
        if !reduction {
            active(policy)?;
            if owner.revision != binding.owner_epoch || epoch != binding.host_epoch.get() {
                return Err(Error::Stale);
            }
        }
        Ok(())
    }

    // Explicit local publication of an already Active, known profile may use
    // fresh owner consent without rewriting its immutable native source receipt.
    // Initial binding/switch admission retains exact issuance-epoch checks.
    fn active_profile_publication(
        &self,
        binding: &Binding,
        deadline: Instant,
        is_current: &mut impl FnMut() -> bool,
    ) -> Result<PrivateSessionPolicy, Error> {
        native_binding::verify_private_source(binding).map_err(native_error)?;
        let policy = self.admission_using(binding, true, Some(deadline), is_current)?;
        active(&policy)?;
        Ok(policy)
    }

    /// Phase is a protected journal observation, never admission or native readiness.
    pub fn lookup(&self, operation: &OperationId) -> Result<Option<Receipt>, Error> {
        self.lookup_using(operation, None, &mut || true)
    }

    fn lookup_using(
        &self,
        operation: &OperationId,
        deadline: Option<Instant>,
        is_current: &mut impl FnMut() -> bool,
    ) -> Result<Option<Receipt>, Error> {
        drop(self.policy_for_export(deadline, is_current)?);
        let directory = match storage::private_directory(&self.root, false) {
            Ok(directory) => directory,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(authority_error(error)),
        };
        match storage::read_private(&directory, Path::new("host-sessions.json"), 4 * 1024 * 1024) {
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return match storage::read_private(
                    &directory,
                    Path::new("host-binding-namespace.json"),
                    256,
                ) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                    _ => Err(Error::Unknown),
                };
            }
            Err(error) => return Err(authority_error(error)),
        }
        let found = match deadline {
            Some(deadline) => {
                self.sessions
                    .private_binding_until(operation, deadline, &mut *is_current)
            }
            None => self.sessions.private_binding(operation),
        }
        .map_err(Error::from)?;
        if let Some(receipt) = &found {
            let _guard = self.admission_using(&receipt.binding, true, deadline, is_current)?;
        } else {
            drop(self.policy_for_export(deadline, is_current)?);
        }
        Ok(found)
    }

    pub fn bind(
        &self,
        consent: &Consent,
        target: &LocalSessionTarget,
        is_current: impl FnMut() -> bool,
    ) -> Result<Receipt, Error> {
        self.bind_logical(consent, target, None, is_current)
    }

    /// Explicit saved-profile export of the exact connected local generation.
    /// The logical identity also pins retries before catalog publication.
    pub fn bind_profile(
        &self,
        consent: &Consent,
        target: &LocalSessionTarget,
        logical: &LogicalSessionId,
        is_current: impl FnMut() -> bool,
    ) -> Result<Receipt, Error> {
        self.bind_logical(consent, target, Some(logical), is_current)
    }

    fn bind_logical(
        &self,
        consent: &Consent,
        target: &LocalSessionTarget,
        logical: Option<&LogicalSessionId>,
        mut is_current: impl FnMut() -> bool,
    ) -> Result<Receipt, Error> {
        if !is_current() {
            return Err(Error::Cancelled);
        }
        {
            let _guard = self.consent(consent)?;
            if !is_current() {
                return Err(Error::Cancelled);
            }
            SessionControl::existing_only(&self.root).map_err(Error::from)?;
        }
        let binding = if let Some(previous) = self.lookup(&consent.operation)? {
            if previous.binding.runtime_root != target.runtime_root()
                || previous.binding.identity != *target.identity()
                || logical.is_some_and(|logical| &previous.binding.logical != logical)
            {
                return Err(Error::Conflict);
            }
            previous.binding
        } else {
            let fingerprint = if logical.is_some() {
                native_binding::profile_fingerprint(target)
            } else {
                native_binding::private_fingerprint(target)
            }
            .map_err(native_error)?;
            let (namespace, issuance_epoch) = {
                let _guard = self.consent(consent)?;
                if !is_current() {
                    return Err(Error::Cancelled);
                }
                self.sessions.binding_namespace().map_err(Error::from)?
            };
            let policy = self.consent(consent)?;
            let owner = &policy.enrollment;
            let mut binding = Binding {
                operation: consent.operation.clone(),
                host: owner.binding.host.host.clone(),
                installation: policy.installation.installation.clone(),
                account: owner.binding.account.clone(),
                host_key_fingerprint: owner.binding.host.host_key_fingerprint.clone(),
                principal: owner.binding.principal.clone(),
                owner_epoch: owner.revision,
                host_epoch: Epoch::new(
                    policy
                        .installation
                        .epoch
                        .checked_add(1)
                        .ok_or(Error::Invalid)?,
                )
                .map_err(|_| Error::Invalid)?,
                issuance_epoch,
                namespace,
                control_root: self.root.clone(),
                logical: logical.cloned().unwrap_or_else(LogicalSessionId::new),
                source_authority: SourceAuthority::PrivateSessionV1 { tag: String::new() },
                source_installation: String::new(),
                source_host: owner.binding.host.host.clone(),
                source_key_fingerprint: String::new(),
                source_receipt_digest: String::new(),
                source_root: target.runtime_root().into(),
                source_profile: false,
                source_installation_digest: String::new(),
                source_ownership_digest: String::new(),
                source_key_digest: String::new(),
                source_claim_digest: String::new(),
                runtime_root: target.runtime_root().into(),
                identity: target.identity().clone(),
                spawn_fingerprint: fingerprint,
            };
            drop(policy);
            if !is_current() {
                return Err(Error::Cancelled);
            }
            native_binding::authenticate_private_source(&mut binding).map_err(native_error)?;
            binding
        };
        self.sessions
            .bind_existing(&binding, |binding| {
                if !is_current() {
                    return Err(ControlError::Cancelled);
                }
                let policy = self.consent(consent).map_err(control_error)?;
                drop(policy);
                let guard = self.admission(binding, false).map_err(control_error)?;
                if !is_current() {
                    return Err(ControlError::Cancelled);
                }
                Ok(guard)
            })
            .map_err(Error::from)
    }

    fn original(&self, supplied: &Receipt) -> Result<Receipt, Error> {
        let original = self
            .lookup(&supplied.binding.operation)?
            .ok_or(Error::Unknown)?;
        if supplied.version != 1 || supplied.binding != original.binding {
            return Err(Error::Denied);
        }
        Ok(original)
    }

    /// Versioned comparison data only; it cannot reconstruct native authority.
    pub fn profile_source_digest(target: &LocalSessionTarget) -> Result<String, Error> {
        let fingerprint = native_binding::profile_fingerprint(target).map_err(native_error)?;
        Self::source_digest(target.runtime_root(), target.identity(), &fingerprint)
    }

    fn source_digest(
        root: &Path,
        identity: &festerm_sessiond::NativeSessionIdentity,
        fingerprint: &str,
    ) -> Result<String, Error> {
        use sha2::{Digest, Sha256};
        let bytes = serde_json::to_vec(&("festerm-profile-source-v1", root, identity, fingerprint))
            .map_err(|_| Error::Invalid)?;
        Ok(Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect())
    }

    pub fn confirmed_profile_publication(
        &self,
        logical: &LogicalSessionId,
        consent: &str,
        name: &str,
        recipe: &festerm_host_protocol::Recipe,
        source_digest: &str,
    ) -> Result<bool, Error> {
        self.with_confirmed_profile_publication(
            logical,
            consent,
            name,
            recipe,
            source_digest,
            false,
            || (),
        )
        .map(|settled| settled.is_some())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_confirmed_profile_publication<T>(
        &self,
        logical: &LogicalSessionId,
        consent: &str,
        name: &str,
        recipe: &festerm_host_protocol::Recipe,
        source_digest: &str,
        reduction: bool,
        settle: impl FnOnce() -> T,
    ) -> Result<Option<T>, Error> {
        let policy = self.policy()?;
        if !reduction {
            active(&policy)?;
        }
        let confirmed = self
            .sessions
            .confirmed_profile_publication(logical, consent, name, recipe, |binding| {
                if Self::source_digest(
                    &binding.runtime_root,
                    &binding.identity,
                    &binding.spawn_fingerprint,
                )
                .map_err(control_error)?
                    != source_digest
                {
                    return Err(ControlError::Denied);
                }
                native_binding::verify_private_source(binding).map_err(|_| ControlError::Denied)?;
                self.validate_admission_policy(binding, true, &policy)
                    .map_err(control_error)
            })
            .map_err(Error::from)?;
        Ok(confirmed.then(settle))
    }

    /// Explicit recovery only. The existing bounded authenticated Probe may
    /// reconcile a recorded native receipt; any receipt/unknown then refuses
    /// NoEffect. It never Bind/Switch/Release-s a source or creates a namespace.
    pub fn profile_publication_no_effect(
        &self,
        logical: &LogicalSessionId,
        target: &LocalSessionTarget,
        digest: &str,
    ) -> Result<bool, Error> {
        self.with_profile_publication_no_effect(logical, target, digest, || ())
            .map(|proof| proof.is_some())
    }

    /// Retain the denial-policy guard through exact NoEffect and local config CAS.
    /// All candidate preparation admissions recheck current intent under this guard.
    pub fn with_profile_publication_no_effect<T>(
        &self,
        logical: &LogicalSessionId,
        target: &LocalSessionTarget,
        digest: &str,
        retire: impl FnOnce() -> T,
    ) -> Result<Option<T>, Error> {
        if Self::profile_source_digest(target)? != digest {
            return Err(Error::Conflict);
        }
        // Retain protected authority across validated absence and native proof.
        // No lock/journal is created for a first-ever empty namespace.
        let _policy = self.policy()?;
        let proven = self
            .sessions
            .profile_publication_no_effect(
                logical,
                target.runtime_root(),
                target.identity(),
                || {
                    let fingerprint = native_binding::profile_fingerprint(target)
                        .map_err(|_| ControlError::Unknown)?;
                    native_binding::probe(target.runtime_root(), target.identity(), &fingerprint)
                        .map(|receipt| receipt.is_none())
                        .map_err(|_| ControlError::Unknown)
                },
            )
            .map_err(Error::from)?;
        Ok(proven.then(retire))
    }

    /// Save explicitly reviewed profile publication against a connected source.
    /// OFF is a reversible lease reduction, never a binding release or PTY stop.
    #[allow(clippy::too_many_arguments)]
    pub fn export_profile(
        &self,
        target: &LocalSessionTarget,
        logical: &LogicalSessionId,
        profile_consent: &str,
        name: &str,
        recipe: festerm_host_protocol::Recipe,
        enabled: bool,
        is_current: impl FnMut() -> bool,
    ) -> Result<Epoch, Error> {
        self.export_profile_diagnosed(
            target,
            logical,
            profile_consent,
            name,
            recipe,
            enabled,
            is_current,
        )
        .map_err(|failure| failure.error)
    }

    /// Same effect/result semantics with a finite diagnostic boundary.
    #[allow(clippy::too_many_arguments)]
    pub fn export_profile_diagnosed(
        &self,
        target: &LocalSessionTarget,
        logical: &LogicalSessionId,
        profile_consent: &str,
        name: &str,
        recipe: festerm_host_protocol::Recipe,
        enabled: bool,
        mut is_current: impl FnMut() -> bool,
    ) -> Result<Epoch, ExportFailure> {
        let mut stage = ExportStage::Lookup;
        let mut may_have_effect = false;
        let result = (|| {
            let deadline = Instant::now() + EXPORT_CONTENTION;
            if !is_current() {
                return Err(Error::Cancelled);
            }
            let operation = logical.as_str().parse().map_err(|_| Error::Invalid)?;
            let previous = self.lookup_using(&operation, Some(deadline), &mut is_current)?;
            if let Some(receipt) = &previous {
                if receipt.binding.logical != *logical
                    || receipt.binding.runtime_root != target.runtime_root()
                    || receipt.binding.identity != *target.identity()
                {
                    return Err(Error::Conflict);
                }
            }
            if previous
                .as_ref()
                .is_some_and(|receipt| receipt.phase == native_binding::BindingPhase::Active)
                && {
                    stage = ExportStage::ProfileStatus;
                    self.sessions
                        .profile_status_until(logical, profile_consent, deadline, &mut is_current)
                        .map_err(Error::from)?
                        .is_some()
                }
            {
                let receipt = previous.ok_or(Error::Conflict)?;
                // Reductions remain possible without current remote host enablement.
                // A new explicit local ON reauthorizes this exact retained source
                // under the current protected policy; it never renews the binding.
                stage = ExportStage::CurrentAdmission;
                let _guard = if enabled {
                    self.active_profile_publication(&receipt.binding, deadline, &mut is_current)?
                } else {
                    self.admission_using(&receipt.binding, true, Some(deadline), &mut is_current)?
                };
                if !is_current() {
                    return Err(Error::Cancelled);
                }
                stage = ExportStage::Publication;
                may_have_effect = true;
                return self
                    .sessions
                    .set_profile_until(
                        logical.clone(),
                        profile_consent,
                        name,
                        recipe,
                        enabled,
                        deadline,
                        &mut is_current,
                    )
                    .map_err(Error::from);
            }
            stage = ExportStage::BindingPreparation;
            if !enabled {
                may_have_effect = true;
                let Some(receipt) = previous else {
                    // A cancelled preparation that never bound a source grants no
                    // remote access. Do not invent a launch recipe to represent OFF.
                    return Epoch::new(1).map_err(|_| Error::Invalid);
                };
                if receipt.phase == native_binding::BindingPhase::Prepared {
                    if self
                        .sessions
                        .profile_status(logical, profile_consent)
                        .map_err(Error::from)?
                        .is_some()
                    {
                        return self
                            .sessions
                            .set_profile(logical.clone(), profile_consent, name, recipe, false)
                            .map_err(Error::from);
                    }
                    return Epoch::new(1).map_err(|_| Error::Invalid);
                }
                self.sessions
                    .register_bound_profile(
                        &receipt,
                        profile_consent,
                        name,
                        recipe.clone(),
                        |binding| self.admission(binding, true).map_err(control_error),
                    )
                    .map_err(Error::from)?;
                return self
                    .sessions
                    .set_profile(logical.clone(), profile_consent, name, recipe, false)
                    .map_err(Error::from);
            }
            let policy = self.policy()?;
            let consent = Consent {
                expected: policy.installation.clone(),
                owner_revision: policy.enrollment.revision,
                operation,
            };
            drop(policy);
            may_have_effect = true;
            let receipt = self.bind_profile(&consent, target, logical, &mut is_current)?;
            // Catalog association is durable while the source is still private.
            // Registration failure must never follow a newly published grant.
            let revision = self
                .sessions
                .register_bound_profile(
                    &receipt,
                    profile_consent,
                    name,
                    recipe.clone(),
                    |binding| {
                        if !is_current() {
                            return Err(ControlError::Cancelled);
                        }
                        self.admission(binding, false).map_err(control_error)
                    },
                )
                .map_err(Error::from)?;
            let switched = self.switch(&receipt, &mut is_current);
            if let Err(error) = switched {
                // A failure can follow native publication. Reduce the exact known
                // profile before returning, without releasing its binding or PTY.
                self.sessions
                    .set_profile(logical.clone(), profile_consent, name, recipe, false)
                    .map_err(Error::from)?;
                return Err(error);
            }
            if !is_current() {
                self.sessions
                    .set_profile(logical.clone(), profile_consent, name, recipe, false)
                    .map_err(Error::from)?;
                return Err(Error::Cancelled);
            }
            Ok(revision)
        })();
        result.map_err(|error| ExportFailure {
            stage,
            error,
            may_have_effect,
        })
    }

    pub fn switch(
        &self,
        receipt: &Receipt,
        mut is_current: impl FnMut() -> bool,
    ) -> Result<Receipt, Error> {
        let original = self.original(receipt)?;
        self.sessions
            .switch_binding(&original.binding, |binding| {
                if !is_current() {
                    return Err(ControlError::Cancelled);
                }
                self.admission(binding, false).map_err(control_error)
            })
            .map_err(Error::from)
    }

    /// Exact irreversible reduction; later owner revocation does not block cleanup.
    pub fn release(&self, receipt: &Receipt) -> Result<Receipt, Error> {
        let original = self.original(receipt)?;
        self.sessions
            .release_existing(&original.binding, |binding| {
                self.admission(binding, true).map_err(control_error)
            })
            .map_err(Error::from)
    }

    pub fn rollback(&self, receipt: &Receipt) -> Result<Receipt, Error> {
        self.release(receipt)
    }
}

#[cfg(test)]
#[path = "private_session_sharing_tests.rs"]
mod tests;

fn active(policy: &PrivateSessionPolicy) -> Result<(), Error> {
    let owner = &policy.enrollment;
    if policy.installation.phase != Phase::Provisioned {
        return Err(Error::Revoked);
    }
    // This is local, explicitly reviewed publication under a fresh native
    // policy guard. It grants no remote administrative operation or owner key.
    if policy.installation.settings.ordinary_access
        == crate::lifecycle::OrdinaryAccess::ProviderOwner
    {
        return Ok(());
    }
    if !owner.remote_access
        || !owner.keys.iter().any(|key| !key.revoked)
        || !owner.capabilities.inventory
        || !owner.capabilities.attach
        || !owner.capabilities.detach
    {
        return Err(Error::Revoked);
    }
    Ok(())
}
