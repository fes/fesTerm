//! Local-only durable HOST session management. `admit` freshly authorizes current
//! protected state and returns a scoped policy guard. Guards cover durable effect
//! commits/publication, but are released before waiting for native launch/IPC.
//! This module neither authenticates a remote caller nor installs an endpoint.
use crate::{
    detached,
    host_lease::{now_ms, DaemonLease, LeaseGuard, PendingAttachment as PendingLeaseAttachment},
    private_storage as storage, NativeSessionIdentity, PersistentSession,
};
use festerm_host_protocol::{
    AttachmentId, Creation, DetachKind, Epoch, GenerationId, IssuedOperation, LeaseId, Lifetime,
    LogicalSessionId, LogicalState, OperationId, PrincipalId, ProfileSummary, Recipe, SessionGrant,
    SessionSummary, Target, TemporaryLease, Validate, MAX_IDEMPOTENCY_RECORDS, MAX_PENDING_CREATES,
    MAX_SESSIONS,
};
use festerm_pty::LocalProfile;
use festerm_session::{SessionEventNotifier, TerminalSize};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fmt,
    fs::File,
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

const STATE_LIMIT: usize = 4 * 1024 * 1024;
const STATE_FILE: &str = "host-sessions.json";
/// A freshly spawned daemon polls its lease with a try-lock. That brief,
/// bounded contention must not turn a committed launch into an uncertain one.
const COMMITTED_LEASE_CONTENTION: Duration = Duration::from_secs(1);
#[path = "host_binding.rs"]
mod binding;
pub use binding::ImportedBinding;
#[path = "orphan_catalog.rs"]
mod orphan_catalog;
pub use orphan_catalog::CatalogMetadataObservation;
#[path = "catalog_metadata_recovery.rs"]
mod catalog_metadata_recovery;
#[cfg(any(test, feature = "test-support"))]
pub use catalog_metadata_recovery::MetadataRecoveryBoundary;
pub use catalog_metadata_recovery::{
    CatalogMetadataRecovery, CatalogMetadataRecoveryPlan, RecoveryFileIdentity,
};
#[path = "catalog_cas.rs"]
mod catalog_cas;
pub use catalog_cas::{CatalogProfileSnapshot, CatalogReconciliation};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlError {
    Denied,
    Revoked,
    Unknown,
    Busy,
    Stale,
    RecipeConflict,
    OperationConflict,
    AlreadyExists,
    Ended,
    Cancelled,
    Invalid,
    Storage,
    /// A process may exist. Never report cancellation/absence or retry a spawn.
    CommittedButNotPublished,
}

impl fmt::Display for ControlError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "host session control: {self:?}")
    }
}
impl std::error::Error for ControlError {}

fn storage_error(error: io::Error) -> ControlError {
    if crate::lock_is_contended(&error) {
        ControlError::Busy
    } else {
        ControlError::Storage
    }
}

#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Copy)]
enum AttachFailureDiagnostic<'a> {
    JournalAdmission(ControlError),
    PolicyAdmission(ControlError),
    DaemonLeaseAcquire(&'a io::Error),
    DaemonLeaseRead(&'a io::Error),
    TemporaryTransferRefusal,
    PendingRefusal,
    ReservePublish(&'a io::Error),
    NativeConnect(&'a crate::PersistentSessionError),
    ConnectedPersistentRefusal,
    UnwindAcquire(&'a io::Error),
    UnwindRead(&'a io::Error),
    UnwindCommitted,
    UnwindPublish(&'a io::Error),
    PublicationReadmit(ControlError),
}

#[cfg(any(test, feature = "test-support"))]
fn attach_failure_diagnostics_enabled(
    temporary: bool,
    takeover: bool,
    _previously_attached: bool,
) -> bool {
    temporary || !takeover
}

#[cfg(any(test, feature = "test-support"))]
impl AttachFailureDiagnostic<'_> {
    fn message(self, enabled: bool) -> Option<String> {
        if !enabled {
            return None;
        }
        if let Self::NativeConnect(error) = self {
            return Some(match error.native_failure {
                Some(failure) => format!(
                    "host attach boundary=native-connect phase={:?} io_kind={:?} raw_os={:?}",
                    failure.boundary, failure.io_kind, failure.raw_os
                ),
                None => "host attach boundary=native-connect phase=Unclassified".into(),
            });
        }
        let uncertain = ControlError::CommittedButNotPublished;
        let (step, error, control) = match self {
            Self::JournalAdmission(control) => ("journal-admission", None, control),
            Self::PolicyAdmission(control) => ("policy-admission", None, control),
            Self::DaemonLeaseAcquire(error) => (
                "daemon-lease-acquire",
                Some(error),
                if crate::lock_is_contended(error) {
                    ControlError::Busy
                } else {
                    ControlError::Storage
                },
            ),
            Self::DaemonLeaseRead(error) => (
                "daemon-lease-read",
                Some(error),
                if crate::lock_is_contended(error) {
                    ControlError::Busy
                } else {
                    ControlError::Storage
                },
            ),
            Self::TemporaryTransferRefusal => {
                ("temporary-transfer-refusal", None, ControlError::Busy)
            }
            Self::PendingRefusal => ("pending-refusal", None, ControlError::Busy),
            Self::ReservePublish(error) => ("reserve-publish", Some(error), uncertain),
            Self::UnwindAcquire(error) => ("unwind-acquire", Some(error), uncertain),
            Self::UnwindRead(error) => ("unwind-read", Some(error), uncertain),
            Self::UnwindCommitted => ("unwind-already-committed", None, uncertain),
            Self::UnwindPublish(error) => ("unwind-publish", Some(error), uncertain),
            Self::PublicationReadmit(control) => ("publication-readmit", None, control),
            Self::ConnectedPersistentRefusal => {
                ("connected-persistent-refusal", None, ControlError::Busy)
            }
            Self::NativeConnect(_) => unreachable!("handled primary failure"),
        };
        Some(match error {
            Some(error) => format!(
                "host attach boundary={step} control={control:?} io_kind={:?} raw_os={:?}",
                error.kind(),
                error.raw_os_error()
            ),
            None => format!("host attach boundary={step} control={control:?}"),
        })
    }

    fn report(self, enabled: bool) {
        if let Some(message) = self.message(enabled) {
            eprintln!("{message}");
        }
    }
}

#[cfg(test)]
mod attach_diagnostic_tests {
    use super::*;

    #[test]
    fn attachment_publication_reacquires_only_busy_policy_and_keeps_the_successful_guard() {
        struct Guard(Arc<std::sync::atomic::AtomicUsize>);
        impl Drop for Guard {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        let dropped = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut reads = 0;
        let guard = SessionControl::readmit_attachment_publication_until(
            Instant::now() + COMMITTED_LEASE_CONTENTION,
            || {
                reads += 1;
                match reads {
                    1 => Err(ControlError::Busy),
                    2 => Ok(Guard(dropped.clone())),
                    _ => panic!("successful admission is not repeated"),
                }
            },
        )
        .unwrap();
        assert_eq!(reads, 2);
        assert_eq!(dropped.load(Ordering::SeqCst), 0);
        drop(guard);
        assert_eq!(dropped.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn attachment_publication_readmit_never_retries_a_noncontention_refusal() {
        for refusal in [
            ControlError::Denied,
            ControlError::Stale,
            ControlError::Revoked,
            ControlError::Cancelled,
            ControlError::Storage,
            ControlError::Unknown,
            ControlError::Ended,
            ControlError::Invalid,
            ControlError::CommittedButNotPublished,
        ] {
            let mut reads = 0;
            let result = SessionControl::readmit_attachment_publication_until(
                Instant::now() + COMMITTED_LEASE_CONTENTION,
                || {
                    reads += 1;
                    match reads {
                        1 => Err(ControlError::Busy),
                        2 => Err::<(), _>(refusal),
                        _ => panic!("noncontention refusal is final"),
                    }
                },
            );
            assert_eq!(result, Err(refusal));
            assert_eq!(reads, 2);
        }
    }

    #[test]
    fn attachment_publication_readmit_stops_at_the_existing_contention_deadline() {
        let result = SessionControl::readmit_attachment_publication_until(
            Instant::now(),
            || -> Result<(), ControlError> { panic!("expired scope cannot read policy") },
        );
        assert_eq!(result, Err(ControlError::Busy));
        let mut reads = 0;
        let result = SessionControl::readmit_attachment_publication_until(
            Instant::now() + Duration::from_millis(5),
            || {
                reads += 1;
                assert_eq!(reads, 1, "deadline must prevent another acquisition");
                std::thread::sleep(Duration::from_millis(10));
                Err::<(), _>(ControlError::Busy)
            },
        );
        assert_eq!(result, Err(ControlError::Busy));
        assert!(reads <= 1);
    }

    #[test]
    fn first_persistent_attach_diagnostics_keep_boundary_without_private_error_text() {
        assert!(attach_failure_diagnostics_enabled(false, false, false));
        let error = io::Error::new(
            io::ErrorKind::PermissionDenied,
            "SECRET /private/path account credential",
        );
        for (diagnostic, boundary) in [
            (
                AttachFailureDiagnostic::DaemonLeaseAcquire(&error),
                "daemon-lease-acquire",
            ),
            (
                AttachFailureDiagnostic::DaemonLeaseRead(&error),
                "daemon-lease-read",
            ),
        ] {
            assert_eq!(diagnostic.message(true).unwrap(), format!("host attach boundary={boundary} control=Storage io_kind=PermissionDenied raw_os=None"));
        }
        for (diagnostic, boundary) in [
            (
                AttachFailureDiagnostic::JournalAdmission(ControlError::Busy),
                "journal-admission",
            ),
            (
                AttachFailureDiagnostic::PolicyAdmission(ControlError::Busy),
                "policy-admission",
            ),
            (
                AttachFailureDiagnostic::TemporaryTransferRefusal,
                "temporary-transfer-refusal",
            ),
            (AttachFailureDiagnostic::PendingRefusal, "pending-refusal"),
        ] {
            assert_eq!(
                diagnostic.message(true).unwrap(),
                format!("host attach boundary={boundary} control=Busy")
            );
        }
    }

    #[test]
    fn native_attachment_failure_diagnostics_include_temporary_takeover() {
        for temporary in [false, true] {
            for takeover in [false, true] {
                for previously_attached in [false, true] {
                    let enabled = attach_failure_diagnostics_enabled(
                        temporary,
                        takeover,
                        previously_attached,
                    );
                    assert_eq!(enabled, temporary || !takeover);
                    assert_eq!(
                        AttachFailureDiagnostic::UnwindCommitted
                            .message(enabled)
                            .is_some(),
                        enabled
                    );
                }
            }
        }
    }

    #[test]
    fn native_attachment_failure_diagnostics_are_redacted_and_boundary_exact() {
        let error = io::Error::new(
            io::ErrorKind::PermissionDenied,
            "SECRET /private/path account fingerprint receipt operation key input credential",
        );
        for (diagnostic, step) in [
            (
                AttachFailureDiagnostic::ReservePublish(&error),
                "reserve-publish",
            ),
            (
                AttachFailureDiagnostic::UnwindAcquire(&error),
                "unwind-acquire",
            ),
            (AttachFailureDiagnostic::UnwindRead(&error), "unwind-read"),
            (
                AttachFailureDiagnostic::UnwindPublish(&error),
                "unwind-publish",
            ),
        ] {
            assert!(diagnostic.message(false).is_none());
            assert_eq!(
                diagnostic.message(true).unwrap(),
                format!("host attach boundary={step} control=CommittedButNotPublished io_kind=PermissionDenied raw_os=None")
            );
        }
        assert_eq!(
            AttachFailureDiagnostic::UnwindCommitted
                .message(true)
                .unwrap(),
            "host attach boundary=unwind-already-committed control=CommittedButNotPublished"
        );
        assert_eq!(
            AttachFailureDiagnostic::PublicationReadmit(ControlError::Denied)
                .message(true)
                .unwrap(),
            "host attach boundary=publication-readmit control=Denied"
        );
        assert_eq!(
            AttachFailureDiagnostic::ConnectedPersistentRefusal
                .message(true)
                .unwrap(),
            "host attach boundary=connected-persistent-refusal control=Busy"
        );
        let os_error = io::Error::from_raw_os_error(5);
        assert_eq!(
            AttachFailureDiagnostic::ReservePublish(&os_error).message(true).unwrap(),
            format!("host attach boundary=reserve-publish control=CommittedButNotPublished io_kind={:?} raw_os=Some(5)", os_error.kind())
        );
        let native_error = crate::PersistentSessionError::new("SECRET /private/path")
            .at_native_boundary(crate::NativeConnectionBoundary::AdmissionRead, Some(&error));
        assert!(AttachFailureDiagnostic::NativeConnect(&native_error)
            .message(false)
            .is_none());
        assert_eq!(
            AttachFailureDiagnostic::NativeConnect(&native_error)
                .message(true)
                .unwrap(),
            "host attach boundary=native-connect phase=AdmissionRead io_kind=Some(PermissionDenied) raw_os=None"
        );
        let refused = crate::PersistentSessionError::new("SECRET /private/path")
            .at_native_boundary(crate::NativeConnectionBoundary::AdmissionRefused, None);
        assert_eq!(
            AttachFailureDiagnostic::NativeConnect(&refused)
                .message(true)
                .unwrap(),
            "host attach boundary=native-connect phase=AdmissionRefused io_kind=None raw_os=None"
        );
    }

    #[test]
    fn failed_native_attach_unwind_contention_preserves_committed_writer_and_exact_pending_ticket()
    {
        assert_failed_native_attach_unwind(Lifetime::Persistent {}, false);
    }

    #[test]
    fn failed_native_attach_unwind_preserves_temporary_ownership_and_exact_pending_ticket() {
        assert_failed_native_attach_unwind(
            Lifetime::Temporary {
                reconnect_grace_seconds: 60,
            },
            false,
        );
    }

    #[test]
    fn failed_native_attach_unwind_clears_only_its_reservation_after_coordinated_release() {
        for lifetime in [
            Lifetime::Persistent {},
            Lifetime::Temporary {
                reconnect_grace_seconds: 60,
            },
        ] {
            assert_failed_native_attach_unwind(lifetime, true);
        }
    }

    #[test]
    fn failed_native_attach_unwind_noncontention_and_read_failures_are_not_retried() {
        let directory = storage::private_test_directory();
        let root = directory.path();
        let generation = GenerationId::new(1).unwrap();
        let ticket = OperationId::new();
        let before_count = std::fs::read_dir(root).unwrap().count();
        let attempt = || {
            SessionControl::unwind_attachment_until(
                root,
                generation,
                &ticket,
                Instant::now() + COMMITTED_LEASE_CONTENTION,
                true,
                || panic!("only acquisition contention may be retried"),
            )
        };
        // A missing lock is an acquisition error, not lock contention.
        assert_eq!(attempt(), Err(ControlError::CommittedButNotPublished));
        assert_eq!(std::fs::read_dir(root).unwrap().count(), before_count);
        let guard = LeaseGuard::reserve(root, generation).unwrap();
        let private = storage::private_directory(root, false).unwrap();
        storage::replace_private(&private, Path::new("host-daemon-1.json"), b"invalid").unwrap();
        drop(guard);
        // Once acquired, a corrupt read remains final; it is never repaired.
        assert_eq!(attempt(), Err(ControlError::CommittedButNotPublished));
        assert_eq!(
            storage::read_private(&private, Path::new("host-daemon-1.json"), 4096)
                .unwrap()
                .as_slice(),
            b"invalid"
        );
    }

    fn assert_failed_native_attach_unwind(lifetime: Lifetime, release_during_wait: bool) {
        let directory = storage::private_test_directory();
        let root = directory.path();
        let storage_directory = storage::private_directory(root, false).unwrap();
        let generation = GenerationId::new(1).unwrap();
        let old_ticket = OperationId::new();
        let ticket = OperationId::new();
        let replacement_attachment = AttachmentId::new();
        let temporary = matches!(lifetime, Lifetime::Temporary { .. }).then(|| TemporaryLease {
            lease: LeaseId::new(),
            epoch: Epoch::new(4).unwrap(),
            attachment: AttachmentId::new(),
        });
        let mut lease = DaemonLease {
            version: 1,
            name: "fixture".into(),
            generation,
            revision: 1,
            lifetime,
            temporary: temporary.clone(),
            deadline_ms: temporary.as_ref().map(|_| now_ms() + 60_000),
            connected: temporary.is_some(),
            stopped: false,
            remote_revoked: false,
            publication_paused: false,
            pending: Some(PendingLeaseAttachment {
                ticket: ticket.clone(),
                writer_epoch: Epoch::new(2).unwrap(),
                previous: temporary.clone(),
                attachment: replacement_attachment.clone(),
                deadline_ms: now_ms() + 15_000,
            }),
            last_attachment: Some(old_ticket.clone()),
            grant: SessionGrant {
                owner: PrincipalId::new(),
                logical: LogicalSessionId::new(),
                revision: Epoch::new(1).unwrap(),
                remote_access: true,
                state: LogicalState::Running(generation),
            },
            writer_epoch: Epoch::new(2).unwrap(),
            native_pid: Some(std::process::id()),
        };
        let old = AttachmentAuthority {
            root: root.into(),
            native_root: root.into(),
            binding: None,
            target: Target {
                logical: lease.grant.logical.clone(),
                generation,
            },
            identity: NativeSessionIdentity {
                name: lease.name.clone(),
                pid: std::process::id(),
                created_at_unix_ms: generation.get(),
                endpoint: "fixture".into(),
            },
            grant: lease.grant.clone(),
            writer_epoch: lease.writer_epoch,
            ticket: old_ticket,
            expected: temporary,
        };
        let guard = LeaseGuard::reserve(root, generation).unwrap();
        guard.create(&lease).unwrap();
        let name = Path::new("host-daemon-1.json");
        let before = storage::read_private(&storage_directory, name, 4096).unwrap();
        assert_eq!(
            SessionControl::unwind_attachment(root, generation, &ticket, true),
            Err(ControlError::CommittedButNotPublished)
        );
        assert_eq!(
            storage::read_private(&storage_directory, name, 4096).unwrap(),
            before
        );
        let held = guard.read().unwrap();
        assert_eq!(held.pending.as_ref().unwrap().ticket, ticket);
        assert_eq!(held.pending.as_ref().unwrap().previous, lease.temporary);
        assert_eq!(
            held.pending.as_ref().unwrap().attachment,
            replacement_attachment
        );
        if let Some(binding) = held.temporary.as_ref() {
            assert_ne!(binding.attachment, replacement_attachment);
        }
        assert_eq!(held.temporary, lease.temporary);
        assert_eq!(held.deadline_ms, lease.deadline_ms);
        assert_eq!(held.connected, lease.connected);
        assert!(same_grant(&held.grant, &lease.grant));
        assert_eq!(held.writer_epoch, old.writer_epoch);
        SessionControl::committed(&old, &held).unwrap();
        drop(guard);
        SessionControl::unwind_attachment(root, generation, &OperationId::new(), true).unwrap();
        let guard = LeaseGuard::acquire(root, generation).unwrap();
        assert_eq!(
            storage::read_private(&storage_directory, name, 4096).unwrap(),
            before
        );
        drop(guard);
        if release_during_wait {
            let mut held = Some(LeaseGuard::acquire(root, generation).unwrap());
            let mut contentions = 0;
            SessionControl::unwind_attachment_until(
                root,
                generation,
                &ticket,
                Instant::now() + COMMITTED_LEASE_CONTENTION,
                true,
                || {
                    // Release only after the real acquisition reports
                    // contention, checking the still-locked bytes first.
                    contentions += 1;
                    assert_eq!(contentions, 1);
                    assert_eq!(
                        storage::read_private(&storage_directory, name, 4096).unwrap(),
                        before
                    );
                    SessionControl::committed(&old, &held.as_ref().unwrap().read().unwrap())
                        .unwrap();
                    drop(held.take());
                },
            )
            .unwrap();
            assert_eq!(contentions, 1);
        } else {
            SessionControl::unwind_attachment(root, generation, &ticket, true).unwrap();
        }
        let guard = LeaseGuard::acquire(root, generation).unwrap();
        let cleared = guard.read().unwrap();
        assert!(cleared.pending.is_none());
        let mut expected = lease.clone();
        expected.pending = None;
        expected.revision += 1;
        assert_eq!(
            serde_json::to_value(&cleared).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
        assert_eq!(cleared.writer_epoch, lease.writer_epoch);
        assert_eq!(cleared.last_attachment, lease.last_attachment);
        assert_eq!(cleared.temporary, lease.temporary);
        assert_eq!(cleared.deadline_ms, lease.deadline_ms);
        assert_eq!(cleared.connected, lease.connected);
        assert!(same_grant(&cleared.grant, &lease.grant));
        SessionControl::committed(&old, &cleared).unwrap();
        lease = cleared;
        lease.last_attachment = Some(ticket.clone());
        lease.writer_epoch = lease.writer_epoch.next().unwrap();
        if let Some(binding) = lease.temporary.as_mut() {
            binding.epoch = binding.epoch.next().unwrap();
            binding.attachment = replacement_attachment;
        }
        guard.replace(&mut lease).unwrap();
        let committed = storage::read_private(&storage_directory, name, 4096).unwrap();
        drop(guard);
        assert_eq!(
            SessionControl::unwind_attachment(root, generation, &ticket, true),
            Err(ControlError::CommittedButNotPublished)
        );
        let guard = LeaseGuard::acquire(root, generation).unwrap();
        let current = guard.read().unwrap();
        assert_eq!(current.last_attachment.as_ref(), Some(&ticket));
        assert_eq!(current.writer_epoch, old.writer_epoch.next().unwrap());
        assert_eq!(
            storage::read_private(&storage_directory, name, 4096).unwrap(),
            committed
        );
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Lookup,
    Resume,
    Create,
    Attach,
    End,
    Lease,
}

/// Built only from private reconciled state, never from wire inventory.
pub struct AdmissionState {
    pub grant: Option<SessionGrant>,
    pub grant_epoch: Option<Epoch>,
    pub effect: Effect,
    /// Some only inside a protected control transaction. Per-generation relay
    /// actions do not read or advertise the global creation namespace.
    pub issuance_epoch: Option<Epoch>,
}

fn scoped_issuance<G>(
    epoch: Epoch,
    mut admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
) -> impl FnMut(&AdmissionState) -> Result<G, ControlError> {
    move |state| {
        admit(&AdmissionState {
            grant: state.grant.clone(),
            grant_epoch: state.grant_epoch,
            effect: state.effect,
            issuance_epoch: Some(epoch),
        })
    }
}

fn same_grant(left: &SessionGrant, right: &SessionGrant) -> bool {
    left.logical == right.logical
        && left.owner == right.owner
        && left.remote_access == right.remote_access
        && left.state == right.state
        && left.revision == right.revision
}

fn attachment_storage_error(boundary: &'static str, error: io::Error) -> ControlError {
    #[cfg(any(test, feature = "test-support"))]
    let detail = (error.kind(), error.raw_os_error());
    let control = storage_error(error);
    #[cfg(any(test, feature = "test-support"))]
    eprintln!(
        "host attachment boundary={boundary} control={control:?} io_kind={:?} raw_os={:?}",
        detail.0, detail.1
    );
    #[cfg(not(any(test, feature = "test-support")))]
    let _ = boundary;
    control
}

#[derive(Clone, Debug)]
pub struct EnsureResult {
    pub summary: SessionSummary,
    pub target: Target,
    pub identity: NativeSessionIdentity,
    pub lifetime: Lifetime,
    pub lease: Option<TemporaryLease>,
    /// Cleanup of an unadopted temporary creation only, never terminal access.
    pub initial_lease_authority: Option<InitialLeaseAuthority>,
    pub created: bool,
    pub recreated: bool,
    /// Cancellation cannot undo committed creation or disguise its outcome.
    pub cancelled: bool,
}

pub struct ProfileEnsureRequest {
    pub logical: LogicalSessionId,
    pub revision: Epoch,
    pub attachment: AttachmentId,
}

/// Local-only exact catalog request. No wire/RPC operation carries this type.
pub struct LocalProfileRequest<'a> {
    pub logical: &'a LogicalSessionId,
    pub consent: &'a str,
    pub revision: Epoch,
    pub recipe: &'a Recipe,
    pub enabled: bool,
    pub size: TerminalSize,
    pub scrollback_limit_bytes: usize,
}

pub struct LocalProfileTarget {
    pub summary: SessionSummary,
    pub identity: NativeSessionIdentity,
    pub runtime_root: PathBuf,
}

#[derive(Clone, Copy)]
struct LocalProfileOptions<'a> {
    consent: &'a str,
    enabled: bool,
    size: TerminalSize,
    scrollback_limit_bytes: usize,
}

#[derive(Clone, Copy)]
struct EnsureOptions<'a> {
    create_only: bool,
    profile_revision: Option<Epoch>,
    local: Option<LocalProfileOptions<'a>>,
}

/// Admission has started, but recovery adoption and lease transfer have NOT
/// committed. Do not send an Attached success until `attachment_outcome` passes.
pub struct PendingAttachment {
    pub session: PersistentSession,
    pub ticket: Option<OperationId>,
    pub reserved_lease: Option<TemporaryLease>,
    pub authority: AttachmentAuthority,
}

/// Minted only by protected native admission. Cloning cannot renew its writer
/// epoch; every use checks the generation's current protected fences.
#[derive(Clone, Debug)]
pub struct AttachmentAuthority {
    root: PathBuf,
    native_root: PathBuf,
    binding: Option<crate::native_binding::Binding>,
    target: Target,
    identity: NativeSessionIdentity,
    grant: SessionGrant,
    writer_epoch: Epoch,
    ticket: OperationId,
    expected: Option<TemporaryLease>,
}

#[derive(Clone, Debug)]
pub struct InitialLeaseAuthority {
    root: PathBuf,
    target: Target,
    grant: SessionGrant,
    binding: TemporaryLease,
}

impl AttachmentAuthority {
    pub fn target(&self) -> &Target {
        &self.target
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AttachmentCancellation {
    CancelledBeforeCommit,
    Committed(Option<TemporaryLease>),
}

#[derive(Clone, Debug)]
pub struct DetachmentReceipt {
    authority: AttachmentAuthority,
    revision: u64,
    kind: DetachKind,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EndOutcome {
    StopRequested,
    ObservedEnded,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Lookup {
    Absent,
    Running(Target),
    Unknown,
    Revoked,
}

pub struct ProtectedSession {
    pub grant: SessionGrant,
    pub summary: SessionSummary,
}

pub struct ProtectedUnknown {
    pub grant: SessionGrant,
    pub target: Target,
}

pub struct ProtectedInventory {
    pub sessions: Vec<ProtectedSession>,
    pub unknown: Vec<ProtectedUnknown>,
}

pub struct ProtectedLookup {
    pub state: Lookup,
    pub grant: Option<SessionGrant>,
    pub summary: Option<SessionSummary>,
}

pub struct LocalObservation {
    pub target: Target,
    pub revision: Epoch,
    pub revoked: bool,
    pub state: Lookup,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    pid: u32,
    endpoint: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Phase {
    Launching,
    Running,
    Absent,
    Ending,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    owner: PrincipalId,
    logical: LogicalSessionId,
    display_name: String,
    recipe: Recipe,
    effective_recipe: Recipe,
    lifetime: Lifetime,
    epoch: Epoch,
    revoked: bool,
    name: String,
    launch: OperationId,
    generation: GenerationId,
    fingerprint: String,
    phase: Phase,
    identity: Option<Identity>,
    artifacts_retired: bool,
    #[serde(default)]
    binding: Option<ImportedBinding>,
    #[serde(default)]
    profile_revision: Option<Epoch>,
    #[serde(default = "profile_access_enabled")]
    profile_enabled: bool,
}

fn profile_access_enabled() -> bool {
    true
}

fn valid_profile_consent(value: &str) -> bool {
    uuid::Uuid::parse_str(value)
        .is_ok_and(|id| id.get_version_num() == 4 && id.hyphenated().to_string() == value)
}

impl Record {
    fn root<'a>(&'a self, root: &'a Path) -> &'a Path {
        self.binding
            .as_ref()
            .map_or(root, |binding| binding.binding.runtime_root.as_path())
    }
    fn grant(&self) -> SessionGrant {
        SessionGrant {
            logical: self.logical.clone(),
            owner: self.owner.clone(),
            revision: self.epoch,
            remote_access: !self.revoked && self.profile_enabled,
            state: if self.profile_enabled {
                self.state()
            } else {
                LogicalState::Revoked
            },
        }
    }

    // The old daemon schema already understands a revoked remote grant. The
    // catalog retains the distinction between unsharing and permanent revoke.
    fn known_publication_off(&self, lease: &DaemonLease) -> bool {
        self.binding
            .as_ref()
            .is_none_or(|binding| binding.activated && !binding.released)
            && self.lifetime == (Lifetime::Persistent {})
            && self.profile_revision.is_some()
            && !self.profile_enabled
            && !self.revoked
            && self.identity.is_some()
            && lease.generation == self.generation
            && self.lease_matches(lease)
            && lease.remote_revoked
            && lease.grant.revision == self.epoch
            && same_grant(&lease.grant, &self.grant())
            && (self.binding.is_none() || lease.publication_paused)
    }

    fn lease_matches(&self, lease: &DaemonLease) -> bool {
        lease.name == self.name
            && lease.grant.owner == self.owner
            && lease.grant.logical == self.logical
            && lease.lifetime == self.lifetime
            && self
                .identity
                .as_ref()
                .is_none_or(|identity| lease.native_pid == Some(identity.pid))
    }

    fn native(&self) -> Option<NativeSessionIdentity> {
        self.identity
            .as_ref()
            .map(|identity| NativeSessionIdentity {
                name: self.name.clone(),
                pid: identity.pid,
                created_at_unix_ms: self.generation.get(),
                endpoint: identity.endpoint.clone(),
            })
    }
    fn target(&self) -> Target {
        Target {
            logical: self.logical.clone(),
            generation: self.generation,
        }
    }
    fn state(&self) -> LogicalState {
        if self.revoked {
            return LogicalState::Revoked;
        }
        match self.phase {
            Phase::Running => LogicalState::Running(self.generation),
            Phase::Absent => LogicalState::Absent,
            Phase::Launching | Phase::Ending => LogicalState::Unknown,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileRecord {
    consent: String,
    revision: Epoch,
    name: String,
    recipe: Recipe,
    enabled: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Operation {
    owner: PrincipalId,
    logical: LogicalSessionId,
    intent: String,
    generation: GenerationId,
    created: bool,
    recreated: bool,
}

impl Operation {
    fn intent(
        owner: &PrincipalId,
        creation: &Creation,
        create_only: bool,
        profile_revision: Option<Epoch>,
    ) -> Result<String, ControlError> {
        let bytes = serde_json::to_vec(&(owner, creation, create_only, profile_revision))
            .map_err(|_| ControlError::Storage)?;
        Ok(format!("{:x}", Sha256::digest(bytes)))
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct State {
    version: u8,
    issuance_epoch: Epoch,
    sessions: BTreeMap<LogicalSessionId, Record>,
    #[serde(default)]
    profiles: BTreeMap<LogicalSessionId, ProfileRecord>,
    operations: BTreeMap<OperationId, Operation>,
    last_generation: u128,
    #[serde(default)]
    namespace: Option<OperationId>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            version: 2,
            issuance_epoch: Epoch::new(1).expect("nonzero epoch"),
            sessions: BTreeMap::new(),
            profiles: BTreeMap::new(),
            operations: BTreeMap::new(),
            last_generation: 0,
            namespace: Some(OperationId::new()),
        }
    }
}

struct Transaction {
    directory: File,
    _lock: storage::UnlockOnDrop,
    state: State,
}

struct NativeAdmission<G> {
    _policy: G,
    _source: Option<crate::native_binding::SourceFence>,
}

impl Transaction {
    fn rotate_issuance(&mut self) -> Result<(), ControlError> {
        self.state.issuance_epoch = self
            .state
            .issuance_epoch
            .next()
            .map_err(|_| ControlError::Storage)?;
        self.state.operations.clear();
        self.save()
    }

    fn save(&self) -> Result<(), ControlError> {
        let bytes = serde_json::to_vec(&self.state).map_err(|_| ControlError::Storage)?;
        if bytes.len() > STATE_LIMIT {
            return Err(ControlError::Busy);
        }
        storage::replace_private(&self.directory, Path::new(STATE_FILE), &bytes)
            .map_err(storage_error)
    }
}

/// The helper path is install-owned local configuration, never a request field.
/// One private journal lock serializes all owners/logicals (stronger than the
/// required per-owner key); contention refuses without queued threads/tasks.
pub struct SessionControl {
    root: PathBuf,
    helper: PathBuf,
}

#[cfg(all(test, unix))]
mod end_confirmation_tests {
    use super::*;

    pub(super) fn observed_fixture() -> (
        storage::PrivateTestDirectory,
        SessionControl,
        PrincipalId,
        Target,
    ) {
        let directory = storage::private_test_directory();
        storage::private_directory(directory.path(), false).unwrap();
        let control = SessionControl {
            root: directory.path().into(),
            helper: directory.path().join("never-executed-helper"),
        };
        let owner = PrincipalId::new();
        let target = Target {
            logical: LogicalSessionId::new(),
            generation: GenerationId::new(1).unwrap(),
        };
        let record = Record {
            owner: owner.clone(),
            logical: target.logical.clone(),
            display_name: "controlled".into(),
            recipe: Recipe::default(),
            effective_recipe: Recipe::default(),
            lifetime: Lifetime::Persistent {},
            epoch: Epoch::new(1).unwrap(),
            revoked: false,
            name: native_slot(0),
            launch: OperationId::new(),
            generation: target.generation,
            fingerprint: "0".repeat(64),
            phase: Phase::Absent,
            identity: Some(Identity {
                pid: std::process::id(),
                endpoint: "controlled".into(),
            }),
            artifacts_retired: false,
            binding: None,
            profile_revision: None,
            profile_enabled: true,
        };
        let lease = DaemonLease {
            version: 1,
            name: record.name.clone(),
            generation: record.generation,
            revision: 1,
            lifetime: record.lifetime,
            temporary: None,
            deadline_ms: None,
            connected: false,
            stopped: true,
            remote_revoked: false,
            publication_paused: false,
            pending: None,
            last_attachment: None,
            grant: record.grant(),
            writer_epoch: Epoch::new(1).unwrap(),
            native_pid: Some(std::process::id()),
        };
        LeaseGuard::reserve(&control.root, target.generation)
            .unwrap()
            .create(&lease)
            .unwrap();
        let mut tx = control.transaction().unwrap();
        tx.state.last_generation = target.generation.get();
        tx.state.sessions.insert(target.logical.clone(), record);
        tx.save().unwrap();
        drop(tx);
        (directory, control, owner, target)
    }

    #[test]
    fn end_confirmation_requires_fresh_policy_without_storing_observation() {
        let (_directory, control, owner, target) = observed_fixture();
        for refusal in [
            ControlError::Unknown,
            ControlError::Busy,
            ControlError::Denied,
            ControlError::Revoked,
            ControlError::Stale,
        ] {
            assert_eq!(
                control.end(&owner, &target, |_| Err::<(), _>(refusal)),
                Err(refusal)
            );
        }
        assert_eq!(
            control.end(&owner, &target, |state| {
                assert_eq!(state.effect, Effect::End);
                assert_eq!(
                    state.grant.as_ref().unwrap().state,
                    LogicalState::Ended(target.generation)
                );
                assert!(state.issuance_epoch.is_some());
                let error = LeaseGuard::acquire(&control.root, target.generation)
                    .err()
                    .expect("End observation must retain the native lease fence");
                assert!(crate::lock_is_contended(&error));
                Ok(())
            }),
            Ok(EndOutcome::ObservedEnded)
        );
        assert_eq!(
            control.transaction().unwrap().state.sessions[&target.logical].state(),
            LogicalState::Absent
        );
        assert_eq!(
            LeaseGuard::acquire(&control.root, target.generation)
                .unwrap()
                .read()
                .unwrap()
                .grant
                .state,
            LogicalState::Absent
        );
    }

    fn ending_fixture() -> (
        storage::PrivateTestDirectory,
        SessionControl,
        PrincipalId,
        Target,
    ) {
        let fixture = observed_fixture();
        let (_directory, control, _owner, target) = &fixture;
        let mut tx = control.transaction().unwrap();
        let record = tx.state.sessions.get_mut(&target.logical).unwrap();
        record.phase = Phase::Ending;
        record.epoch = Epoch::new(3).unwrap();
        let native = record.native().unwrap();
        let fingerprint = record.fingerprint.clone();
        let guard = LeaseGuard::acquire(&control.root, target.generation).unwrap();
        let mut lease = guard.read().unwrap();
        lease.grant = record.grant();
        guard.replace(&mut lease).unwrap();
        drop(guard);
        tx.save().unwrap();
        drop(tx);
        let directory = storage::private_directory(&control.root, false).unwrap();
        // A released, exact native lifetime lease is the existing absence
        // proof. The still-live test process is not mistaken for a daemon.
        let _lifetime = storage::open_private_file(
            &directory,
            Path::new(&format!(
                "lease-{}-{}",
                native.pid, native.created_at_unix_ms
            )),
            true,
        )
        .unwrap();
        assert!(!detached::host_generation_state(&control.root, &native, &fingerprint).unwrap());
        fixture
    }

    #[test]
    fn end_completion_survives_real_native_registry_contention_after_stop() {
        let (_directory, control, owner, target) = ending_fixture();
        let tx = control.transaction().unwrap();
        let native = tx
            .state
            .sessions
            .get(&target.logical)
            .unwrap()
            .native()
            .unwrap();
        let before_operations = serde_json::to_value(&tx.state.operations).unwrap();
        drop(tx);
        let directory = storage::private_directory(&control.root, false).unwrap();
        let holder =
            storage::open_private_file(&directory, Path::new("registry.lock"), false).unwrap();
        fs2::FileExt::try_lock_exclusive(&holder).unwrap();
        let probe =
            storage::open_private_file(&directory, Path::new("registry.lock"), false).unwrap();
        assert!(crate::lock_is_contended(
            &fs2::FileExt::try_lock_shared(&probe).unwrap_err()
        ));
        drop(probe);
        let mut holder = Some(holder);
        let reads = std::cell::Cell::new(0);
        let authorizations = std::cell::Cell::new(0);
        let result = SessionControl::wait_for_end(
            Instant::now() + Duration::from_secs(2),
            &AtomicBool::new(false),
            || {
                reads.set(reads.get() + 1);
                let result = control.observe_end(&owner, &target, &mut |state| {
                    assert_eq!(state.effect, Effect::End);
                    assert_eq!(
                        state.grant.as_ref().unwrap().state,
                        LogicalState::Ended(target.generation)
                    );
                    authorizations.set(authorizations.get() + 1);
                    Ok(())
                });
                // Release only after the actual first protected-store read.
                drop(holder.take());
                result
            },
        );
        assert_eq!(result, Ok(EndOutcome::ObservedEnded));
        assert_eq!(reads.get(), 2);
        assert_eq!(authorizations.get(), 1);
        let tx = control.transaction().unwrap();
        assert_eq!(
            serde_json::to_value(&tx.state.operations).unwrap(),
            before_operations
        );
        let record = tx.state.sessions.get(&target.logical).unwrap();
        assert_eq!(record.phase, Phase::Absent);
        assert_eq!(record.epoch.get(), 4);
        assert_eq!(record.generation, target.generation);
        assert_eq!(record.native(), Some(native));
        assert!(
            LeaseGuard::acquire(&control.root, target.generation)
                .unwrap()
                .read()
                .unwrap()
                .stopped
        );
    }

    #[test]
    fn end_waits_for_exit_when_native_cleanup_precedes_process_exit() {
        let (_directory, control, owner, target) = ending_fixture();
        let tx = control.transaction().unwrap();
        let record = &tx.state.sessions[&target.logical];
        let native = record.native().unwrap();
        let fingerprint = record.fingerprint.clone();
        drop(tx);

        // The native daemon releases its lifetime lease, removes the file
        // and publishes the empty registry during cleanup, before exiting.
        // Use this process as the still-present PID to pin that exact window.
        let lifetime = control.root.join(format!(
            "lease-{}-{}",
            native.pid, native.created_at_unix_ms
        ));
        std::fs::remove_file(&lifetime).unwrap();
        let directory = storage::private_directory(&control.root, false).unwrap();
        storage::write_new_private(&directory, Path::new("registry.json"), b"{}").unwrap();
        assert!(crate::process_alive(native.pid));
        assert!(detached::host_generation_state(&control.root, &native, &fingerprint).is_err());

        let before = std::fs::read(control.root.join(STATE_FILE)).unwrap();
        let observe = || {
            control.observe_end(&owner, &target, &mut |_| -> Result<(), ControlError> {
                panic!("a still-present native PID must not authorize End completion")
            })
        };
        let cancelled = AtomicBool::new(false);
        let result = SessionControl::wait_for_end(
            Instant::now() + Duration::from_secs(2),
            &cancelled,
            || {
                let result = observe();
                assert_eq!(result, Err(ControlError::Busy));
                cancelled.store(true, Ordering::Release);
                result
            },
        );
        assert_eq!(result, Err(ControlError::Cancelled));

        // Only the observed cleanup shape can wait. An alias at the exact
        // lifetime path or a missing registry document must stay Unknown.
        std::os::unix::fs::symlink("never-follow-this", &lifetime).unwrap();
        assert_eq!(observe(), Err(ControlError::Unknown));
        std::fs::remove_file(control.root.join("registry.json")).unwrap();
        std::fs::remove_file(lifetime).unwrap();
        assert_eq!(observe(), Err(ControlError::Unknown));
        assert_eq!(
            std::fs::read(control.root.join(STATE_FILE)).unwrap(),
            before
        );
        let lease = LeaseGuard::acquire(&control.root, target.generation)
            .unwrap()
            .read()
            .unwrap();
        assert!(lease.stopped);
        assert_eq!(lease.grant.revision.get(), 3);
        assert_eq!(lease.grant.state, LogicalState::Unknown);
    }

    #[test]
    fn end_completion_registry_wait_keeps_deadline_cancellation_and_unknowns() {
        for case in [
            "cancel",
            "deadline",
            "malformed",
            "aliased_lock",
            "missing_lock",
        ] {
            let (_directory, control, owner, target) = ending_fixture();
            let before = std::fs::read(control.root.join(STATE_FILE)).unwrap();
            let directory = storage::private_directory(&control.root, false).unwrap();
            let holder =
                storage::open_private_file(&directory, Path::new("registry.lock"), false).unwrap();
            let busy = matches!(case, "cancel" | "deadline");
            if busy {
                fs2::FileExt::try_lock_exclusive(&holder).unwrap();
            } else if case == "malformed" {
                storage::write_new_private(&directory, Path::new("registry.json"), b"{").unwrap();
            } else {
                std::fs::remove_file(control.root.join("registry.lock")).unwrap();
                if case == "aliased_lock" {
                    std::os::unix::fs::symlink(
                        "never-follow-this",
                        control.root.join("registry.lock"),
                    )
                    .unwrap();
                }
            }
            let cancelled = AtomicBool::new(false);
            let reads = std::cell::Cell::new(0);
            let until = Instant::now() + Duration::from_secs(1);
            let result = SessionControl::wait_for_end(until, &cancelled, || {
                reads.set(reads.get() + 1);
                let result =
                    control.observe_end(&owner, &target, &mut |_| -> Result<(), ControlError> {
                        panic!("pending or unreadable native state cannot authorize End completion")
                    });
                if case == "cancel" {
                    assert_eq!(result, Err(ControlError::Busy));
                    cancelled.store(true, Ordering::Release);
                } else if case == "deadline" {
                    assert_eq!(result, Err(ControlError::Busy));
                    // Expire the original budget only after observing the
                    // real lock refusal; filesystem speed is irrelevant.
                    std::thread::sleep(until.saturating_duration_since(Instant::now()));
                }
                result
            });
            assert_eq!(
                result,
                Err(match case {
                    "cancel" => ControlError::Cancelled,
                    "deadline" => ControlError::CommittedButNotPublished,
                    _ => ControlError::Unknown,
                }),
                "{case}"
            );
            assert_eq!(reads.get(), 1, "{case}");
            assert_eq!(
                std::fs::read(control.root.join(STATE_FILE)).unwrap(),
                before
            );
            let lease = LeaseGuard::acquire(&control.root, target.generation)
                .unwrap()
                .read()
                .unwrap();
            assert!(lease.stopped);
            assert_eq!(lease.grant.revision.get(), 3);
            assert_eq!(lease.grant.state, LogicalState::Unknown);
            if case == "missing_lock" {
                assert!(!control.root.join("registry.lock").exists());
            }
        }
    }

    #[test]
    fn end_completion_cancel_deadline_and_final_authority_do_not_reissue_stop() {
        for case in [
            "cancel_before",
            "expired",
            "cancel_final",
            "revoked_final",
            "gone",
        ] {
            let (_directory, control, owner, target) = observed_fixture();
            let before = std::fs::read(control.root.join(STATE_FILE)).unwrap();
            let cancelled = AtomicBool::new(case == "cancel_before");
            let calls = std::cell::Cell::new(0);
            let result = control.end_until(
                &owner,
                &target,
                Instant::now()
                    + if case == "expired" {
                        Duration::ZERO
                    } else {
                        Duration::from_secs(1)
                    },
                &cancelled,
                |state| {
                    calls.set(calls.get() + 1);
                    assert_eq!(state.effect, Effect::End);
                    assert_eq!(
                        state.grant.as_ref().unwrap().state,
                        LogicalState::Ended(target.generation)
                    );
                    if case == "cancel_final" {
                        cancelled.store(true, Ordering::Release);
                    }
                    if case == "revoked_final" {
                        return Err(ControlError::Revoked);
                    }
                    Ok(())
                },
            );
            assert_eq!(
                result,
                match case {
                    "cancel_before" | "cancel_final" => Err(ControlError::Cancelled),
                    "expired" => Err(ControlError::CommittedButNotPublished),
                    "revoked_final" => Err(ControlError::Revoked),
                    _ => Ok(EndOutcome::ObservedEnded),
                }
            );
            assert_eq!(
                calls.get(),
                usize::from(!matches!(case, "cancel_before" | "expired"))
            );
            assert_eq!(
                std::fs::read(control.root.join(STATE_FILE)).unwrap(),
                before
            );
        }
    }

    #[test]
    fn end_completion_observation_requires_exact_stopped_lease_and_fresh_permission() {
        for case in [
            "gone",
            "foreign",
            "replaced",
            "revoked",
            "missing_identity",
            "retired",
            "not_stopped",
            "busy",
            "permission_off",
        ] {
            let (_directory, control, mut owner, mut target) = observed_fixture();
            let mut tx = control.transaction().unwrap();
            let record = tx.state.sessions.get_mut(&target.logical).unwrap();
            match case {
                "foreign" => owner = PrincipalId::new(),
                "replaced" => target.generation = GenerationId::new(2).unwrap(),
                "revoked" => record.revoked = true,
                "missing_identity" => record.identity = None,
                "retired" => record.artifacts_retired = true,
                "not_stopped" => {
                    let guard = LeaseGuard::acquire(&control.root, target.generation).unwrap();
                    let mut lease = guard.read().unwrap();
                    lease.stopped = false;
                    guard.replace(&mut lease).unwrap();
                }
                _ => {}
            }
            tx.save().unwrap();
            drop(tx);
            let held = (case == "busy")
                .then(|| LeaseGuard::acquire(&control.root, target.generation).unwrap());
            let result = control.observe_end(&owner, &target, &mut |_| {
                if case == "permission_off" {
                    Err(ControlError::Denied)
                } else {
                    Ok(())
                }
            });
            assert_eq!(
                result,
                match case {
                    "gone" => Ok(true),
                    "foreign" | "permission_off" => Err(ControlError::Denied),
                    "replaced" => Err(ControlError::Stale),
                    "revoked" => Err(ControlError::Revoked),
                    "busy" => Err(ControlError::Busy),
                    _ => Err(ControlError::Unknown),
                },
                "{case}"
            );
            drop(held);
        }
    }

    #[test]
    fn end_completion_wait_observes_only_and_bounds_pending_busy_and_cancellation() {
        for case in ["gone", "cancel", "deadline", "fatal", "replaced", "revoked"] {
            let (_directory, control, owner, target) = observed_fixture();
            let cancelled = AtomicBool::new(false);
            let reads = std::cell::Cell::new(0);
            let until = Instant::now()
                + if case == "deadline" {
                    Duration::from_millis(1)
                } else {
                    Duration::from_secs(1)
                };
            let result = SessionControl::wait_for_end(until, &cancelled, || {
                reads.set(reads.get() + 1);
                // No catalog or native lease may remain held between reads.
                let mut tx = control.transaction().unwrap();
                let lease = LeaseGuard::acquire(&control.root, target.generation).unwrap();
                drop(lease);
                if reads.get() == 1 {
                    drop(tx);
                    if case == "cancel" {
                        cancelled.store(true, Ordering::Release);
                    }
                    return Ok(false);
                }
                if reads.get() == 2 && case == "gone" {
                    return Err(ControlError::Busy);
                }
                if case == "replaced" {
                    tx.state
                        .sessions
                        .get_mut(&target.logical)
                        .unwrap()
                        .generation = GenerationId::new(2).unwrap();
                    tx.state.last_generation = 2;
                    tx.save().unwrap();
                }
                if case == "revoked" {
                    tx.state.sessions.get_mut(&target.logical).unwrap().revoked = true;
                    tx.save().unwrap();
                }
                drop(tx);
                if case == "fatal" {
                    return Err(ControlError::Unknown);
                }
                control.observe_end(&owner, &target, &mut |_| Ok(()))
            });
            assert_eq!(
                result,
                match case {
                    "gone" => Ok(EndOutcome::ObservedEnded),
                    "cancel" => Err(ControlError::Cancelled),
                    "deadline" => Err(ControlError::CommittedButNotPublished),
                    "fatal" => Err(ControlError::Unknown),
                    "replaced" => Err(ControlError::Stale),
                    _ => Err(ControlError::Revoked),
                },
                "{case}"
            );
            assert_eq!(
                reads.get(),
                match case {
                    "gone" => 3,
                    "cancel" | "deadline" => 1,
                    _ => 2,
                }
            );
        }
    }

    fn unpublished_fixture() -> (
        storage::PrivateTestDirectory,
        SessionControl,
        PrincipalId,
        Target,
    ) {
        let result = observed_fixture();
        let (_, control, _, target) = &result;
        let mut tx = control.transaction().unwrap();
        tx.state.profiles.insert(
            target.logical.clone(),
            ProfileRecord {
                consent: "11111111-1111-4111-8111-111111111111".into(),
                revision: Epoch::new(1).unwrap(),
                name: "Local".into(),
                recipe: Recipe::default(),
                enabled: false,
            },
        );
        let record = tx.state.sessions.get_mut(&target.logical).unwrap();
        record.profile_revision = Some(Epoch::new(1).unwrap());
        record.profile_enabled = false;
        let guard = LeaseGuard::acquire(&control.root, target.generation).unwrap();
        let mut lease = guard.read().unwrap();
        lease.stopped = false;
        lease.remote_revoked = true;
        lease.publication_paused = false;
        lease.grant = record.grant();
        guard.replace(&mut lease).unwrap();
        tx.save().unwrap();
        drop(guard);
        drop(tx);
        result
    }

    #[test]
    fn profile_publication_no_effect_requires_both_sides_without_writes() {
        let (_directory, control, _owner, target) = unpublished_fixture();
        let identity = control.transaction().unwrap().state.sessions[&target.logical]
            .native()
            .unwrap();
        let logical = LogicalSessionId::new();
        let bytes = std::fs::read(control.root.join(STATE_FILE)).unwrap();
        let mut calls = 0;
        assert_eq!(
            control.profile_publication_no_effect(
                &target.logical,
                &control.root,
                &identity,
                || {
                    calls += 1;
                    Ok(true)
                }
            ),
            Ok(false)
        );
        assert_eq!(
            calls, 0,
            "catalog conflict must not probe or mutate a source"
        );
        assert_eq!(
            control.profile_publication_no_effect(&logical, &control.root, &identity, || {
                calls += 1;
                Err(ControlError::Unknown)
            }),
            Err(ControlError::Unknown)
        );
        assert_eq!(calls, 1);
        assert_eq!(
            control.profile_publication_no_effect(&logical, &control.root, &identity, || Ok(false)),
            Ok(false)
        );
        assert_eq!(
            control.profile_publication_no_effect(&logical, &control.root, &identity, || Ok(true)),
            Ok(true)
        );
        assert_eq!(bytes, std::fs::read(control.root.join(STATE_FILE)).unwrap());
        let absent = storage::private_test_directory();
        let empty = SessionControl::retained_namespace(absent.path()).unwrap();
        assert_eq!(
            empty.profile_publication_no_effect(&logical, &control.root, &identity, || Ok(false)),
            Ok(false)
        );
        assert!(!absent.path().join(STATE_FILE).exists());
        let directory = storage::private_directory(absent.path(), false).unwrap();
        storage::write_new_private(&directory, Path::new(STATE_FILE), b"corrupt").unwrap();
        assert_eq!(
            empty.profile_publication_no_effect(&logical, &control.root, &identity, || panic!(
                "corruption cannot probe or authorize effects"
            )),
            Err(ControlError::Storage)
        );
    }

    #[test]
    fn publication_reenable_only_clears_exact_known_off_grant() {
        for mutation in 0..7 {
            let (_root, control, owner, target) = unpublished_fixture();
            if mutation == 1 {
                control.revoke_local(&owner, &target.logical).unwrap();
            }
            if mutation == 3 {
                let mut tx = control.transaction().unwrap();
                tx.state.sessions.get_mut(&target.logical).unwrap().identity = None;
                tx.save().unwrap();
            }
            if mutation == 4 {
                let guard = LeaseGuard::acquire(&control.root, target.generation).unwrap();
                let mut lease = guard.read().unwrap();
                lease.native_pid = Some(std::process::id() + 1000);
                guard.replace(&mut lease).unwrap();
            }
            if mutation == 5 {
                let guard = LeaseGuard::acquire(&control.root, target.generation).unwrap();
                let mut lease = guard.read().unwrap();
                lease.stopped = true;
                lease.publication_paused = false;
                guard.replace(&mut lease).unwrap();
            }
            if mutation == 6 {
                let mut tx = control.transaction().unwrap();
                tx.state.sessions.get_mut(&target.logical).unwrap().phase = Phase::Ending;
                tx.save().unwrap();
            }
            if mutation == 2 {
                let guard = LeaseGuard::acquire(&control.root, target.generation).unwrap();
                let mut lease = guard.read().unwrap();
                lease.grant.revision = lease.grant.revision.next().unwrap();
                guard.replace(&mut lease).unwrap();
            }
            let result = control.set_profile(
                target.logical.clone(),
                "11111111-1111-4111-8111-111111111111",
                "Local",
                Recipe::default(),
                true,
            );
            match mutation {
                0 => {
                    result.unwrap();
                }
                1 => assert_eq!(result, Err(ControlError::Revoked)),
                _ => assert_eq!(result, Err(ControlError::Unknown)),
            }
            let guard = LeaseGuard::acquire(&control.root, target.generation).unwrap();
            let lease = guard.read().unwrap();
            assert_eq!(lease.grant.remote_access, mutation == 0);
            assert_eq!(lease.remote_revoked, mutation != 0);
        }
    }

    #[test]
    fn end_confirmation_refuses_foreign_revoked_replaced_unbound_retired_or_missing_records() {
        for field in 0..6 {
            let (_directory, control, mut owner, mut target) = observed_fixture();
            let mut tx = control.transaction().unwrap();
            let record = tx.state.sessions.get_mut(&target.logical).unwrap();
            let expected = match field {
                0 => {
                    owner = PrincipalId::new();
                    ControlError::Denied
                }
                1 => {
                    record.revoked = true;
                    ControlError::Revoked
                }
                2 => {
                    target.generation = GenerationId::new(2).unwrap();
                    ControlError::Stale
                }
                3 => {
                    record.identity = None;
                    ControlError::Unknown
                }
                4 => {
                    record.artifacts_retired = true;
                    ControlError::Unknown
                }
                _ => {
                    tx.state.sessions.remove(&target.logical);
                    ControlError::Denied
                }
            };
            tx.save().unwrap();
            drop(tx);
            assert_eq!(
                control.end(&owner, &target, |_| -> Result<(), ControlError> {
                    panic!("an unproved generation must not reach End admission");
                }),
                Err(expected)
            );
        }
    }

    const PROFILE_CONSENT: &str = "11111111-1111-4111-8111-111111111111";

    #[test]
    fn profile_export_waits_for_catalog_and_lease_acquisition_without_replacing_generation() {
        for catalog in [true, false] {
            let (_directory, control, _owner, target) = unpublished_fixture();
            let before = control.transaction().unwrap().state.sessions[&target.logical].clone();
            let lock_name = if catalog {
                "host-sessions.lock".to_owned()
            } else {
                format!("host-daemon-{}.lock", target.generation.get())
            };
            let held = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(control.root.join(lock_name))
                .unwrap();
            FileExt::try_lock_exclusive(&held).unwrap();
            assert_eq!(
                control.set_profile(
                    target.logical.clone(),
                    PROFILE_CONSENT,
                    "Local",
                    Recipe::default(),
                    true
                ),
                Err(ControlError::Busy),
                "ordinary callers remain fail-fast"
            );
            let release = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                drop(held);
            });
            let revision = control
                .set_profile_until(
                    target.logical.clone(),
                    PROFILE_CONSENT,
                    "Local",
                    Recipe::default(),
                    true,
                    Instant::now() + Duration::from_secs(1),
                    || true,
                )
                .unwrap();
            release.join().unwrap();
            let after = control.transaction().unwrap().state.sessions[&target.logical].clone();
            assert_eq!(
                before
                    .identity
                    .as_ref()
                    .map(|identity| (identity.pid, &identity.endpoint)),
                after
                    .identity
                    .as_ref()
                    .map(|identity| (identity.pid, &identity.endpoint))
            );
            assert_eq!(before.generation, after.generation);
            assert_eq!(
                serde_json::to_value(&before.binding).unwrap(),
                serde_json::to_value(&after.binding).unwrap()
            );
            assert!(after.profile_enabled);
            assert_eq!(after.profile_revision, Some(revision));
        }
    }

    #[test]
    fn profile_export_acquisition_expiry_cancel_and_refusal_leave_records_unchanged() {
        for catalog in [true, false] {
            let (_directory, control, _owner, target) = unpublished_fixture();
            let journal = std::fs::read(control.root.join(STATE_FILE)).unwrap();
            let lease_path = control
                .root
                .join(format!("host-daemon-{}.json", target.generation.get()));
            let lease = std::fs::read(&lease_path).unwrap();
            let held = if catalog {
                control.transaction().unwrap()._lock
            } else {
                let directory = storage::private_directory(&control.root, false).unwrap();
                let lock = storage::open_private_file(
                    &directory,
                    Path::new(&format!("host-daemon-{}.lock", target.generation.get())),
                    false,
                )
                .unwrap();
                FileExt::try_lock_exclusive(&lock).unwrap();
                storage::UnlockOnDrop(lock)
            };
            let deadline = Instant::now() + Duration::from_millis(20);
            assert_eq!(
                control.set_profile_until(
                    target.logical.clone(),
                    PROFILE_CONSENT,
                    "Local",
                    Recipe::default(),
                    true,
                    deadline,
                    || true,
                ),
                Err(ControlError::Busy)
            );
            assert_eq!(
                control.set_profile_until(
                    target.logical.clone(),
                    PROFILE_CONSENT,
                    "Local",
                    Recipe::default(),
                    true,
                    Instant::now() + Duration::from_secs(1),
                    || false,
                ),
                Err(ControlError::Cancelled)
            );
            drop(held);
            assert_eq!(
                control.set_profile_until(
                    target.logical.clone(),
                    "22222222-2222-4222-8222-222222222222",
                    "Local",
                    Recipe::default(),
                    true,
                    Instant::now() + Duration::from_secs(1),
                    || true,
                ),
                Err(ControlError::Denied)
            );
            assert_eq!(
                std::fs::read(control.root.join(STATE_FILE)).unwrap(),
                journal
            );
            assert_eq!(std::fs::read(lease_path).unwrap(), lease);
        }
    }

    #[test]
    fn profile_export_checks_deadline_after_successful_acquisition_and_current_callback() {
        let deadline = Instant::now() + Duration::from_millis(20);
        let calls = std::cell::Cell::new(0);
        let acquired = std::cell::Cell::new(0);
        assert_eq!(
            SessionControl::profile_acquisition(
                Some(deadline),
                &mut || {
                    calls.set(calls.get() + 1);
                    if calls.get() == 2 {
                        std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
                    }
                    true
                },
                || {
                    acquired.set(acquired.get() + 1);
                    Ok(())
                }
            ),
            Err(ControlError::Busy)
        );
        assert_eq!(
            acquired.get(),
            1,
            "successful acquisition is never replayed"
        );
    }

    #[test]
    fn profile_export_rechecks_lease_acquisition_before_any_effect() {
        for cancel in [true, false] {
            let (_directory, control, _owner, target) = unpublished_fixture();
            let journal = std::fs::read(control.root.join(STATE_FILE)).unwrap();
            let lease_path = control
                .root
                .join(format!("host-daemon-{}.json", target.generation.get()));
            let lease = std::fs::read(&lease_path).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            let result = control.set_profile_until(
                target.logical.clone(),
                PROFILE_CONSENT,
                "Local",
                Recipe::default(),
                true,
                deadline,
                || {
                    match LeaseGuard::acquire(&control.root, target.generation) {
                        Ok(_) => true,
                        Err(error) => {
                            assert!(crate::lock_is_contended(&error));
                            // This callback now runs under the newly acquired lease.
                            if !cancel {
                                std::thread::sleep(
                                    deadline.saturating_duration_since(Instant::now()),
                                );
                            }
                            !cancel
                        }
                    }
                },
            );
            assert_eq!(
                result,
                Err(if cancel {
                    ControlError::Cancelled
                } else {
                    ControlError::Busy
                })
            );
            assert_eq!(
                std::fs::read(control.root.join(STATE_FILE)).unwrap(),
                journal
            );
            assert_eq!(std::fs::read(lease_path).unwrap(), lease);
        }
    }

    #[test]
    fn profile_export_completes_one_save_after_grant_even_if_cancelled_or_expired() {
        let (_directory, control, _owner, target) = unpublished_fixture();
        let current = std::cell::Cell::new(true);
        let saves = std::cell::Cell::new(0);
        let deadline = Instant::now() + Duration::from_secs(5);
        let revision = control
            .set_profile_using(
                target.logical.clone(),
                PROFILE_CONSENT,
                "Local",
                Recipe::default(),
                true,
                Some(deadline),
                || current.get(),
                |tx| {
                    saves.set(saves.get() + 1);
                    assert!(
                        !LeaseGuard::acquire(&control.root, target.generation)
                            .unwrap()
                            .read()
                            .unwrap()
                            .remote_revoked
                    );
                    current.set(false);
                    std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
                    tx.save()
                },
            )
            .unwrap();
        assert_eq!(saves.get(), 1);
        assert_eq!(
            control
                .profile_status(&target.logical, PROFILE_CONSENT)
                .unwrap(),
            Some((revision, true))
        );
    }

    #[test]
    fn profile_export_busy_after_grant_effect_is_returned_without_replay() {
        let (_directory, control, _owner, target) = unpublished_fixture();
        let journal = std::fs::read(control.root.join(STATE_FILE)).unwrap();
        let saves = std::cell::Cell::new(0);
        assert_eq!(
            control.set_profile_using(
                target.logical.clone(),
                PROFILE_CONSENT,
                "Local",
                Recipe::default(),
                true,
                Some(Instant::now() + Duration::from_secs(1)),
                || true,
                |_| {
                    saves.set(saves.get() + 1);
                    let lease = LeaseGuard::acquire(&control.root, target.generation)
                        .unwrap()
                        .read()
                        .unwrap();
                    assert!(
                        !lease.remote_revoked,
                        "grant effect preceded this save refusal"
                    );
                    Err(ControlError::Busy)
                },
            ),
            Err(ControlError::Busy)
        );
        assert_eq!(saves.get(), 1);
        assert_eq!(
            std::fs::read(control.root.join(STATE_FILE)).unwrap(),
            journal
        );
        assert!(
            !LeaseGuard::acquire(&control.root, target.generation)
                .unwrap()
                .read()
                .unwrap()
                .remote_revoked
        );
    }

    #[test]
    fn committed_grant_sync_waits_out_bounded_daemon_lease_contention() {
        let (_directory, control, _owner, target) = observed_fixture();
        let mut record = control.transaction().unwrap().state.sessions[&target.logical].clone();
        record.epoch = record.epoch.next().unwrap();
        let held = LeaseGuard::acquire(&control.root, target.generation).unwrap();
        assert_eq!(
            control.sync_grant(&mut record.clone()),
            Err(ControlError::Busy)
        );
        assert_eq!(
            control.sync_grant_contended(&mut record.clone(), Instant::now(), None),
            Err(ControlError::Busy),
            "contention outlasting the bound is still reported"
        );
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            drop(held);
        });
        assert_eq!(
            control.sync_grant_contended(
                &mut record,
                Instant::now() + Duration::from_secs(5),
                None
            ),
            Ok(())
        );
        release.join().unwrap();
        let lease = LeaseGuard::acquire(&control.root, target.generation)
            .unwrap()
            .read()
            .unwrap();
        assert!(same_grant(&lease.grant, &record.grant()));
    }

    #[test]
    fn end_confirmation_refuses_contended_or_corrupt_native_lease() {
        let (_directory, control, owner, target) = observed_fixture();
        let guard = LeaseGuard::acquire(&control.root, target.generation).unwrap();
        assert_eq!(
            control.end(&owner, &target, |_| Ok(())),
            Err(ControlError::Busy)
        );
        drop(guard);
        let directory = storage::private_directory(&control.root, false).unwrap();
        storage::replace_private(&directory, Path::new("host-daemon-1.json"), b"invalid").unwrap();
        assert_eq!(
            control.end(&owner, &target, |_| Ok(())),
            Err(ControlError::Unknown)
        );
    }
}

impl SessionControl {
    /// Binding/observation only: this handle cannot create or recreate shells.
    pub fn existing_only(root: &Path) -> Result<Self, ControlError> {
        if !root.is_absolute() {
            return Err(ControlError::Invalid);
        }
        detached::prepare_native_runtime(root).map_err(|_| ControlError::Storage)?;
        Ok(Self {
            root: root.into(),
            helper: PathBuf::new(),
        })
    }

    /// Lazy non-launching handle. No filesystem effects; trusted composition
    /// must gate namespace initialization with current protected consent.
    pub fn retained_namespace(root: &Path) -> Result<Self, ControlError> {
        if !root.is_absolute() {
            return Err(ControlError::Invalid);
        }
        Ok(Self {
            root: root.into(),
            helper: PathBuf::new(),
        })
    }

    pub fn open(root: &Path) -> Result<Self, ControlError> {
        let helper =
            crate::daemon_executable_for_root(Some(root)).map_err(|_| ControlError::Storage)?;
        Self::with_helper(root, &helper)
    }

    /// Explicit install/test seam. The caller must verify the installed helper
    /// exactly as for ordinary native launches. Never accept this path remotely.
    pub fn with_helper(root: &Path, helper: &Path) -> Result<Self, ControlError> {
        if !root.is_absolute() || !helper.is_absolute() || !helper.is_file() {
            return Err(ControlError::Invalid);
        }
        detached::prepare_native_runtime(root).map_err(|_| ControlError::Storage)?;
        Ok(Self {
            root: root.into(),
            helper: helper.into(),
        })
    }

    fn transaction(&self) -> Result<Transaction, ControlError> {
        self.transaction_with_initialization(true)?
            .ok_or(ControlError::Storage)
    }

    fn transaction_with_initialization(
        &self,
        initialize: bool,
    ) -> Result<Option<Transaction>, ControlError> {
        self.transaction_acquiring(initialize, |lock| {
            FileExt::try_lock_exclusive(lock).map_err(storage_error)
        })
    }

    fn profile_fence(
        deadline: Option<Instant>,
        is_current: &mut impl FnMut() -> bool,
    ) -> Result<(), ControlError> {
        if !is_current() {
            return Err(ControlError::Cancelled);
        }
        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(ControlError::Busy);
        }
        Ok(())
    }

    // Export opts in to acquisition waits. All record I/O after acquisition runs once.
    fn profile_acquisition<T>(
        deadline: Option<Instant>,
        is_current: &mut impl FnMut() -> bool,
        mut acquire: impl FnMut() -> Result<T, ControlError>,
    ) -> Result<T, ControlError> {
        loop {
            Self::profile_fence(deadline, is_current)?;
            match acquire() {
                Err(ControlError::Busy) if deadline.is_some() => {
                    let remaining = deadline.unwrap().saturating_duration_since(Instant::now());
                    std::thread::sleep(Duration::from_millis(5).min(remaining));
                }
                result => {
                    let acquired = result?;
                    Self::profile_fence(deadline, is_current)?;
                    return Ok(acquired);
                }
            }
        }
    }

    fn profile_transaction(
        &self,
        initialize: bool,
        deadline: Option<Instant>,
        is_current: &mut impl FnMut() -> bool,
    ) -> Result<Option<Transaction>, ControlError> {
        let tx = self.transaction_acquiring(initialize, |lock| {
            Self::profile_acquisition(deadline, is_current, || {
                FileExt::try_lock_exclusive(lock).map_err(storage_error)
            })
        })?;
        Self::profile_fence(deadline, is_current)?;
        Ok(tx)
    }

    fn transaction_acquiring(
        &self,
        initialize: bool,
        acquire: impl FnOnce(&std::fs::File) -> Result<(), ControlError>,
    ) -> Result<Option<Transaction>, ControlError> {
        self.transaction_acquiring_checked(initialize, acquire, |_, _| Ok(()))
    }

    fn transaction_acquiring_checked(
        &self,
        initialize: bool,
        acquire: impl FnOnce(&std::fs::File) -> Result<(), ControlError>,
        check: impl FnOnce(&State, bool) -> Result<(), ControlError>,
    ) -> Result<Option<Transaction>, ControlError> {
        let directory = match storage::private_directory(&self.root, false) {
            Ok(directory) => directory,
            Err(error) if !initialize && error.kind() == io::ErrorKind::NotFound => {
                return Ok(None);
            }
            Err(error) => return Err(storage_error(error)),
        };
        let (lock, initialized) =
            match storage::open_private_file(&directory, Path::new("host-sessions.lock"), false) {
                Ok(file) => (file, false),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    // A missing half of an existing journal is not a new
                    // namespace. Never reset issuance or split a live lock.
                    match storage::read_private(&directory, Path::new(STATE_FILE), STATE_LIMIT) {
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {
                            if !initialize {
                                return match storage::read_private(
                                    &directory,
                                    Path::new("host-binding-namespace.json"),
                                    256,
                                ) {
                                    Err(error) if error.kind() == io::ErrorKind::NotFound => {
                                        Ok(None)
                                    }
                                    _ => Err(ControlError::Storage),
                                };
                            }
                        }
                        _ => return Err(ControlError::Storage),
                    }
                    match storage::open_private_file(
                        &directory,
                        Path::new("host-sessions.lock"),
                        true,
                    ) {
                        Ok(file) => (file, true),
                        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (
                            storage::open_private_file(
                                &directory,
                                Path::new("host-sessions.lock"),
                                false,
                            )
                            .map_err(storage_error)?,
                            false,
                        ),
                        Err(error) => return Err(storage_error(error)),
                    }
                }
                Err(error) => return Err(storage_error(error)),
            };
        acquire(&lock)?;
        let lock = storage::UnlockOnDrop(lock);
        let state = match storage::read_private(&directory, Path::new(STATE_FILE), STATE_LIMIT) {
            Ok(bytes) => {
                serde_json::from_slice::<State>(&bytes).map_err(|_| ControlError::Storage)?
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound && initialized => {
                State::default()
            }
            Err(error) => return Err(storage_error(error)),
        };
        match storage::read_private(&directory, Path::new("host-binding-namespace.json"), 256) {
            Ok(bytes)
                if state.namespace.as_ref().is_some_and(|namespace| {
                    serde_json::from_slice::<OperationId>(&bytes).ok().as_ref() == Some(namespace)
                }) => {}
            Err(error)
                if error.kind() == io::ErrorKind::NotFound
                    && !state
                        .sessions
                        .values()
                        .any(|record| record.binding.is_some()) => {}
            _ => return Err(ControlError::Storage),
        }
        if state.version != 2
            || state.sessions.len() > MAX_SESSIONS
            || state.profiles.len() > MAX_SESSIONS
            || state.operations.len() > MAX_IDEMPOTENCY_RECORDS
            || state.last_generation > u64::MAX as u128
        {
            return Err(ControlError::Storage);
        }
        for (logical, record) in &state.sessions {
            if logical != &record.logical
                || (record.binding.is_none()
                    && !(0..MAX_SESSIONS).any(|slot| record.name == native_slot(slot)))
                || record.binding.as_ref().is_some_and(|binding| {
                    binding.binding.validate().is_err()
                        || binding.binding.logical != record.logical
                        || Some(&binding.binding.namespace) != state.namespace.as_ref()
                        || binding.binding.control_root != self.root
                        || binding.binding.principal != record.owner
                        || binding.binding.operation != record.launch
                        || binding.binding.spawn_fingerprint != record.fingerprint
                        || binding.binding.issuance_epoch.get() > state.issuance_epoch.get()
                        || binding.acknowledged && !binding.lease_reserved
                        || binding.activated && !binding.acknowledged
                        || binding.released && !record.revoked
                        || !binding.activated && !record.revoked
                        || !record.revoked && record.epoch.get() < 2
                        || binding.binding.identity.name != record.name
                        || binding.binding.identity.created_at_unix_ms != record.generation.get()
                        || record.native().as_ref() != Some(&binding.binding.identity)
                        || record.lifetime != (Lifetime::Persistent {})
                })
                || record.recipe.validate().is_err()
                || record.effective_recipe.validate().is_err()
                || record.lifetime.validate().is_err()
                || matches!(record.phase, Phase::Running) && record.identity.is_none()
                || record.artifacts_retired && !matches!(record.phase, Phase::Absent)
                || record.generation.get() > state.last_generation
                || match record.profile_revision {
                    Some(revision) => state.profiles.get(logical).is_none_or(|profile| {
                        profile.revision != revision || profile.enabled != record.profile_enabled
                    }),
                    None => state.profiles.contains_key(logical) || !record.profile_enabled,
                }
            {
                return Err(ControlError::Storage);
            }
            if state
                .sessions
                .values()
                .map(|record| (record.root(&self.root), &record.name))
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != state.sessions.len()
                || state
                    .sessions
                    .values()
                    .map(|record| (record.root(&self.root), record.generation.get()))
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    != state.sessions.len()
            {
                return Err(ControlError::Storage);
            }
        }
        if state.profiles.iter().any(|(logical, profile)| {
            !valid_profile_consent(&profile.consent)
                || profile.name.is_empty()
                || profile.name.len() > 128
                || profile.name.chars().any(char::is_control)
                || profile.recipe.validate().is_err()
                || state.sessions.get(logical).is_some_and(|record| {
                    record.profile_revision.is_none()
                        || record.profile_revision != Some(profile.revision)
                        || record.profile_enabled != profile.enabled
                })
        }) {
            return Err(ControlError::Storage);
        }
        if state.operations.values().any(|operation| {
            operation.intent.len() != 64
                || !operation
                    .intent
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit())
                || operation.generation.get() > state.last_generation
                || state
                    .sessions
                    .get(&operation.logical)
                    .is_none_or(|record| record.owner != operation.owner)
                || operation.recreated && !operation.created
        }) {
            return Err(ControlError::Storage);
        }
        check(&state, initialized)?;
        let tx = Transaction {
            directory,
            _lock: lock,
            state,
        };
        if initialized {
            tx.save()?;
        }
        Ok(Some(tx))
    }

    fn admission<G>(
        record: Option<&Record>,
        owner: &PrincipalId,
        effect: Effect,
        admit: &mut impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<NativeAdmission<G>, ControlError> {
        if record.is_some_and(|record| &record.owner != owner) {
            return Err(ControlError::Denied);
        }
        let source = record
            .and_then(|record| record.binding.as_ref())
            .map(|imported| Self::binding_source(&imported.binding))
            .transpose()?;
        let guard = Self::policy_admission(record, owner, effect, admit)?;
        Ok(NativeAdmission {
            _policy: guard,
            _source: source,
        })
    }

    fn policy_admission<G>(
        record: Option<&Record>,
        owner: &PrincipalId,
        effect: Effect,
        admit: &mut impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<G, ControlError> {
        if record.is_some_and(|record| &record.owner != owner) {
            return Err(ControlError::Denied);
        }
        let state = AdmissionState {
            grant: record.map(Record::grant),
            grant_epoch: record.map(|record| record.epoch),
            effect,
            issuance_epoch: None,
        };
        let guard = admit(&state)?;
        if record.is_some_and(|record| record.revoked || !record.profile_enabled) {
            return Err(ControlError::Revoked);
        }
        Ok(guard)
    }

    fn readmit_attachment_publication_until<G>(
        deadline: Instant,
        mut readmit: impl FnMut() -> Result<G, ControlError>,
    ) -> Result<G, ControlError> {
        loop {
            if Instant::now() >= deadline {
                return Err(ControlError::Busy);
            }
            match readmit() {
                Err(ControlError::Busy) => std::thread::sleep(
                    Duration::from_millis(5)
                        .min(deadline.saturating_duration_since(Instant::now())),
                ),
                result => return result,
            }
        }
    }

    fn binding_source(
        binding: &crate::native_binding::Binding,
    ) -> Result<crate::native_binding::SourceFence, ControlError> {
        match binding.source_fence() {
            Ok(guard) => Ok(guard),
            Err(error) if crate::lock_is_contended(&error) => Err(ControlError::Busy),
            // Private sources have no legacy consent receipt whose loss means
            // revocation. Failed proof stays unavailable; only exact protected
            // reduction may revoke/release its retained grant.
            Err(_) if !binding.source_authority.is_legacy() => Err(ControlError::Unknown),
            Err(_) => {
                let generation = GenerationId::new(binding.identity.created_at_unix_ms)
                    .map_err(|_| ControlError::Invalid)?;
                let guard = LeaseGuard::acquire(&binding.runtime_root, generation)
                    .map_err(storage_error)?;
                let mut lease = guard.read().map_err(storage_error)?;
                if lease.name != binding.identity.name
                    || lease.native_pid != Some(binding.identity.pid)
                    || lease.grant.logical != binding.logical
                    || lease.grant.owner != binding.principal
                {
                    return Err(ControlError::Unknown);
                }
                if !lease.remote_revoked || lease.grant.revision.get() == 1 {
                    lease.remote_revoked = true;
                    lease.publication_paused = false;
                    lease.pending = None;
                    lease.grant.remote_access = false;
                    lease.grant.state = LogicalState::Revoked;
                    lease.grant.revision = lease
                        .grant
                        .revision
                        .next()
                        .map_err(|_| ControlError::Storage)?;
                    guard.replace(&mut lease).map_err(storage_error)?;
                }
                Err(ControlError::Revoked)
            }
        }
    }

    fn reconcile(&self, record: &mut Record) -> Result<(), ControlError> {
        self.reconcile_observation(record, false)
    }

    fn reconcile_observation(
        &self,
        record: &mut Record,
        end_observation: bool,
    ) -> Result<(), ControlError> {
        if record.revoked || record.artifacts_retired {
            return Ok(());
        }
        let guard = LeaseGuard::acquire(record.root(&self.root), record.generation)
            .map_err(storage_error)?;
        let lease = guard.read().map_err(|_| ControlError::Unknown)?;
        if !record.lease_matches(&lease) {
            return Err(ControlError::Unknown);
        }
        if record
            .binding
            .as_ref()
            .is_some_and(|binding| binding.activated)
            && !record.revoked
            && lease.remote_revoked
            && lease.grant.revision.get() == 1
        {
            return Err(ControlError::Busy);
        }
        if lease.remote_revoked && !record.known_publication_off(&lease) {
            record.revoked = true;
            if lease.grant.revision.get() > record.epoch.get() {
                record.epoch = lease.grant.revision;
            }
            return Ok(());
        }
        drop(guard);
        let mut next = record.clone();
        self.reconcile_native_observation(&mut next, end_observation)?;
        self.sync_profile_grant(&mut next, Some(record))?;
        *record = next;
        Ok(())
    }

    fn sync_grant(&self, record: &mut Record) -> Result<(), ControlError> {
        self.sync_profile_grant(record, None)
    }

    fn sync_profile_grant(
        &self,
        record: &mut Record,
        previous: Option<&Record>,
    ) -> Result<(), ControlError> {
        let guard = LeaseGuard::acquire(record.root(&self.root), record.generation)
            .map_err(storage_error)?;
        self.sync_profile_grant_held(record, previous, guard)
    }

    fn sync_profile_grant_held(
        &self,
        record: &mut Record,
        previous: Option<&Record>,
        guard: LeaseGuard,
    ) -> Result<(), ControlError> {
        self.sync_profile_grant_held_using(record, previous, guard, || Ok(()))
    }

    fn sync_profile_grant_held_using(
        &self,
        record: &mut Record,
        previous: Option<&Record>,
        guard: LeaseGuard,
        before_effect: impl FnOnce() -> Result<(), ControlError>,
    ) -> Result<(), ControlError> {
        let mut lease = guard.read().map_err(storage_error)?;
        if !record.lease_matches(&lease) {
            return Err(ControlError::Unknown);
        }
        if previous.is_some_and(|previous| !previous.profile_enabled && record.profile_enabled)
            && lease.remote_revoked
            && !previous.is_some_and(|previous| {
                !lease.stopped
                    && matches!(previous.phase, Phase::Running | Phase::Absent)
                    && previous.known_publication_off(&lease)
            })
        {
            return Err(ControlError::Unknown);
        }
        if lease.remote_revoked
            && !record.known_publication_off(&lease)
            && !previous.is_some_and(|previous| previous.known_publication_off(&lease))
        {
            record.revoked = true;
        }
        before_effect()?;
        if !record.profile_enabled {
            lease.pending = None;
        }
        if !same_grant(&lease.grant, &record.grant()) {
            if lease.grant.revision.get() >= record.epoch.get() {
                record.epoch = lease
                    .grant
                    .revision
                    .next()
                    .map_err(|_| ControlError::Storage)?;
            }
            lease.grant = record.grant();
            lease.remote_revoked = record.revoked || !record.profile_enabled;
            lease.publication_paused =
                record.binding.is_some() && !record.revoked && !record.profile_enabled;
            guard.replace(&mut lease).map_err(storage_error)?;
        } else if !record.profile_enabled {
            guard.replace(&mut lease).map_err(storage_error)?;
        }
        Ok(())
    }

    /// Lease contention is not a failed publication; any other error, or
    /// contention outlasting `deadline`, is returned unchanged.
    fn sync_grant_contended(
        &self,
        record: &mut Record,
        deadline: Instant,
        previous: Option<&Record>,
    ) -> Result<(), ControlError> {
        loop {
            let mut attempt = record.clone();
            match self.sync_profile_grant(&mut attempt, previous) {
                Ok(()) => {
                    *record = attempt;
                    return Ok(());
                }
                Err(ControlError::Busy) if Instant::now() < deadline => {
                    std::thread::sleep(
                        Duration::from_millis(5)
                            .min(deadline.saturating_duration_since(Instant::now())),
                    );
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn reconcile_native(&self, record: &mut Record) -> Result<(), ControlError> {
        self.reconcile_native_observation(record, false)
    }

    fn reconcile_native_observation(
        &self,
        record: &mut Record,
        end_observation: bool,
    ) -> Result<(), ControlError> {
        if matches!(record.phase, Phase::Absent) {
            return Ok(());
        }
        let previous = record.phase.clone();
        if let Some(binding) = &record.binding {
            if binding.released {
                return Err(ControlError::Revoked);
            }
            if !detached::host_generation_state(
                record.root(&self.root),
                &binding.binding.identity,
                &record.fingerprint,
            )
            .map_err(|_| ControlError::Unknown)?
            {
                record.phase = Phase::Absent;
            }
            if record.phase != previous {
                record.epoch = record.epoch.next().map_err(|_| ControlError::Storage)?;
            }
            return Ok(());
        }
        // A pending reservation can only adopt its exact journaled incarnation.
        // It must never enter the spawning path again after restart/lost reply.
        if matches!(record.phase, Phase::Launching | Phase::Ending) && record.identity.is_none() {
            let profile = profile(&record.effective_recipe)?;
            let request = detached::DetachedSessionRequest {
                name: &record.name,
                profile: &profile,
                size: terminal_size(),
                scrollback_limit_bytes: 4096,
                launch_request: record.launch.as_str(),
            };
            if let Ok(identity) = detached::ensure_host_reserved(
                &self.root,
                request,
                record.generation.get(),
                false,
                &self.helper,
            ) {
                record.identity = Some(Identity {
                    pid: identity.pid,
                    endpoint: identity.endpoint,
                });
                if matches!(record.phase, Phase::Launching) {
                    record.phase = Phase::Running;
                }
            }
        }
        if let Some(identity) = record.native() {
            let state = if end_observation {
                detached::host_generation_state_for_end(&self.root, &identity, &record.fingerprint)
                    .map_err(|error| match error {
                        detached::EndObservationError::RegistryBusy
                        | detached::EndObservationError::ExitPending => ControlError::Busy,
                        detached::EndObservationError::Unknown => ControlError::Unknown,
                    })
            } else {
                detached::host_generation_state(&self.root, &identity, &record.fingerprint)
                    .map_err(|_| ControlError::Unknown)
            };
            match state {
                Ok(true) => {}
                Ok(false) => record.phase = Phase::Absent,
                // Observation failure is not a transition back to creation.
                // Keep the bound incarnation and phase for a later retry.
                Err(error) => return Err(error),
            }
        }
        if record.phase != previous {
            record.epoch = record.epoch.next().map_err(|_| ControlError::Storage)?;
        }
        Ok(())
    }

    pub fn lookup<G>(
        &self,
        owner: &PrincipalId,
        logical: &LogicalSessionId,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<Lookup, ControlError> {
        Ok(self.inspect(owner, logical, admit)?.state)
    }

    pub fn inspect<G>(
        &self,
        owner: &PrincipalId,
        logical: &LogicalSessionId,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<ProtectedLookup, ControlError> {
        let mut tx = self.transaction()?;
        let mut admit = scoped_issuance(tx.state.issuance_epoch, admit);
        if let Some(record) = tx.state.sessions.get_mut(logical) {
            if &record.owner != owner {
                return Err(ControlError::Denied);
            }
            self.reconcile(record)?;
        }
        tx.save()?;
        let record = tx.state.sessions.get(logical);
        let _publication = Self::admission(record, owner, Effect::Lookup, &mut admit)?;
        let state = match record.map(Record::state) {
            None | Some(LogicalState::Absent) => Lookup::Absent,
            Some(LogicalState::Running(generation)) => Lookup::Running(Target {
                logical: logical.clone(),
                generation,
            }),
            Some(LogicalState::Revoked) => Lookup::Revoked,
            Some(LogicalState::Unknown | LogicalState::Ended(_)) => Lookup::Unknown,
        };
        let summary = match record {
            Some(record) if matches!(record.phase, Phase::Running) => Some(self.summary(record)?),
            _ => None,
        };
        Ok(ProtectedLookup {
            state,
            grant: record.map(Record::grant),
            summary,
        })
    }

    /// Bounded protected inventory. Filtering precedes label generation; no
    /// frontend lease or takeover is acquired to inspect native metadata.
    pub fn inventory<G>(
        &self,
        owner: &PrincipalId,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<ProtectedInventory, ControlError> {
        let mut tx = self.transaction()?;
        let mut admit = scoped_issuance(tx.state.issuance_epoch, admit);
        Self::admission(None, owner, Effect::Lookup, &mut admit)?;
        let mut uncertain = std::collections::BTreeSet::new();
        for record in
            tx.state.sessions.values_mut().filter(|record| {
                &record.owner == owner && !record.revoked && record.profile_enabled
            })
        {
            if self.reconcile(record).is_err()
                || !matches!(record.phase, Phase::Running | Phase::Absent)
            {
                uncertain.insert(record.logical.clone());
            }
        }
        tx.save()?;
        let mut result = ProtectedInventory {
            sessions: Vec::new(),
            unknown: Vec::new(),
        };
        for record in tx.state.sessions.values().filter(|record| {
            &record.owner == owner
                && !record.revoked
                && record.profile_enabled
                && !matches!(record.phase, Phase::Absent)
        }) {
            let (_source, source_uncertain) = match record
                .binding
                .as_ref()
                .map(|imported| Self::binding_source(&imported.binding))
                .transpose()
            {
                Ok(source) => (source, false),
                Err(ControlError::Unknown | ControlError::Busy)
                    if record
                        .binding
                        .as_ref()
                        .is_some_and(|imported| !imported.binding.source_authority.is_legacy()) =>
                {
                    (None, true)
                }
                Err(error) => return Err(error),
            };
            // Source uncertainty may hide this summary, never owner-policy denial.
            let _admission =
                Self::policy_admission(Some(record), owner, Effect::Lookup, &mut admit)?;
            let summary = if source_uncertain || uncertain.contains(&record.logical) {
                None
            } else {
                self.summary(record).ok()
            };
            if let Some(summary) = summary {
                result.sessions.push(ProtectedSession {
                    grant: record.grant(),
                    summary,
                });
            } else {
                let mut grant = record.grant();
                grant.state = LogicalState::Unknown;
                result.unknown.push(ProtectedUnknown {
                    grant,
                    target: record.target(),
                });
            }
        }
        let _publication = Self::admission(None, owner, Effect::Lookup, &mut admit)?;
        Ok(result)
    }

    /// Capture once for a new operation, never to freshen an uncertain retry.
    pub fn issuance_epoch<G>(
        &self,
        owner: &PrincipalId,
        mut admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<Epoch, ControlError> {
        let mut tx = self.transaction()?;
        {
            let mut scoped = scoped_issuance(tx.state.issuance_epoch, &mut admit);
            let _admission = Self::admission(None, owner, Effect::Lookup, &mut scoped)?;
        }
        if tx.state.operations.len() >= MAX_IDEMPOTENCY_RECORDS {
            tx.state.issuance_epoch = tx
                .state
                .issuance_epoch
                .next()
                .map_err(|_| ControlError::Storage)?;
            tx.state.operations.clear();
        }
        let mut scoped = scoped_issuance(tx.state.issuance_epoch, &mut admit);
        let _publication = Self::admission(None, owner, Effect::Lookup, &mut scoped)?;
        // Even a fresh empty namespace must become durable before publication.
        tx.save()?;
        Ok(tx.state.issuance_epoch)
    }

    /// Save a host-local recipe grant. Portable profile metadata never
    /// reconstructs this protected registration.
    pub fn set_profile(
        &self,
        logical: LogicalSessionId,
        consent: &str,
        name: &str,
        recipe: Recipe,
        enabled: bool,
    ) -> Result<Epoch, ControlError> {
        self.set_profile_using(
            logical,
            consent,
            name,
            recipe,
            enabled,
            None,
            || true,
            Transaction::save,
        )
    }

    /// Explicit local profile export only: wait for acquisition, never replay record effects.
    #[allow(clippy::too_many_arguments)]
    pub fn set_profile_until(
        &self,
        logical: LogicalSessionId,
        consent: &str,
        name: &str,
        recipe: Recipe,
        enabled: bool,
        deadline: Instant,
        is_current: impl FnMut() -> bool,
    ) -> Result<Epoch, ControlError> {
        self.set_profile_using(
            logical,
            consent,
            name,
            recipe,
            enabled,
            Some(deadline),
            is_current,
            Transaction::save,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn set_profile_using(
        &self,
        logical: LogicalSessionId,
        consent: &str,
        name: &str,
        recipe: Recipe,
        enabled: bool,
        deadline: Option<Instant>,
        is_current: impl FnMut() -> bool,
        save: impl FnOnce(&Transaction) -> Result<(), ControlError>,
    ) -> Result<Epoch, ControlError> {
        self.set_profile_checked(
            logical,
            consent,
            name,
            recipe,
            enabled,
            deadline,
            is_current,
            save,
            true,
            |_, _| Ok(()),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn set_profile_checked(
        &self,
        logical: LogicalSessionId,
        consent: &str,
        name: &str,
        recipe: Recipe,
        enabled: bool,
        deadline: Option<Instant>,
        mut is_current: impl FnMut() -> bool,
        save: impl FnOnce(&Transaction) -> Result<(), ControlError>,
        initialize: bool,
        check: impl FnOnce(&State, bool) -> Result<(), ControlError>,
    ) -> Result<Epoch, ControlError> {
        if !valid_profile_consent(consent)
            || name.is_empty()
            || name.len() > 128
            || name.chars().any(char::is_control)
            || recipe.validate().is_err()
        {
            return Err(ControlError::Invalid);
        }
        let mut tx = self
            .transaction_acquiring_checked(
                initialize,
                |lock| {
                    Self::profile_acquisition(deadline, &mut is_current, || {
                        FileExt::try_lock_exclusive(lock).map_err(storage_error)
                    })
                },
                check,
            )?
            .ok_or(ControlError::Stale)?;
        Self::profile_fence(deadline, &mut is_current)?;
        if let Some(record) = tx.state.profiles.get(&logical) {
            if record.consent != consent {
                return Err(ControlError::Denied);
            }
        } else {
            if tx.state.sessions.contains_key(&logical) {
                return Err(ControlError::Denied);
            }
            if tx.state.profiles.len() >= MAX_SESSIONS {
                return Err(ControlError::Busy);
            }
        }

        let previous = tx.state.profiles.get(&logical);
        if previous.is_some_and(|profile| {
            profile.name == name && profile.recipe == recipe && profile.enabled == enabled
        }) {
            return Ok(previous.expect("profile checked above").revision);
        }
        let revision = previous
            .map(|profile| profile.revision.next())
            .transpose()
            .map_err(|_| ControlError::Storage)?
            .unwrap_or(Epoch::new(1).map_err(|_| ControlError::Storage)?);
        tx.state.profiles.insert(
            logical.clone(),
            ProfileRecord {
                consent: consent.to_owned(),
                revision,
                name: name.to_owned(),
                recipe,
                enabled,
            },
        );
        let mut grant_effect = false;
        if let Some(record) = tx.state.sessions.get_mut(&logical) {
            if enabled && record.revoked {
                return Err(ControlError::Revoked);
            }
            if record.profile_revision.is_none() {
                return Err(ControlError::Storage);
            }
            let previous = record.clone();
            let access_changed = record.profile_enabled != enabled;
            record.profile_revision = Some(revision);
            record.profile_enabled = enabled;
            if access_changed && !record.artifacts_retired {
                let guard = Self::profile_acquisition(deadline, &mut is_current, || {
                    LeaseGuard::acquire(record.root(&self.root), record.generation)
                        .map_err(storage_error)
                })?;
                self.sync_profile_grant_held_using(record, Some(&previous), guard, || {
                    Self::profile_fence(deadline, &mut is_current)
                })?;
                grant_effect = true;
            }
        }
        if !grant_effect {
            Self::profile_fence(deadline, &mut is_current)?;
        }
        // A successful grant write must be followed by exactly one journal save,
        // even if cancellation/deadline changes after that first durable effect.
        save(&tx)?;
        Ok(revision)
    }

    pub fn profile_status(
        &self,
        logical: &LogicalSessionId,
        consent: &str,
    ) -> Result<Option<(Epoch, bool)>, ControlError> {
        self.profile_status_using(logical, consent, None, || true)
    }

    /// Read-only export inspection with a shared acquisition deadline.
    pub fn profile_status_until(
        &self,
        logical: &LogicalSessionId,
        consent: &str,
        deadline: Instant,
        is_current: impl FnMut() -> bool,
    ) -> Result<Option<(Epoch, bool)>, ControlError> {
        self.profile_status_using(logical, consent, Some(deadline), is_current)
    }

    fn profile_status_using(
        &self,
        logical: &LogicalSessionId,
        consent: &str,
        deadline: Option<Instant>,
        mut is_current: impl FnMut() -> bool,
    ) -> Result<Option<(Epoch, bool)>, ControlError> {
        if !valid_profile_consent(consent) {
            return Err(ControlError::Invalid);
        }
        // Startup/profile inspection must not initialize a HOST namespace.
        // An existing journal still requires its exact lock and full validation.
        let Some(tx) = self.profile_transaction(false, deadline, &mut is_current)? else {
            return Ok(None);
        };
        match tx.state.profiles.get(logical) {
            Some(profile) if profile.consent == consent => {
                Ok(Some((profile.revision, profile.enabled)))
            }
            Some(_) => Err(ControlError::Denied),
            None => Ok(None),
        }
    }

    /// A missing catalog alone is never a NoEffect proof. Keep its lock while
    /// the caller authenticates the exact live daemon's still-private state.
    pub fn profile_publication_no_effect(
        &self,
        logical: &LogicalSessionId,
        root: &Path,
        identity: &NativeSessionIdentity,
        mut source_is_private: impl FnMut() -> Result<bool, ControlError>,
    ) -> Result<bool, ControlError> {
        let Some(tx) = self.profile_transaction(false, None, &mut || true)? else {
            // The composition caller retains its protected policy lease across
            // validated absence and this authenticated source probe. Never create
            // a lock/journal or accept absence without the second side.
            return source_is_private();
        };
        if tx.state.profiles.contains_key(logical)
            || tx.state.sessions.contains_key(logical)
            || tx
                .state
                .operations
                .values()
                .any(|operation| operation.logical == *logical)
            || tx
                .state
                .operations
                .keys()
                .any(|operation| operation.as_str() == logical.as_str())
            || tx
                .state
                .sessions
                .values()
                .any(|record| record.launch.as_str() == logical.as_str())
            || tx.state.sessions.values().any(|record| {
                record.binding.as_ref().is_some_and(|imported| {
                    imported.binding.runtime_root == root && imported.binding.identity == *identity
                })
            })
        {
            return Ok(false);
        }
        source_is_private()
    }

    /// Read-only, single-transaction confirmation of an exact active source/profile.
    /// Missing metadata is not evidence that an earlier publication had no effect.
    pub fn confirmed_profile_publication<G>(
        &self,
        logical: &LogicalSessionId,
        consent: &str,
        name: &str,
        recipe: &Recipe,
        mut verify: impl FnMut(&crate::native_binding::Binding) -> Result<G, ControlError>,
    ) -> Result<bool, ControlError> {
        let Some(tx) = self.profile_transaction(false, None, &mut || true)? else {
            return Ok(false);
        };
        let (Some(profile), Some(record)) = (
            tx.state.profiles.get(logical),
            tx.state.sessions.get(logical),
        ) else {
            return Ok(false);
        };
        let Some(imported) = &record.binding else {
            return Ok(false);
        };
        if profile.consent != consent
            || profile.name != name
            || profile.recipe != *recipe
            || !profile.enabled
            || record.profile_revision != Some(profile.revision)
            || !record.profile_enabled
            || record.revoked
            || record.phase != Phase::Running
            || record.recipe != *recipe
            || !imported.acknowledged
            || !imported.activated
            || imported.released
            || imported.binding.logical != *logical
            || record.native().as_ref() != Some(&imported.binding.identity)
        {
            return Ok(false);
        }
        let _guard = verify(&imported.binding)?;
        Ok(true)
    }

    /// Current enabled catalog; entries do not imply that a shell is running.
    pub fn profiles<G>(
        &self,
        owner: &PrincipalId,
        mut admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<Vec<ProfileSummary>, ControlError> {
        let tx = self.transaction()?;
        let mut scoped = scoped_issuance(tx.state.issuance_epoch, &mut admit);
        let profiles = {
            // Native policy guards own an exclusive lease. Protect projection,
            // then release this guard before fresh publication authorization.
            let _admission = Self::admission(None, owner, Effect::Lookup, &mut scoped)?;
            tx.state
                .profiles
                .iter()
                .filter(|(_, profile)| profile.enabled)
                .map(|(logical, profile)| ProfileSummary {
                    logical: logical.clone(),
                    revision: profile.revision,
                    name: profile.name.clone(),
                })
                .collect()
        };
        let _publication = Self::admission(None, owner, Effect::Lookup, &mut scoped)?;
        Ok(profiles)
    }

    /// Explicit Connect/repair only, not a background reconnect primitive.
    /// `create_only` refuses an already existing logical identity, even if dead.
    pub fn ensure<G>(
        &self,
        owner: &PrincipalId,
        issued: &IssuedOperation,
        creation: &Creation,
        create_only: bool,
        cancelled: &AtomicBool,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<EnsureResult, ControlError> {
        self.ensure_inner(
            owner,
            issued,
            creation,
            EnsureOptions {
                create_only,
                profile_revision: None,
                local: None,
            },
            cancelled,
            admit,
        )
    }

    /// Resolve and revalidate a protected profile recipe under the same
    /// journal boundary that reserves or resumes its persistent session.
    pub fn ensure_profile<G>(
        &self,
        owner: &PrincipalId,
        issued: &IssuedOperation,
        request: ProfileEnsureRequest,
        cancelled: &AtomicBool,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<EnsureResult, ControlError> {
        let creation = {
            let tx = self.transaction()?;
            let profile = tx
                .state
                .profiles
                .get(&request.logical)
                .filter(|profile| profile.enabled && profile.revision == request.revision)
                .ok_or(ControlError::Stale)?;
            Creation {
                logical: request.logical,
                attachment: request.attachment,
                name: Some(profile.name.clone()),
                recipe: profile.recipe.clone(),
                lifetime: Lifetime::Persistent {},
            }
        };
        self.ensure_inner(
            owner,
            issued,
            &creation,
            EnsureOptions {
                create_only: false,
                profile_revision: Some(request.revision),
                local: None,
            },
            cancelled,
            admit,
        )
    }

    /// Read current exact catalog state for an OS-local caller. Remote grant
    /// reduction never redirects this caller into another session namespace.
    pub fn local_profile_target<G>(
        &self,
        owner: &PrincipalId,
        request: &LocalProfileRequest<'_>,
        mut admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<Option<LocalProfileTarget>, ControlError> {
        let mut tx = self.transaction()?;
        let mut admit = scoped_issuance(tx.state.issuance_epoch, &mut admit);
        let profile = tx
            .state
            .profiles
            .get(request.logical)
            .ok_or(ControlError::Stale)?;
        if profile.consent != request.consent
            || profile.revision != request.revision
            || profile.recipe != *request.recipe
            || profile.enabled != request.enabled
        {
            return Err(ControlError::Stale);
        }
        if let Some(record) = tx.state.sessions.get_mut(request.logical) {
            if &record.owner != owner || record.profile_revision != Some(request.revision) {
                return Err(ControlError::Denied);
            }
            self.reconcile(record)?;
        }
        tx.save()?;
        let record = tx.state.sessions.get(request.logical);
        let _guard = Self::local_admission(record, owner, Effect::Lookup, &mut admit)?;
        match record {
            Some(record) if record.phase == Phase::Running => {
                if record.recipe != *request.recipe {
                    return Err(ControlError::RecipeConflict);
                }
                Ok(Some(LocalProfileTarget {
                    summary: self.summary(record)?,
                    identity: record.native().ok_or(ControlError::Unknown)?,
                    runtime_root: record.root(&self.root).to_path_buf(),
                }))
            }
            None => Ok(None),
            Some(record) if record.phase == Phase::Absent => Ok(None),
            _ => Err(ControlError::Unknown),
        }
    }

    /// Explicit OS-local creation/reuse only. This does not authorize a remote
    /// caller and must never be selected by a wire operation or a peer flag.
    pub fn ensure_local_profile<G>(
        &self,
        owner: &PrincipalId,
        issued: &IssuedOperation,
        request: LocalProfileRequest<'_>,
        cancelled: &AtomicBool,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<EnsureResult, ControlError> {
        let creation = {
            let tx = self.transaction()?;
            let profile = tx
                .state
                .profiles
                .get(request.logical)
                .ok_or(ControlError::Stale)?;
            if profile.consent != request.consent
                || profile.revision != request.revision
                || profile.recipe != *request.recipe
                || profile.enabled != request.enabled
            {
                return Err(ControlError::Stale);
            }
            Creation {
                logical: request.logical.clone(),
                attachment: AttachmentId::new(),
                name: Some(profile.name.clone()),
                recipe: profile.recipe.clone(),
                lifetime: Lifetime::Persistent {},
            }
        };
        self.ensure_inner(
            owner,
            issued,
            &creation,
            EnsureOptions {
                create_only: false,
                profile_revision: Some(request.revision),
                local: Some(LocalProfileOptions {
                    consent: request.consent,
                    enabled: request.enabled,
                    size: request.size,
                    scrollback_limit_bytes: request.scrollback_limit_bytes,
                }),
            },
            cancelled,
            admit,
        )
    }

    fn local_admission<G>(
        record: Option<&Record>,
        owner: &PrincipalId,
        effect: Effect,
        admit: &mut impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<NativeAdmission<G>, ControlError> {
        if record.is_some_and(|record| &record.owner != owner || record.profile_revision.is_none())
        {
            return Err(ControlError::Denied);
        }
        let grant = record.map(|record| {
            let mut grant = record.grant();
            // Local state follows the native generation; remote revocation is
            // never rewritten or converted into a new remote grant.
            grant.remote_access = false;
            grant.state = match record.phase {
                Phase::Running => LogicalState::Running(record.generation),
                Phase::Absent => LogicalState::Absent,
                _ => LogicalState::Unknown,
            };
            grant
        });
        let guard = admit(&AdmissionState {
            grant,
            grant_epoch: record.map(|record| record.epoch),
            effect,
            issuance_epoch: None,
        })?;
        Ok(NativeAdmission {
            _policy: guard,
            _source: None,
        })
    }

    fn ensure_admission<G>(
        options: &EnsureOptions<'_>,
        record: Option<&Record>,
        owner: &PrincipalId,
        effect: Effect,
        admit: &mut impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<NativeAdmission<G>, ControlError> {
        if options.local.is_some() {
            Self::local_admission(record, owner, effect, admit)
        } else {
            Self::admission(record, owner, effect, admit)
        }
    }

    fn ensure_inner<G>(
        &self,
        owner: &PrincipalId,
        issued: &IssuedOperation,
        creation: &Creation,
        options: EnsureOptions<'_>,
        cancelled: &AtomicBool,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<EnsureResult, ControlError> {
        if self.helper.as_os_str().is_empty() && options.local.is_none() {
            return Err(ControlError::Denied);
        }
        creation.validate().map_err(|_| ControlError::Invalid)?;
        let mut tx = self.transaction()?;
        let mut admit = scoped_issuance(tx.state.issuance_epoch, admit);
        let logical = &creation.logical;
        match (options.profile_revision, tx.state.profiles.get(logical)) {
            (Some(expected), Some(profile))
                if (profile.enabled || options.local.is_some())
                    && options.local.is_none_or(|local| {
                        profile.enabled == local.enabled && profile.consent == local.consent
                    })
                    && profile.revision == expected
                    && profile.name.as_str() == creation.name.as_deref().unwrap_or_default()
                    && profile.recipe == creation.recipe
                    && creation.lifetime == (Lifetime::Persistent {}) => {}
            (Some(_), _) => return Err(ControlError::Stale),
            (None, Some(_)) => return Err(ControlError::Denied),
            (None, None) => {}
        }
        if let Some(record) = tx.state.sessions.get(logical) {
            if record.profile_revision != options.profile_revision
                || (!record.profile_enabled && options.local.is_none())
                || (options.profile_revision.is_none() && record.profile_revision.is_some())
            {
                return Err(ControlError::Denied);
            }
        }
        if tx
            .state
            .sessions
            .get(logical)
            .is_some_and(|record| record.binding.is_some() && options.profile_revision.is_none())
        {
            return Err(ControlError::Denied);
        }
        Self::ensure_admission(
            &options,
            tx.state.sessions.get(logical),
            owner,
            Effect::Resume,
            &mut admit,
        )?;
        if issued.epoch != tx.state.issuance_epoch {
            return Err(ControlError::Stale);
        }
        let operation = &issued.id;
        let intent = Operation::intent(
            owner,
            creation,
            options.create_only,
            options.profile_revision,
        )?;
        if let Some(record) = tx.state.sessions.get_mut(logical) {
            if &record.owner != owner {
                return Err(ControlError::Denied);
            }
            self.reconcile(record)?;
            tx.save()?;
        }
        Self::ensure_admission(
            &options,
            tx.state.sessions.get(logical),
            owner,
            Effect::Resume,
            &mut admit,
        )?;
        if let Some(previous) = tx.state.operations.get(operation) {
            if &previous.owner != owner || previous.intent != intent {
                return Err(ControlError::OperationConflict);
            }
            let record = tx
                .state
                .sessions
                .get_mut(logical)
                .ok_or(ControlError::Storage)?;
            if record.generation != previous.generation {
                return Err(ControlError::Ended);
            }
            self.reconcile(record)?;
            tx.save()?;
            let record = &tx.state.sessions[logical];
            let _publication =
                Self::ensure_admission(&options, Some(record), owner, Effect::Resume, &mut admit)?;
            return self.result(record, previous.created, previous.recreated, cancelled);
        }
        if cancelled.load(Ordering::Acquire) {
            return Err(ControlError::Cancelled);
        }
        if tx.state.operations.len() >= MAX_IDEMPOTENCY_RECORDS {
            let _admission = Self::ensure_admission(
                &options,
                tx.state.sessions.get(logical),
                owner,
                Effect::Resume,
                &mut admit,
            )?;
            tx.rotate_issuance()?;
            return Err(ControlError::Stale);
        }
        if let Some(record) = tx.state.sessions.get_mut(logical) {
            if options.create_only {
                return Err(ControlError::AlreadyExists);
            }
            self.reconcile(record)?;
            if !matches!(record.phase, Phase::Absent)
                && (record.recipe != creation.recipe || record.lifetime != creation.lifetime)
            {
                return Err(ControlError::RecipeConflict);
            }
            if matches!(record.phase, Phase::Launching | Phase::Ending) {
                tx.save()?;
                return Err(ControlError::Unknown);
            }
            if matches!(record.phase, Phase::Running) {
                let result = self.result(record, false, false, cancelled)?;
                if result
                    .lease
                    .as_ref()
                    .is_some_and(|lease| lease.attachment != creation.attachment)
                {
                    return Err(ControlError::Busy);
                }
                let generation = record.generation;
                let _publication = Self::ensure_admission(
                    &options,
                    Some(record),
                    owner,
                    Effect::Resume,
                    &mut admit,
                )?;
                tx.state.operations.insert(
                    operation.clone(),
                    Operation {
                        owner: owner.clone(),
                        logical: logical.clone(),
                        intent,
                        generation,
                        created: false,
                        recreated: false,
                    },
                );
                tx.save()?;
                return Ok(result);
            }
        } else if tx.state.sessions.len() >= MAX_SESSIONS {
            let retired = tx
                .state
                .sessions
                .values()
                .find(|record| {
                    &record.owner == owner
                        && !record.revoked
                        && matches!(record.phase, Phase::Absent)
                })
                .map(|record| record.logical.clone());
            if let Some(logical) = retired {
                let _admission =
                    Self::ensure_admission(&options, None, owner, Effect::Create, &mut admit)?;
                self.retire_artifacts(&mut tx, &logical)?;
                tx.state.sessions.remove(&logical);
                tx.rotate_issuance()?;
                return Err(ControlError::Stale);
            }
            if tx.state.sessions.len() >= MAX_SESSIONS {
                return Err(ControlError::Busy);
            }
        }
        // An imported profile is pinned to its authenticated source generation.
        // Ending or losing that source never authorizes a replacement shell.
        if tx
            .state
            .sessions
            .get(logical)
            .is_some_and(|record| record.binding.is_some())
        {
            return Err(ControlError::Ended);
        }
        if tx
            .state
            .sessions
            .values()
            .filter(|record| matches!(record.phase, Phase::Launching))
            .count()
            >= MAX_PENDING_CREATES
        {
            return Err(ControlError::Busy);
        }
        if self.helper.as_os_str().is_empty() {
            return Err(ControlError::Denied);
        }
        let reservation = Self::ensure_admission(
            &options,
            tx.state.sessions.get(logical),
            owner,
            Effect::Create,
            &mut admit,
        )?;
        if tx.state.sessions.contains_key(logical) {
            self.retire_artifacts(&mut tx, logical)?;
        }
        let profile = profile(&creation.recipe)?;
        let fingerprint =
            detached::spawn_fingerprint(&profile).map_err(|_| ControlError::Invalid)?;
        // Native registries pass through serde_json::Value (u64 numbers).
        // Keep that compatibility while fencing clock rollback with the last
        // durable incarnation; the journal lock serializes generation selection.
        let last = tx
            .state
            .sessions
            .values()
            .map(|record| record.generation.get())
            .max()
            .unwrap_or(0)
            .max(tx.state.last_generation);
        let candidate = now_ms()
            .checked_mul(1_000_000)
            .ok_or(ControlError::Storage)?
            + uuid::Uuid::new_v4().as_u128() % 1_000_000;
        let value = candidate.max(last.checked_add(1).ok_or(ControlError::Storage)?);
        if value > u64::MAX as u128 {
            return Err(ControlError::Storage);
        }
        let generation = GenerationId::new(value).map_err(|_| ControlError::Invalid)?;
        let epoch = match tx.state.sessions.get(logical) {
            Some(record) => record.epoch.next().map_err(|_| ControlError::Storage)?,
            None => Epoch::new(1).map_err(|_| ControlError::Storage)?,
        };
        let recreated = tx.state.sessions.contains_key(logical);
        let name = match tx.state.sessions.get(logical) {
            Some(record) => record.name.clone(),
            None => (0..MAX_SESSIONS)
                .map(native_slot)
                .find(|name| {
                    tx.state
                        .sessions
                        .values()
                        .all(|record| &record.name != name)
                })
                .ok_or(ControlError::Busy)?,
        };
        let record = Record {
            binding: None,
            owner: owner.clone(),
            logical: logical.clone(),
            display_name: creation
                .name
                .clone()
                .unwrap_or_else(|| format!("Shell {}", &logical.as_str()[..8])),
            recipe: creation.recipe.clone(),
            effective_recipe: Recipe {
                shell: profile.executable().to_str().map(str::to_owned),
                args: profile
                    .arguments()
                    .iter()
                    .map(|arg| arg.to_string_lossy().into_owned())
                    .collect(),
                cwd: profile
                    .working_directory()
                    .and_then(Path::to_str)
                    .map(str::to_owned),
            },
            lifetime: creation.lifetime,
            epoch,
            revoked: false,
            name,
            launch: operation.clone(),
            generation,
            fingerprint,
            phase: Phase::Launching,
            identity: None,
            artifacts_retired: false,
            profile_revision: options.profile_revision,
            profile_enabled: options.local.is_none_or(|local| local.enabled),
        };
        tx.state.sessions.insert(logical.clone(), record);
        tx.state.last_generation = generation.get();
        tx.state.operations.insert(
            operation.clone(),
            Operation {
                owner: owner.clone(),
                logical: logical.clone(),
                intent,
                generation,
                created: true,
                recreated,
            },
        );
        // Logical reservation, immutable intent and generation precede *all* child spawn.
        tx.save()?;
        let record = &tx.state.sessions[logical];
        let temporary =
            matches!(creation.lifetime, Lifetime::Temporary { .. }).then(|| TemporaryLease {
                lease: LeaseId::new(),
                epoch: Epoch::new(1).expect("nonzero epoch"),
                attachment: creation.attachment.clone(),
            });
        let lease = DaemonLease {
            version: 1,
            name: record.name.clone(),
            generation,
            revision: 1,
            lifetime: creation.lifetime,
            deadline_ms: temporary.as_ref().map(|_| now_ms() + 60_000),
            temporary,
            connected: false,
            stopped: false,
            remote_revoked: !record.profile_enabled,
            publication_paused: false,
            pending: None,
            last_attachment: None,
            grant: record.grant(),
            writer_epoch: Epoch::new(1).expect("nonzero epoch"),
            native_pid: None,
        };
        LeaseGuard::reserve(&self.root, generation)
            .and_then(|guard| guard.create(&lease))
            .map_err(|_| ControlError::CommittedButNotPublished)?;
        drop(reservation);
        let request = detached::DetachedSessionRequest {
            name: &record.name,
            profile: &profile,
            size: options.local.map_or_else(terminal_size, |local| local.size),
            scrollback_limit_bytes: options
                .local
                .map_or(4096, |local| local.scrollback_limit_bytes),
            launch_request: operation.as_str(),
        };
        let identity = detached::ensure_host_reserved(
            &self.root,
            request,
            generation.get(),
            true,
            &self.helper,
        )
        .map_err(|_| ControlError::Unknown)?;
        let record = tx
            .state
            .sessions
            .get_mut(logical)
            .ok_or(ControlError::Storage)?;
        record.identity = Some(Identity {
            pid: identity.pid,
            endpoint: identity.endpoint,
        });
        record.phase = Phase::Running;
        let previous = record.clone();
        record.epoch = record.epoch.next().map_err(|_| ControlError::Storage)?;
        self.sync_grant_contended(
            record,
            Instant::now() + COMMITTED_LEASE_CONTENTION,
            Some(&previous),
        )
        .map_err(|_| ControlError::CommittedButNotPublished)?;
        tx.save()
            .map_err(|_| ControlError::CommittedButNotPublished)?;
        let record = &tx.state.sessions[logical];
        let _publication =
            Self::ensure_admission(&options, Some(record), owner, Effect::Resume, &mut admit)
                .map_err(|_| ControlError::CommittedButNotPublished)?;
        self.result(record, true, recreated, cancelled)
    }

    fn summary(&self, record: &Record) -> Result<SessionSummary, ControlError> {
        let identity = record.native().ok_or(ControlError::Unknown)?;
        let attached = detached::host_generation_attached(record.root(&self.root), &identity)
            .map_err(|_| ControlError::Unknown)?;
        Ok(SessionSummary {
            target: record.target(),
            name: record.display_name.clone(),
            lifetime: record.lifetime,
            attached,
        })
    }

    fn result(
        &self,
        record: &Record,
        created: bool,
        recreated: bool,
        cancelled: &AtomicBool,
    ) -> Result<EnsureResult, ControlError> {
        match record.phase {
            Phase::Absent => return Err(ControlError::Ended),
            Phase::Launching | Phase::Ending => return Err(ControlError::Unknown),
            Phase::Running => {}
        }
        let guard = LeaseGuard::acquire(record.root(&self.root), record.generation)
            .map_err(storage_error)?;
        let lease = guard.read().map_err(storage_error)?;
        if lease.expired() {
            return Err(ControlError::Ended);
        }
        Ok(EnsureResult {
            summary: self.summary(record)?,
            target: record.target(),
            identity: record.native().ok_or(ControlError::Unknown)?,
            lifetime: record.lifetime,
            initial_lease_authority: lease
                .temporary
                .as_ref()
                .filter(|_| {
                    lease.writer_epoch.get() == 1
                        && lease.last_attachment.is_none()
                        && lease.pending.is_none()
                        && !lease.connected
                })
                .map(|binding| InitialLeaseAuthority {
                    root: self.root.clone(),
                    target: record.target(),
                    grant: record.grant(),
                    binding: binding.clone(),
                }),
            lease: lease.temporary,
            created,
            recreated,
            cancelled: cancelled.load(Ordering::Acquire),
        })
    }

    fn exact<'a, G>(
        &self,
        tx: &'a mut Transaction,
        owner: &PrincipalId,
        target: &Target,
        effect: Effect,
        admit: &mut impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<(&'a mut Record, NativeAdmission<G>), ControlError> {
        let record = tx
            .state
            .sessions
            .get_mut(&target.logical)
            .ok_or(ControlError::Denied)?;
        if &record.owner != owner {
            return Err(ControlError::Denied);
        }
        if record.revoked {
            return Err(ControlError::Revoked);
        }
        if record.generation != target.generation {
            return Err(ControlError::Stale);
        }
        if effect == Effect::End && record.binding.is_some() {
            return Err(ControlError::Denied);
        }
        self.reconcile(record)?;
        let observed_end = effect == Effect::End
            && record.binding.is_none()
            && matches!(record.phase, Phase::Absent)
            && record.identity.is_some()
            && !record.revoked
            && !record.artifacts_retired;
        if !matches!(record.phase, Phase::Running) && !observed_end {
            return Err(ControlError::Unknown);
        }
        tx.save()?;
        let record = tx
            .state
            .sessions
            .get_mut(&target.logical)
            .ok_or(ControlError::Storage)?;
        let _observation_lease = if observed_end {
            let guard =
                LeaseGuard::acquire(&self.root, record.generation).map_err(storage_error)?;
            let lease = guard.read().map_err(|_| ControlError::Unknown)?;
            if lease.remote_revoked {
                return Err(ControlError::Revoked);
            }
            if !record.lease_matches(&lease) || !same_grant(&lease.grant, &record.grant()) {
                return Err(ControlError::Unknown);
            }
            Some(guard)
        } else {
            None
        };
        let guard = Self::admission(Some(record), owner, effect, &mut |state| {
            if observed_end {
                let mut grant = state.grant.clone().ok_or(ControlError::Unknown)?;
                grant.state = LogicalState::Ended(target.generation);
                admit(&AdmissionState {
                    grant: Some(grant),
                    grant_epoch: state.grant_epoch,
                    effect: state.effect,
                    issuance_epoch: state.issuance_epoch,
                })
            } else {
                admit(state)
            }
        })?;
        Ok((record, guard))
    }

    /// One NONBLOCKING action under per-generation writer and fresh policy
    /// fences. No global session journal maintenance or native IPC occurs here.
    pub fn with_attachment_authorized<G, T>(
        &self,
        authority: &AttachmentAuthority,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
        action: impl FnOnce() -> Result<T, ControlError>,
    ) -> Result<T, ControlError> {
        self.with_authorized_lease(authority, Effect::Attach, admit, |_, lease| {
            Self::committed(authority, &lease)?;
            action()
        })
    }

    /// Authorizes pending recovery retrieval/adoption, NOT Attached success.
    /// The ticket must still name the live pending transfer, or that exact
    /// transfer must already have committed with the expected binding.
    pub fn with_pending_attachment_authorized<G, T>(
        &self,
        authority: &AttachmentAuthority,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
        action: impl FnOnce() -> Result<T, ControlError>,
    ) -> Result<T, ControlError> {
        self.with_authorized_lease(authority, Effect::Attach, admit, |_, lease| {
            let committed = Self::committed(authority, &lease).is_ok();
            let pending = lease.pending.as_ref().is_some_and(|pending| {
                pending.ticket == authority.ticket
                    && pending.deadline_ms > now_ms()
                    && lease.writer_epoch.next().ok() == Some(authority.writer_epoch)
            });
            if !committed && !pending {
                return Err(ControlError::Stale);
            }
            action()
        })
    }

    fn with_authorized_lease<G, T>(
        &self,
        authority: &AttachmentAuthority,
        effect: Effect,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
        action: impl FnOnce(&LeaseGuard, DaemonLease) -> Result<T, ControlError>,
    ) -> Result<T, ControlError> {
        self.with_generation_authorized(authority, effect, false, admit, action)
    }

    fn with_generation_authorized<G, T>(
        &self,
        authority: &AttachmentAuthority,
        effect: Effect,
        allow_stopped_receipt: bool,
        mut admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
        action: impl FnOnce(&LeaseGuard, DaemonLease) -> Result<T, ControlError>,
    ) -> Result<T, ControlError> {
        if authority.root != self.root {
            return Err(ControlError::Denied);
        }
        if let Some(binding) = &authority.binding {
            let tx = self.transaction()?;
            let record = tx
                .state
                .sessions
                .get(&binding.logical)
                .ok_or(ControlError::Unknown)?;
            if tx.state.namespace.as_ref() != Some(&binding.namespace)
                || record.revoked
                || record.binding.as_ref().is_none_or(|current| {
                    current.binding != *binding || !current.activated || current.released
                })
            {
                return Err(ControlError::Revoked);
            }
            let directory =
                storage::private_directory(&binding.runtime_root, false).map_err(storage_error)?;
            let bytes = storage::read_private(
                &directory,
                Path::new(&format!(
                    "native-binding-{}-{}.json",
                    binding.identity.pid, binding.identity.created_at_unix_ms
                )),
                16 * 1024,
            )
            .map_err(storage_error)?;
            let receipt: crate::native_binding::Receipt =
                serde_json::from_slice(&bytes).map_err(|_| ControlError::Storage)?;
            if receipt.version != 1
                || receipt.binding != *binding
                || receipt.phase != crate::native_binding::BindingPhase::Active
            {
                return Err(ControlError::Revoked);
            }
        }
        let _source = authority
            .binding
            .as_ref()
            .map(Self::binding_source)
            .transpose()?;
        let guard = LeaseGuard::acquire(&authority.native_root, authority.target.generation)
            .map_err(|error| attachment_storage_error("authority-acquire", error))?;
        let lease = guard
            .read()
            .map_err(|error| attachment_storage_error("authority-read", error))?;
        if lease.remote_revoked {
            return Err(ControlError::Revoked);
        }
        if !same_grant(&lease.grant, &authority.grant)
            || lease.name != authority.identity.name
            || lease.native_pid != Some(authority.identity.pid)
        {
            return Err(ControlError::Stale);
        }
        let _admission = admit(&AdmissionState {
            grant: Some(lease.grant.clone()),
            grant_epoch: Some(lease.grant.revision),
            effect,
            issuance_epoch: None,
        })?;
        if lease.expired() && !(allow_stopped_receipt && lease.stopped) {
            return Err(ControlError::Ended);
        }
        if !(allow_stopped_receipt && lease.stopped)
            && !detached::host_generation_lease_live(&authority.native_root, &authority.identity)
                .map_err(|_| ControlError::Unknown)?
        {
            return Err(ControlError::Ended);
        }
        action(&guard, lease)
    }

    fn committed(authority: &AttachmentAuthority, lease: &DaemonLease) -> Result<(), ControlError> {
        if lease.writer_epoch != authority.writer_epoch
            || lease.last_attachment.as_ref() != Some(&authority.ticket)
            || lease.temporary != authority.expected
        {
            return Err(ControlError::Stale);
        }
        Ok(())
    }

    /// Opens the real single-writer daemon admission. A temporary transfer and
    /// old-owner disconnect serialize on the same journal + daemon lease locks.
    #[allow(clippy::too_many_arguments)]
    pub fn attach<G>(
        &self,
        owner: &PrincipalId,
        target: &Target,
        attachment: &AttachmentId,
        takeover: bool,
        maximum_recovery_bytes: u32,
        notifier: Arc<dyn SessionEventNotifier>,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<PendingAttachment, ControlError> {
        self.attach_with_recovery_work(
            owner,
            target,
            attachment,
            takeover,
            maximum_recovery_bytes,
            notifier,
            None,
            admit,
        )
    }

    /// Resource retention only, never authorization. Installed HOST callers
    /// reserve their bounded recovery transaction before entering this method.
    #[allow(clippy::too_many_arguments)]
    pub fn attach_with_recovery_work<G>(
        &self,
        owner: &PrincipalId,
        target: &Target,
        attachment: &AttachmentId,
        takeover: bool,
        maximum_recovery_bytes: u32,
        notifier: Arc<dyn SessionEventNotifier>,
        recovery_work: Option<Arc<dyn Send + Sync>>,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<PendingAttachment, ControlError> {
        let mut tx = self.transaction().inspect_err(|_error| {
            #[cfg(any(test, feature = "test-support"))]
            AttachFailureDiagnostic::JournalAdmission(*_error).report(true);
        })?;
        let mut admit = scoped_issuance(tx.state.issuance_epoch, admit);
        let (record, admission) = self
            .exact(&mut tx, owner, target, Effect::Attach, &mut admit)
            .inspect_err(|_error| {
                #[cfg(any(test, feature = "test-support"))]
                AttachFailureDiagnostic::PolicyAdmission(*_error).report(true);
            })?;
        let guard =
            LeaseGuard::acquire(record.root(&self.root), record.generation).map_err(|error| {
                #[cfg(any(test, feature = "test-support"))]
                AttachFailureDiagnostic::DaemonLeaseAcquire(&error).report(true);
                storage_error(error)
            })?;
        let mut lease = guard.read().map_err(|error| {
            #[cfg(any(test, feature = "test-support"))]
            AttachFailureDiagnostic::DaemonLeaseRead(&error).report(true);
            storage_error(error)
        })?;
        if lease.expired() {
            return Err(ControlError::Ended);
        }

        #[cfg(any(test, feature = "test-support"))]
        let diagnose = attach_failure_diagnostics_enabled(
            lease.temporary.is_some(),
            takeover,
            lease.last_attachment.is_some(),
        );
        if !record.lease_matches(&lease) || !same_grant(&lease.grant, &record.grant()) {
            return Err(ControlError::Unknown);
        }
        if lease.remote_revoked {
            return Err(ControlError::Revoked);
        }
        if !takeover
            && record.binding.is_none()
            && lease.temporary.is_none()
            && lease.connected
            && lease.last_attachment.is_some()
        {
            #[cfg(any(test, feature = "test-support"))]
            AttachFailureDiagnostic::ConnectedPersistentRefusal.report(diagnose);
            return Err(ControlError::Busy);
        }
        let transfer = lease
            .temporary
            .as_ref()
            .is_some_and(|lease| &lease.attachment != attachment);
        if transfer && !takeover {
            #[cfg(any(test, feature = "test-support"))]
            AttachFailureDiagnostic::TemporaryTransferRefusal.report(diagnose);
            return Err(ControlError::Busy);
        }
        let ticket = Some(OperationId::new());
        let mut reserved_lease = lease.temporary.clone();
        if lease
            .pending
            .as_ref()
            .is_some_and(|pending| pending.deadline_ms > now_ms())
        {
            #[cfg(any(test, feature = "test-support"))]
            AttachFailureDiagnostic::PendingRefusal.report(diagnose);
            return Err(ControlError::Busy);
        }
        lease.pending = Some(PendingLeaseAttachment {
            ticket: ticket.clone().ok_or(ControlError::Storage)?,
            writer_epoch: lease.writer_epoch,
            previous: lease.temporary.clone(),
            attachment: attachment.clone(),
            deadline_ms: now_ms() + 15_000,
        });
        if let Some(binding) = reserved_lease.as_mut() {
            binding.epoch = binding.epoch.next().map_err(|_| ControlError::Storage)?;
            binding.attachment = attachment.clone();
        }
        let publication = guard.replace(&mut lease);
        #[cfg(any(test, feature = "test-support"))]
        if let Err(error) = &publication {
            AttachFailureDiagnostic::ReservePublish(error).report(diagnose);
        }
        publication.map_err(|_| ControlError::CommittedButNotPublished)?;
        let identity = record.native().ok_or(ControlError::Unknown)?;
        let authority = AttachmentAuthority {
            root: self.root.clone(),
            native_root: record.root(&self.root).into(),
            binding: record
                .binding
                .as_ref()
                .map(|imported| imported.binding.clone()),
            target: record.target(),
            identity: identity.clone(),
            grant: record.grant(),
            writer_epoch: lease
                .writer_epoch
                .next()
                .map_err(|_| ControlError::Storage)?,
            ticket: ticket.clone().ok_or(ControlError::Storage)?,
            expected: reserved_lease.clone(),
        };
        drop(guard);
        drop(admission);
        let connected = match &ticket {
            Some(ticket) => PersistentSession::resume_host_reserved_with_recovery_work(
                &identity,
                record.root(&self.root),
                takeover,
                maximum_recovery_bytes,
                ticket,
                notifier,
                recovery_work,
            ),
            None => PersistentSession::resume_remote_in(
                &identity,
                record.root(&self.root),
                takeover,
                maximum_recovery_bytes,
                notifier,
            ),
        };
        let session = match connected {
            Ok(session) => session,
            Err(error) => {
                #[cfg(any(test, feature = "test-support"))]
                AttachFailureDiagnostic::NativeConnect(&error).report(diagnose);
                #[cfg(not(any(test, feature = "test-support")))]
                let _ = error;
                if let Some(ticket) = &ticket {
                    Self::unwind_attachment(
                        record.root(&self.root),
                        record.generation,
                        ticket,
                        #[cfg(any(test, feature = "test-support"))]
                        diagnose,
                    )?;
                }
                return Err(ControlError::Busy);
            }
        };
        // The native attachment already exists. Wait only for a fresh protected
        // policy/source lease; never repeat the reservation or native connect.
        // Every acquisition revalidates the caller's original admission fence.
        let publication = Self::readmit_attachment_publication_until(
            Instant::now() + COMMITTED_LEASE_CONTENTION,
            || Self::admission(Some(record), owner, Effect::Attach, &mut admit),
        );
        #[cfg(any(test, feature = "test-support"))]
        if let Err(error) = &publication {
            AttachFailureDiagnostic::PublicationReadmit(*error).report(diagnose);
        }
        let _publication = publication.map_err(|_| ControlError::CommittedButNotPublished)?;
        Ok(PendingAttachment {
            session,
            ticket,
            reserved_lease,
            authority,
        })
    }

    fn unwind_attachment(
        root: &Path,
        generation: GenerationId,
        ticket: &OperationId,
        #[cfg(any(test, feature = "test-support"))] diagnose: bool,
    ) -> Result<(), ControlError> {
        Self::unwind_attachment_until(
            root,
            generation,
            ticket,
            Instant::now() + COMMITTED_LEASE_CONTENTION,
            #[cfg(any(test, feature = "test-support"))]
            diagnose,
            #[cfg(test)]
            || {},
        )
    }

    fn unwind_attachment_until(
        root: &Path,
        generation: GenerationId,
        ticket: &OperationId,
        deadline: Instant,
        #[cfg(any(test, feature = "test-support"))] diagnose: bool,
        #[cfg(test)] mut on_contention: impl FnMut(),
    ) -> Result<(), ControlError> {
        // A reservation may exist already. Wait only for its observation lock;
        // never replay native attachment, lease reads or a publication effect.
        let acquired = loop {
            match LeaseGuard::acquire(root, generation) {
                Err(error) if crate::lock_is_contended(&error) && Instant::now() < deadline => {
                    #[cfg(test)]
                    on_contention();
                    std::thread::sleep(
                        Duration::from_millis(5)
                            .min(deadline.saturating_duration_since(Instant::now())),
                    );
                }
                outcome => break outcome,
            }
        };
        #[cfg(any(test, feature = "test-support"))]
        if let Err(error) = &acquired {
            AttachFailureDiagnostic::UnwindAcquire(error).report(diagnose);
        }
        let guard = acquired.map_err(|_| ControlError::CommittedButNotPublished)?;
        let read = guard.read();
        #[cfg(any(test, feature = "test-support"))]
        if let Err(error) = &read {
            AttachFailureDiagnostic::UnwindRead(error).report(diagnose);
        }
        let mut lease = read.map_err(|_| ControlError::CommittedButNotPublished)?;
        if lease.last_attachment.as_ref() == Some(ticket) {
            #[cfg(any(test, feature = "test-support"))]
            AttachFailureDiagnostic::UnwindCommitted.report(diagnose);
            return Err(ControlError::CommittedButNotPublished);
        }
        if lease
            .pending
            .as_ref()
            .is_some_and(|pending| &pending.ticket == ticket)
        {
            lease.pending = None;
            let publication = guard.replace(&mut lease);
            #[cfg(any(test, feature = "test-support"))]
            if let Err(error) = &publication {
                AttachFailureDiagnostic::UnwindPublish(error).report(diagnose);
            }
            publication.map_err(|_| ControlError::CommittedButNotPublished)?;
        }
        Ok(())
    }

    /// Poll after the frontend has adopted the deferred recovery snapshot.
    /// Busy means not committed, not successful ownership or readiness.
    pub fn attachment_outcome<G>(
        &self,
        authority: &AttachmentAuthority,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<Option<TemporaryLease>, ControlError> {
        self.with_authorized_lease(authority, Effect::Attach, admit, |_, lease| {
            if lease
                .pending
                .as_ref()
                .is_some_and(|pending| pending.ticket == authority.ticket)
            {
                return Err(
                    if lease
                        .pending
                        .as_ref()
                        .is_some_and(|pending| pending.deadline_ms > now_ms())
                    {
                        ControlError::Busy
                    } else {
                        ControlError::Stale
                    },
                );
            }
            Self::committed(authority, &lease)?;
            Ok(authority.expected.clone())
        })
    }

    /// Renew at intervals shorter than 60s while the owning channel is alive.
    /// A heartbeat is lease maintenance, never shell input or a reconnect.
    pub fn maintain_lease<G>(
        &self,
        authority: &AttachmentAuthority,
        disconnect: Option<DetachKind>,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<Option<DetachmentReceipt>, ControlError> {
        self.with_generation_authorized(
            authority,
            Effect::Lease,
            disconnect == Some(DetachKind::Intentional),
            admit,
            |guard, mut lease| {
                Self::committed(authority, &lease)?;
                if lease.temporary.is_none() {
                    let Some(kind) = disconnect else {
                        return Ok(None);
                    };
                    lease.writer_epoch = lease
                        .writer_epoch
                        .next()
                        .map_err(|_| ControlError::Storage)?;
                    lease.pending = None;
                    lease.connected = false;
                    guard.replace(&mut lease).map_err(storage_error)?;
                    let mut receipt_authority = authority.clone();
                    receipt_authority.writer_epoch = lease.writer_epoch;
                    return Ok(Some(DetachmentReceipt {
                        authority: receipt_authority,
                        revision: lease.revision,
                        kind,
                    }));
                }
                if lease.stopped {
                    return Ok(Some(DetachmentReceipt {
                        authority: authority.clone(),
                        revision: lease.revision,
                        kind: DetachKind::Intentional,
                    }));
                }
                match disconnect {
                    Some(DetachKind::Intentional) => {
                        lease.stopped = true;
                        lease.publication_paused = false;
                        lease.connected = false;
                    }
                    // A missing bridge heartbeat already starts the same bounded grace.
                    Some(DetachKind::TransportLost) if lease.connected => {
                        lease.connected = false;
                        lease.deadline_ms = Some(now_ms() + 60_000);
                    }
                    Some(DetachKind::TransportLost) => {}
                    None if lease.connected => lease.deadline_ms = Some(now_ms() + 60_000),
                    None => return Err(ControlError::Stale),
                }
                guard.replace(&mut lease).map_err(storage_error)?;
                Ok(disconnect.map(|kind| DetachmentReceipt {
                    authority: authority.clone(),
                    revision: lease.revision,
                    kind,
                }))
            },
        )
    }

    /// Receipt-only Detached publication. This does not authorize terminal
    /// actions, native IPC, renewal, or a claim that the daemon has exited.
    pub fn with_detachment_receipt_authorized<G, T>(
        &self,
        receipt: &DetachmentReceipt,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
        publish: impl FnOnce() -> Result<T, ControlError>,
    ) -> Result<T, ControlError> {
        self.with_generation_authorized(
            &receipt.authority,
            Effect::Lease,
            receipt.kind == DetachKind::Intentional,
            admit,
            |_, lease| {
                Self::committed(&receipt.authority, &lease)?;
                if lease.revision != receipt.revision {
                    return Err(ControlError::Stale);
                }
                publish()
            },
        )
    }

    /// Dropping a pending frontend does not imply its adoption failed. Cancel
    /// under the same lease lock as daemon commit and return the actual outcome.
    pub fn cancel_attachment<G>(
        &self,
        authority: &AttachmentAuthority,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<AttachmentCancellation, ControlError> {
        self.with_authorized_lease(authority, Effect::Attach, admit, |guard, mut lease| {
            if Self::committed(authority, &lease).is_ok() {
                return Ok(AttachmentCancellation::Committed(lease.temporary));
            }
            if lease.pending.as_ref().is_some_and(|pending| {
                pending.ticket == authority.ticket
                    && lease.writer_epoch.next().ok() == Some(authority.writer_epoch)
            }) {
                lease.pending = None;
                guard.replace(&mut lease).map_err(storage_error)?;
                return Ok(AttachmentCancellation::CancelledBeforeCommit);
            }
            Err(ControlError::Stale)
        })
    }

    /// Requests exact-generation termination or freshly authorizes confirmation
    /// that its previously bound native process is authoritatively gone.
    pub fn end<G>(
        &self,
        owner: &PrincipalId,
        target: &Target,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<EndOutcome, ControlError> {
        let mut tx = self.transaction()?;
        let mut admit = scoped_issuance(tx.state.issuance_epoch, admit);
        let (record, _admission) = self.exact(&mut tx, owner, target, Effect::End, &mut admit)?;
        if record.binding.is_some() {
            return Err(ControlError::Denied);
        }
        if matches!(record.phase, Phase::Absent) {
            return Ok(EndOutcome::ObservedEnded);
        }
        let guard = LeaseGuard::acquire(record.root(&self.root), record.generation)
            .map_err(storage_error)?;
        let mut lease = guard.read().map_err(storage_error)?;
        if !record.lease_matches(&lease) {
            return Err(ControlError::Unknown);
        }
        record.revoked |= lease.remote_revoked && !record.known_publication_off(&lease);
        record.phase = Phase::Ending;
        let epoch = if record.epoch.get() > lease.grant.revision.get() {
            record.epoch
        } else {
            lease.grant.revision
        };
        record.epoch = epoch.next().map_err(|_| ControlError::Storage)?;
        lease.stopped = true;
        lease.publication_paused = false;
        lease.grant = record.grant();
        guard.replace(&mut lease).map_err(storage_error)?;
        tx.save()?;
        Ok(EndOutcome::StopRequested)
    }

    /// One stop mutation followed only by observation of that exact generation.
    /// The caller supplies its already-running request's absolute deadline.
    pub fn end_until<G>(
        &self,
        owner: &PrincipalId,
        target: &Target,
        until: Instant,
        cancelled: &AtomicBool,
        mut admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<EndOutcome, ControlError> {
        let check = || {
            if cancelled.load(Ordering::Acquire) {
                Err(ControlError::Cancelled)
            } else if Instant::now() >= until {
                Err(ControlError::CommittedButNotPublished)
            } else {
                Ok(())
            }
        };
        check()?;
        let mut admit = |state: &AdmissionState| {
            check()?;
            admit(state)
        };
        // end owns and releases its transaction, native lease and policy guard
        // before returning. Waiting must never prevent the daemon reading stop.
        if self.end(owner, target, &mut admit)? == EndOutcome::ObservedEnded {
            check()?;
            return Ok(EndOutcome::ObservedEnded);
        }
        Self::wait_for_end(until, cancelled, || {
            self.observe_end(owner, target, &mut admit)
        })
    }

    fn wait_for_end(
        until: Instant,
        cancelled: &AtomicBool,
        mut observe: impl FnMut() -> Result<bool, ControlError>,
    ) -> Result<EndOutcome, ControlError> {
        let check = || {
            if cancelled.load(Ordering::Acquire) {
                Err(ControlError::Cancelled)
            } else if Instant::now() >= until {
                Err(ControlError::CommittedButNotPublished)
            } else {
                Ok(())
            }
        };
        loop {
            check()?;
            match observe() {
                Ok(true) => {
                    check()?;
                    return Ok(EndOutcome::ObservedEnded);
                }
                Ok(false) | Err(ControlError::Busy) => {}
                Err(error) => return Err(error),
            }
            // All observation locks/guards were dropped before this wait.
            std::thread::sleep(
                Duration::from_millis(10).min(until.saturating_duration_since(Instant::now())),
            );
        }
    }

    fn observe_end<G>(
        &self,
        owner: &PrincipalId,
        target: &Target,
        admit: &mut impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<bool, ControlError> {
        let mut tx = self.transaction()?;
        let mut admit = scoped_issuance(tx.state.issuance_epoch, admit);
        let record = tx
            .state
            .sessions
            .get_mut(&target.logical)
            .ok_or(ControlError::Denied)?;
        if &record.owner != owner || record.binding.is_some() {
            return Err(ControlError::Denied);
        }
        if record.revoked || !record.profile_enabled {
            return Err(ControlError::Revoked);
        }
        if record.generation != target.generation {
            return Err(ControlError::Stale);
        }
        if record.artifacts_retired || record.identity.is_none() {
            return Err(ControlError::Unknown);
        }
        if !matches!(record.phase, Phase::Ending | Phase::Absent) {
            return Err(ControlError::Stale);
        }
        {
            let guard = LeaseGuard::acquire(record.root(&self.root), record.generation)
                .map_err(storage_error)?;
            let lease = guard.read().map_err(|_| ControlError::Unknown)?;
            if !lease.stopped
                || !record.lease_matches(&lease)
                || !same_grant(&record.grant(), &lease.grant)
            {
                return Err(ControlError::Unknown);
            }
        }
        self.reconcile_observation(record, true)?;
        if record.revoked {
            return Err(ControlError::Revoked);
        }
        if !matches!(record.phase, Phase::Absent) {
            return Ok(false);
        }
        // Reuse the exact ended-generation lease and fresh End authorization
        // fence. No pending/Unknown grant is promoted to remote authority.
        let (_, _admission) = self.exact(&mut tx, owner, target, Effect::End, &mut admit)?;
        Ok(true)
    }

    /// Intentional cancellation after creation committed but before adoption.
    /// A pending or committed transfer makes this original authority stale.
    pub fn cancel_initial_lease<G>(
        &self,
        authority: &InitialLeaseAuthority,
        admit: impl FnMut(&AdmissionState) -> Result<G, ControlError>,
    ) -> Result<EndOutcome, ControlError> {
        if authority.root != self.root {
            return Err(ControlError::Denied);
        }
        let mut tx = self.transaction()?;
        let mut admit = scoped_issuance(tx.state.issuance_epoch, admit);
        let (record, _admission) = self.exact(
            &mut tx,
            &authority.grant.owner,
            &authority.target,
            Effect::Lease,
            &mut admit,
        )?;
        let guard = LeaseGuard::acquire(&self.root, record.generation).map_err(storage_error)?;
        let mut lease = guard.read().map_err(storage_error)?;
        if !same_grant(&record.grant(), &authority.grant)
            || lease.writer_epoch.get() != 1
            || lease.connected
            || lease.pending.is_some()
            || lease.last_attachment.is_some()
            || lease.temporary.as_ref() != Some(&authority.binding)
        {
            return Err(ControlError::Stale);
        }
        if lease.expired() {
            return Err(ControlError::Ended);
        }
        record.phase = Phase::Ending;
        record.epoch = record.epoch.next().map_err(|_| ControlError::Storage)?;
        lease.stopped = true;
        lease.publication_paused = false;
        lease.grant = record.grant();
        guard.replace(&mut lease).map_err(storage_error)?;
        tx.save()?;
        Ok(EndOutcome::StopRequested)
    }

    /// Protected LOCAL consent revocation only, not a remotely callable admin
    /// operation. Persistent shells survive; temporary leases retain their cap.
    pub fn revoke_local(
        &self,
        owner: &PrincipalId,
        logical: &LogicalSessionId,
    ) -> Result<(), ControlError> {
        let mut tx = self.transaction()?;
        let record = tx
            .state
            .sessions
            .get_mut(logical)
            .ok_or(ControlError::Denied)?;
        if &record.owner != owner {
            return Err(ControlError::Denied);
        }
        if record.artifacts_retired {
            record.epoch = record.epoch.next().map_err(|_| ControlError::Storage)?;
            record.revoked = true;
            return tx.save();
        }
        let guard = LeaseGuard::acquire(record.root(&self.root), record.generation)
            .map_err(storage_error)?;
        let mut lease = guard.read().map_err(storage_error)?;
        lease.pending = None;
        lease.remote_revoked = true;
        lease.publication_paused = false;
        let epoch = if record.epoch.get() > lease.grant.revision.get() {
            record.epoch
        } else {
            lease.grant.revision
        };
        record.epoch = epoch.next().map_err(|_| ControlError::Storage)?;
        record.revoked = true;
        lease.grant = record.grant();
        guard.replace(&mut lease).map_err(storage_error)?;
        tx.save()
    }

    fn retire_artifacts(
        &self,
        tx: &mut Transaction,
        logical: &LogicalSessionId,
    ) -> Result<(), ControlError> {
        let record = tx.state.sessions.get(logical).ok_or(ControlError::Denied)?;
        if record.binding.is_some() {
            return Err(ControlError::Denied);
        }
        let _start = detached::lock_native_start_in(&self.root, &record.name)
            .map_err(|_| ControlError::Busy)?;
        let mut native_pid = record.identity.as_ref().map(|identity| identity.pid);
        let mut sealed = None;
        if !record.artifacts_retired {
            let guard =
                LeaseGuard::reserve(&self.root, record.generation).map_err(storage_error)?;
            let mut lease = match guard.read() {
                Ok(lease) => lease,
                Err(error)
                    if error.kind() == io::ErrorKind::NotFound && record.identity.is_none() =>
                {
                    let temporary =
                        matches!(record.lifetime, Lifetime::Temporary { .. }).then(|| {
                            TemporaryLease {
                                lease: LeaseId::new(),
                                epoch: Epoch::new(1).expect("nonzero epoch"),
                                attachment: AttachmentId::new(),
                            }
                        });
                    let lease = DaemonLease {
                        version: 1,
                        name: record.name.clone(),
                        generation: record.generation,
                        revision: 1,
                        lifetime: record.lifetime,
                        deadline_ms: temporary.as_ref().map(|_| now_ms()),
                        temporary,
                        connected: false,
                        stopped: true,
                        remote_revoked: record.revoked || !record.profile_enabled,
                        publication_paused: false,
                        pending: None,
                        last_attachment: None,
                        grant: record.grant(),
                        writer_epoch: Epoch::new(1).expect("nonzero epoch"),
                        native_pid: None,
                    };
                    guard.create(&lease).map_err(storage_error)?;
                    lease
                }
                Err(_) => return Err(ControlError::Unknown),
            };
            if !record.lease_matches(&lease) {
                return Err(ControlError::Unknown);
            }
            if lease.remote_revoked && !record.revoked && !record.known_publication_off(&lease) {
                let record = tx
                    .state
                    .sessions
                    .get_mut(logical)
                    .ok_or(ControlError::Storage)?;
                record.revoked = true;
                record.epoch = lease.grant.revision;
                tx.save()?;
                return Err(ControlError::Revoked);
            }
            lease.stopped = true;
            lease.publication_paused = false;
            lease.pending = None;
            native_pid = lease.native_pid.or(native_pid);
            guard.replace(&mut lease).map_err(storage_error)?;
            sealed = Some(guard);
        }
        let record = &tx.state.sessions[logical];
        let retirement = detached::prove_host_reservation_absence(
            &self.root,
            &record.name,
            record.generation.get(),
            record.native().as_ref(),
            native_pid,
            &record.fingerprint,
        )
        .map_err(|error| {
            if crate::lock_is_contended(&error) {
                ControlError::Busy
            } else {
                ControlError::Unknown
            }
        })?;
        let record = tx
            .state
            .sessions
            .get_mut(logical)
            .ok_or(ControlError::Storage)?;
        if !record.artifacts_retired {
            record.phase = Phase::Absent;
            record.epoch = record.epoch.next().map_err(|_| ControlError::Storage)?;
            record.identity = retirement.identity.as_ref().map(|identity| Identity {
                pid: identity.pid,
                endpoint: identity.endpoint.clone(),
            });
            record.artifacts_retired = true;
            tx.save()?;
        }
        let record = &tx.state.sessions[logical];
        detached::remove_host_generation_artifacts(
            &self.root,
            record.generation.get(),
            record.launch.as_str(),
            &retirement,
        )
        .map_err(|_| ControlError::Unknown)?;
        drop(sealed);
        Ok(())
    }

    /// LOCAL maintenance. Known absence may be reclaimed; uncertain creation
    /// first seals future helpers and requires positive native absence proof.
    /// Live revoked daemons remain counted and remotely inaccessible.
    /// Contention cannot mask foreign-owner denial when the protected checkpoint
    /// is readable. This read-only check never authorizes retirement.
    pub fn retire_local(&self, owner: &PrincipalId, target: &Target) -> Result<(), ControlError> {
        let mut tx = match self.transaction() {
            Err(ControlError::Busy) => {
                let directory =
                    storage::private_directory(&self.root, false).map_err(storage_error)?;
                let bytes = storage::read_private(&directory, Path::new(STATE_FILE), STATE_LIMIT)
                    .map_err(storage_error)?;
                let state: State =
                    serde_json::from_slice(&bytes).map_err(|_| ControlError::Storage)?;
                return Err(
                    if state
                        .sessions
                        .get(&target.logical)
                        .is_none_or(|record| &record.owner != owner)
                    {
                        ControlError::Denied
                    } else {
                        ControlError::Busy
                    },
                );
            }
            result => result?,
        };
        let record = tx
            .state
            .sessions
            .get(&target.logical)
            .ok_or(ControlError::Denied)?;
        if &record.owner != owner {
            return Err(ControlError::Denied);
        }
        if record.generation != target.generation {
            return Err(ControlError::Stale);
        }
        if record.revoked {
            return Err(ControlError::Revoked);
        }
        if !matches!(record.phase, Phase::Absent | Phase::Launching) {
            return Err(ControlError::Busy);
        }
        self.retire_artifacts(&mut tx, &target.logical)?;
        tx.state.sessions.remove(&target.logical);
        tx.rotate_issuance()
    }

    /// LOCAL observation only; never adopts a frontend or restores sharing.
    pub fn observe_local(
        &self,
        owner: &PrincipalId,
        target: &Target,
    ) -> Result<LocalObservation, ControlError> {
        let mut tx = self.transaction()?;
        let record = tx
            .state
            .sessions
            .get_mut(&target.logical)
            .ok_or(ControlError::Denied)?;
        if &record.owner != owner {
            return Err(ControlError::Denied);
        }
        if record.generation != target.generation {
            return Err(ControlError::Stale);
        }
        let mut next = record.clone();
        self.reconcile_native(&mut next)?;
        if !next.artifacts_retired {
            self.sync_grant(&mut next)?;
        }
        *record = next;
        let unbound_end = matches!(record.phase, Phase::Ending) && record.identity.is_none();
        tx.save()?;
        if unbound_end {
            self.retire_artifacts(&mut tx, &target.logical)?;
        }
        let record = &tx.state.sessions[&target.logical];
        let state = match record.phase {
            Phase::Absent => Lookup::Absent,
            Phase::Running => Lookup::Running(target.clone()),
            Phase::Launching | Phase::Ending => Lookup::Unknown,
        };
        Ok(LocalObservation {
            target: record.target(),
            revision: record.epoch,
            revoked: record.revoked,
            state,
        })
    }

    /// LOCAL exact-generation stop, including an unshared owned daemon.
    pub fn end_local(
        &self,
        owner: &PrincipalId,
        target: &Target,
    ) -> Result<EndOutcome, ControlError> {
        let mut tx = self.transaction()?;
        let record = tx
            .state
            .sessions
            .get_mut(&target.logical)
            .ok_or(ControlError::Denied)?;
        if &record.owner != owner {
            return Err(ControlError::Denied);
        }
        if record.generation != target.generation {
            return Err(ControlError::Stale);
        }
        if record.binding.is_some() {
            return Err(ControlError::Denied);
        }
        if matches!(record.phase, Phase::Absent) {
            return Err(ControlError::Ended);
        }
        let guard = LeaseGuard::acquire(&self.root, record.generation).map_err(storage_error)?;
        let mut lease = guard.read().map_err(storage_error)?;
        if !record.lease_matches(&lease) {
            return Err(ControlError::Unknown);
        }
        record.revoked |= lease.remote_revoked && !record.known_publication_off(&lease);
        record.phase = Phase::Ending;
        let epoch = if record.epoch.get() > lease.grant.revision.get() {
            record.epoch
        } else {
            lease.grant.revision
        };
        record.epoch = epoch.next().map_err(|_| ControlError::Storage)?;
        lease.stopped = true;
        lease.publication_paused = false;
        lease.pending = None;
        lease.grant = record.grant();
        guard.replace(&mut lease).map_err(storage_error)?;
        tx.save()?;
        Ok(EndOutcome::StopRequested)
    }

    /// Explicit new LOCAL consent after exact authoritative end. This is the
    /// only path that can retire a revoked logical fence.
    pub fn reconfirm_local(
        &self,
        owner: &PrincipalId,
        target: &Target,
        revision: Epoch,
    ) -> Result<(), ControlError> {
        let mut tx = self.transaction()?;
        let record = tx
            .state
            .sessions
            .get(&target.logical)
            .ok_or(ControlError::Denied)?;
        if &record.owner != owner {
            return Err(ControlError::Denied);
        }
        if record.generation != target.generation || record.epoch != revision {
            return Err(ControlError::Stale);
        }
        if !record.revoked || !matches!(record.phase, Phase::Absent) {
            return Err(ControlError::Busy);
        }
        self.retire_artifacts(&mut tx, &target.logical)?;
        tx.state.sessions.remove(&target.logical);
        tx.rotate_issuance()
    }
}

fn native_slot(slot: usize) -> String {
    format!("hs-slot-{slot:02}")
}

fn terminal_size() -> TerminalSize {
    TerminalSize::new(80, 24).expect("valid terminal size")
}

fn profile(recipe: &Recipe) -> Result<LocalProfile, ControlError> {
    // Resolve only a fresh launch. Existing generations retain their original
    // executable/arguments/cwd and never rerun shell startup on attachment.
    #[cfg(unix)]
    let (home, shell, path) = (
        festerm_unix_security::current_user_home().map_err(|_| ControlError::Invalid)?,
        Some(festerm_unix_security::current_user_shell().map_err(|_| ControlError::Invalid)?),
        None::<std::ffi::OsString>,
    );
    #[cfg(windows)]
    let (home, shell, path) = {
        let (home, path) = festerm_windows_security::current_user_profile_and_path()
            .map_err(|_| ControlError::Invalid)?;
        (home, None::<PathBuf>, path)
    };
    profile_for_account(recipe, &home, shell.as_deref(), path.as_deref())
}

fn profile_for_account(
    recipe: &Recipe,
    home: &Path,
    shell: Option<&Path>,
    path: Option<&std::ffi::OsStr>,
) -> Result<LocalProfile, ControlError> {
    let local = profile_with_defaults(recipe, home, shell, path)?;
    #[cfg(unix)]
    let local = if let Some(shell) = shell {
        // A fresh generic default is itself a login shell. Preparing its PATH
        // with another login first would apply startup twice. Explicit and
        // journaled effective recipes retain their existing preparation path.
        if recipe.shell.is_none()
            && recipe.args.is_empty()
            && local.executable() == shell
            && local.arguments() == [std::ffi::OsString::from("-l")]
        {
            local
        } else {
            festerm_pty::login_environment::with_corrected_local_path(
                local,
                shell.as_os_str(),
                home,
            )
        }
    } else {
        local
    };
    detached::normalize_spawn_profile(&local).map_err(|_| ControlError::Invalid)
}

fn profile_with_defaults(
    recipe: &Recipe,
    home: &Path,
    shell: Option<&Path>,
    path: Option<&std::ffi::OsStr>,
) -> Result<LocalProfile, ControlError> {
    let mut local = match &recipe.shell {
        Some(program) => LocalProfile::new(program)
            .with_arguments(recipe.args.iter().map(std::ffi::OsString::from)),
        None => {
            let defaults =
                festerm_pty::default_local_profile_for_user(true, shell.map(Path::as_os_str), path)
                    .map_err(|_| ControlError::Invalid)?;
            if recipe.args.is_empty() {
                defaults
            } else {
                defaults.with_arguments(recipe.args.iter().map(std::ffi::OsString::from))
            }
        }
    };
    local = local.with_working_directory(recipe.cwd.as_deref().map(Path::new).unwrap_or(home));
    Ok(with_host_environment_defaults(local, home, path))
}

fn with_host_environment_defaults(
    local: LocalProfile,
    home: &Path,
    path: Option<&std::ffi::OsStr>,
) -> LocalProfile {
    use festerm_pty::EnvironmentPolicy;
    let mut overrides = match local.environment() {
        EnvironmentPolicy::Clear(_) => return local,
        EnvironmentPolicy::InheritWith(existing) => existing.clone(),
        EnvironmentPolicy::Inherit => BTreeMap::new(),
    };
    let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let present = |values: &BTreeMap<std::ffi::OsString, std::ffi::OsString>, name: &str| {
        values.keys().any(|key| {
            if cfg!(windows) {
                key.to_string_lossy().eq_ignore_ascii_case(name)
            } else {
                key == name
            }
        })
    };
    if !present(&overrides, key) {
        overrides.insert(key.into(), home.as_os_str().to_owned());
    }
    if let Some(path) = path {
        if !present(&overrides, "PATH") {
            overrides.insert("PATH".into(), path.to_owned());
        }
    }
    local.with_environment(EnvironmentPolicy::InheritWith(overrides))
}

#[cfg(test)]
#[path = "host_profile_admission_tests.rs"]
mod profile_admission_tests;

#[cfg(test)]
#[path = "host_shell_defaults_tests.rs"]
mod shell_defaults_tests;
