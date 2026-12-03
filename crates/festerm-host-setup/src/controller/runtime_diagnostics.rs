//! Bounded historical evidence only. Never an admission, liveness or retry input.
use super::{managed, read_run_record, RunRecord, Store};
use crate::diagnostics::{self, Category};
use festerm_sessiond::private_storage;
use festerm_tunnel_bridge::relay::{
    allowlisted_os_code, OuterIoKind, OuterTransportDetail, WebSocketErrorKind,
};
use festerm_tunnel_bridge::{relay::HostFailureDisposition, worker_log::WorkerLog};
use std::{collections::BTreeMap, io, path::Path};

// WorkerLog checks rotation before appending: permit its one bounded final-line
// overshoot, never an unbounded file read. The stricter per-line cap still applies.
const FILE_BYTES: usize = 256 * 1024 + 1024;
const LINE_BYTES: usize = 1024;
const LINE_COUNT: usize = 2048;
const RECORD_COUNT: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    HelperValidation,
    InitialPolicyPrepare,
    RelayOpen,
    PolicyRefresh,
    RuntimeServe,
    RelayCleanup,
    PolicyWatch,
    HistoryPersist,
    OrdinaryOwnerDigest,
    OrdinaryCloudDigest,
    OrdinaryIdentityBefore,
    OrdinaryIdentityAfter,
    OrdinaryRenewal,
    OrdinaryRenewalContext,
    OrdinaryRenewalPreflight,
    OrdinaryRenewalObserver,
    OrdinaryRenewalPublication,
}
impl Phase {
    pub fn code(self) -> &'static str {
        match self {
            Self::HelperValidation => "helper_validation",
            Self::InitialPolicyPrepare => "initial_policy_prepare",
            Self::RelayOpen => "relay_open",
            Self::PolicyRefresh => "policy_refresh",
            Self::RuntimeServe => "runtime_serve",
            Self::RelayCleanup => "relay_cleanup",
            Self::PolicyWatch => "policy_watch",
            Self::HistoryPersist => "history_persist",
            Self::OrdinaryOwnerDigest => "ordinary_owner_digest_changed",
            Self::OrdinaryCloudDigest => "ordinary_cloud_digest_changed",
            Self::OrdinaryIdentityBefore => "ordinary_identity_not_ready_before",
            Self::OrdinaryIdentityAfter => "ordinary_identity_not_ready_after",
            Self::OrdinaryRenewal => "ordinary_inplace_renewal",
            Self::OrdinaryRenewalContext => "ordinary_renewal_context",
            Self::OrdinaryRenewalPreflight => "ordinary_renewal_preflight",
            Self::OrdinaryRenewalObserver => "ordinary_renewal_observer",
            Self::OrdinaryRenewalPublication => "ordinary_renewal_publication",
        }
    }
    fn parse(code: &str) -> Option<Self> {
        [
            Self::HelperValidation,
            Self::InitialPolicyPrepare,
            Self::RelayOpen,
            Self::PolicyRefresh,
            Self::RuntimeServe,
            Self::RelayCleanup,
            Self::PolicyWatch,
            Self::HistoryPersist,
            Self::OrdinaryOwnerDigest,
            Self::OrdinaryCloudDigest,
            Self::OrdinaryIdentityBefore,
            Self::OrdinaryIdentityAfter,
            Self::OrdinaryRenewal,
            Self::OrdinaryRenewalContext,
            Self::OrdinaryRenewalPreflight,
            Self::OrdinaryRenewalObserver,
            Self::OrdinaryRenewalPublication,
        ]
        .into_iter()
        .find(|phase| phase.code() == code)
    }

    fn renewal_failure_boundary(self) -> bool {
        matches!(
            self,
            Self::OrdinaryRenewalContext
                | Self::OrdinaryRenewalPreflight
                | Self::OrdinaryRenewalObserver
                | Self::OrdinaryRenewalPublication
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Ok,
    Error,
    Closed,
    Cancelled,
}
impl Outcome {
    pub fn code(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Error => "error",
            Self::Closed => "closed",
            Self::Cancelled => "cancelled",
        }
    }
    fn parse(code: &str) -> Option<Self> {
        [Self::Ok, Self::Error, Self::Closed, Self::Cancelled]
            .into_iter()
            .find(|outcome| outcome.code() == code)
    }
}

// These are the existing relay's closed taxonomy, never error Display text.
const OUTER: &[&str] = &[
    "host.outer_closed",
    "host.outer_peer_disconnected",
    "host.outer_protocol_inconsistent",
    "host.outer_packet_auth",
    "host.outer_auth_state",
    "host.outer_algorithm_negotiation",
    "host.outer_unknown_algorithm",
    "host.outer_key_verification",
    "host.outer_key_exchange",
    "host.outer_packet_size",
    "host.outer_channel_state",
    "host.outer_channel",
    "host.outer_pending_limit",
    "host.outer_decryption",
    "host.outer_key_decode",
    "host.outer_ssh_key_decode",
    "host.outer_encoding",
    "host.outer_utf8",
    "host.outer_task",
    "host.outer_deadline",
    "host.outer_configuration",
    "host.outer_strict_exchange",
    "host.outer_protocol",
    "host.outer_request_denied",
    "host.outer_transport",
    "host.outer_timeout",
    "host.outer_other",
    "host.outer_channel_closed",
];
const CATEGORIES: &[(&str, Category)] = &[
    ("registration", Category::Registration),
    ("cancelled", Category::Cancelled),
    ("expired", Category::Expired),
    ("denied", Category::Denied),
    ("network", Category::Network),
    ("response", Category::Response),
    ("account_changed", Category::AccountChanged),
    ("identity_changed", Category::IdentityChanged),
    ("tunnel_not_found", Category::TunnelNotFound),
    ("tunnel", Category::Tunnel),
    ("ambiguous", Category::Ambiguous),
    ("store", Category::Store),
    ("busy", Category::Busy),
    ("rate_limited", Category::RateLimited),
    ("provider_rejected", Category::ProviderRejected),
    ("unsupported_user_acl", Category::UnsupportedUserAcl),
    ("unsupported_protocol", Category::UnsupportedProtocol),
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Record {
    pub timestamp: String,
    pub pid: u32,
    pub epoch: u64,
    pub run_id: uuid::Uuid,
    pub phase: Phase,
    pub outcome: Outcome,
    pub outer: Option<&'static str>,
    pub disposition: Option<HostFailureDisposition>,
    pub outer_detail: Option<OuterTransportDetail>,
    pub category: Option<Category>,
    pub http_status: Option<u16>,
    pub os_code: Option<i32>,
    pub correlation: Correlation,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Correlation {
    RuntimeRecord,
    ManagedHistory,
}

// Foreground setup precedes any runtime reservation. Never fabricate a run ID.
// WorkerLog does not reacquire the installation lease held by owner snapshots.
pub(super) fn foreground_owner_event(
    state: &Path,
    epoch: u64,
    event: crate::enrollment::OwnerAdmissionEvent,
) {
    use crate::enrollment::OwnerAdmissionEvent;
    let (stage, outcome, category) = match event {
        OwnerAdmissionEvent::Begin(stage) => (stage, "begin", "none"),
        OwnerAdmissionEvent::Pass(stage) => (stage, "ok", "none"),
        OwnerAdmissionEvent::Fail(stage, reason) => (stage, "error", reason.code()),
    };
    WorkerLog::new(state).event(
        "host.owner_setup",
        &[
            ("epoch", &epoch.to_string()),
            ("stage", stage.code()),
            ("outcome", outcome),
            ("category", category),
        ],
    );
}

pub(super) struct Log {
    writer: WorkerLog,
    epoch: u64,
    run_id: Option<uuid::Uuid>,
}
impl Log {
    /// Separate line kind: old readers reject it without changing strict run
    /// history or mistaking a pre-serve admission observation for serving.
    pub(super) fn owner_admission(&self, event: crate::enrollment::OwnerAdmissionEvent) {
        use crate::enrollment::OwnerAdmissionEvent;
        let Some(run_id) = self.run_id else { return };
        let (stage, outcome, category) = match event {
            OwnerAdmissionEvent::Begin(stage) => (stage, "begin", "none"),
            OwnerAdmissionEvent::Pass(stage) => (stage, "ok", "none"),
            OwnerAdmissionEvent::Fail(stage, reason) => (stage, "error", reason.code()),
        };
        self.writer.event(
            "host.owner_admission",
            &[
                ("epoch", &self.epoch.to_string()),
                ("run", &run_id.to_string()),
                ("stage", stage.code()),
                ("outcome", outcome),
                ("category", category),
            ],
        );
    }

    pub(super) fn new(state: &Path, run: &RunRecord) -> Self {
        Self {
            writer: WorkerLog::new(state),
            epoch: run.epoch,
            run_id: uuid::Uuid::parse_str(&run.run_id)
                .ok()
                .filter(|id| id.to_string() == run.run_id),
        }
    }
    pub(super) fn readiness(
        &self,
        event: crate::ordinary::ReadinessEvent,
        error: Option<&io::Error>,
    ) {
        use crate::ordinary::{ReadinessEvent, RenewalStage};
        let phase = match event {
            ReadinessEvent::OwnerDigestChanged => Phase::OrdinaryOwnerDigest,
            ReadinessEvent::CloudDigestChanged => Phase::OrdinaryCloudDigest,
            ReadinessEvent::IdentityNotReadyBefore => Phase::OrdinaryIdentityBefore,
            ReadinessEvent::IdentityNotReadyAfter => Phase::OrdinaryIdentityAfter,
            ReadinessEvent::RenewalOk | ReadinessEvent::RenewalError(_) => Phase::OrdinaryRenewal,
        };
        self.event(
            phase,
            if event == ReadinessEvent::RenewalOk {
                Outcome::Ok
            } else {
                Outcome::Error
            },
            error,
            None,
            None,
        );
        if let ReadinessEvent::RenewalError(stage) = event {
            // Keep the original row for readers that predate the boundary codes.
            let phase = match stage {
                RenewalStage::Context => Phase::OrdinaryRenewalContext,
                RenewalStage::Preflight => Phase::OrdinaryRenewalPreflight,
                RenewalStage::Observer => Phase::OrdinaryRenewalObserver,
                RenewalStage::Publication => Phase::OrdinaryRenewalPublication,
            };
            self.event(phase, Outcome::Error, error, None, None);
        }
    }

    /// Additive line kind: the strict legacy runtime row stays unchanged.
    pub(super) fn outer_detail(&self, detail: OuterTransportDetail) {
        let Some(run_id) = self.run_id else {
            return;
        };
        let os = detail
            .os_code
            .and_then(allowlisted_os_code)
            .map(|v| v.to_string())
            .unwrap_or_else(|| "none".into());
        self.writer.event(
            "host.outer_detail",
            &[
                ("epoch", &self.epoch.to_string()),
                ("run", &run_id.to_string()),
                ("io", detail.io_kind.code()),
                (
                    "ws",
                    detail
                        .websocket
                        .map(WebSocketErrorKind::code)
                        .unwrap_or("none"),
                ),
                ("os", &os),
            ],
        );
    }

    pub(super) fn event(
        &self,
        phase: Phase,
        outcome: Outcome,
        error: Option<&io::Error>,
        outer: Option<&str>,
        disposition: Option<HostFailureDisposition>,
    ) {
        let Some(run_id) = self.run_id else { return };
        let diagnostic = error.and_then(diagnostics::from_io_error);
        let failure_category = diagnostic.map(|value| value.category).or_else(|| {
            if !phase.renewal_failure_boundary() || outcome != Outcome::Error {
                return None;
            }
            let error = error?;
            if crate::cloud::is_cancelled(error) {
                Some(Category::Cancelled)
            } else if error.kind() == io::ErrorKind::WouldBlock {
                Some(Category::Busy)
            } else {
                None
            }
        });
        let category = failure_category
            .and_then(|value| {
                CATEGORIES
                    .iter()
                    .find(|(_, category)| *category == value)
                    .map(|(code, _)| *code)
            })
            .unwrap_or("none");
        let status = diagnostic
            .and_then(|value| value.http_status)
            .map(|value| value.to_string())
            .unwrap_or_else(|| "none".into());
        let os = error
            .and_then(io::Error::raw_os_error)
            .map(|value| value.to_string())
            .unwrap_or_else(|| "none".into());
        let outer = outer
            .and_then(|value| OUTER.iter().copied().find(|code| *code == value))
            .unwrap_or("not_observed");
        let disposition = match disposition {
            Some(HostFailureDisposition::Transient) => "transient",
            Some(HostFailureDisposition::Permanent) => "permanent",
            None => "not_observed",
        };
        // No Display/Debug of an error, and no caller-supplied string field.
        self.writer.event(
            "host.runtime",
            &[
                ("epoch", &self.epoch.to_string()),
                ("run", &run_id.to_string()),
                ("phase", phase.code()),
                ("outcome", outcome.code()),
                ("outer", outer),
                ("disposition", disposition),
                ("category", category),
                ("http", &status),
                ("os", &os),
            ],
        );
    }
}

fn optional<T>(value: &str, parse: impl FnOnce(&str) -> Option<T>) -> Option<Option<T>> {
    if value == "none" || value == "not_observed" {
        Some(None)
    } else {
        parse(value).map(Some)
    }
}

fn valid_timestamp(timestamp: &str) -> bool {
    if timestamp.len() != 20
        || timestamp.bytes().enumerate().any(|(i, b)| match i {
            4 | 7 => b != b'-',
            10 => b != b'T',
            13 | 16 => b != b':',
            19 => b != b'Z',
            _ => !b.is_ascii_digit(),
        })
    {
        return false;
    }
    for (range, min, max) in [
        (5..7, 1, 12),
        (8..10, 1, 31),
        (11..13, 0, 23),
        (14..16, 0, 59),
        (17..19, 0, 59),
    ] {
        let Some(value) = timestamp.get(range).and_then(|s| s.parse::<u8>().ok()) else {
            return false;
        };
        if !(min..=max).contains(&value) {
            return false;
        }
    }
    true
}

fn parse(line: &str) -> Option<Record> {
    if line.len() > LINE_BYTES || !line.is_ascii() {
        return None;
    }
    let tokens: Vec<_> = line.split_ascii_whitespace().take(13).collect();
    if tokens.len() != 12 || tokens[2] != "host.runtime" {
        return None;
    }
    let timestamp = tokens[0];
    if !valid_timestamp(timestamp) {
        return None;
    }
    let fields: BTreeMap<_, _> = tokens
        .iter()
        .skip(1)
        .filter(|token| **token != "host.runtime")
        .map(|token| token.split_once('='))
        .collect::<Option<_>>()?;
    if fields.len() != 10
        || fields.keys().copied().collect::<Vec<_>>()
            != [
                "category",
                "disposition",
                "epoch",
                "http",
                "os",
                "outcome",
                "outer",
                "phase",
                "pid",
                "run",
            ]
    {
        return None;
    }
    let pid = fields["pid"].parse().ok()?;
    if pid == 0 {
        return None;
    }
    let run_id = uuid::Uuid::parse_str(fields["run"]).ok()?;
    if run_id.to_string() != fields["run"] {
        return None;
    }
    Some(Record {
        timestamp: timestamp.into(),
        pid,
        epoch: fields["epoch"].parse().ok()?,
        run_id,
        phase: Phase::parse(fields["phase"])?,
        outcome: Outcome::parse(fields["outcome"])?,
        outer: optional(fields["outer"], |value| {
            OUTER.iter().copied().find(|code| *code == value)
        })?,
        outer_detail: None,
        disposition: optional(fields["disposition"], |value| match value {
            "transient" => Some(HostFailureDisposition::Transient),
            "permanent" => Some(HostFailureDisposition::Permanent),
            _ => None,
        })?,
        category: optional(fields["category"], |value| {
            CATEGORIES
                .iter()
                .find(|(code, _)| *code == value)
                .map(|(_, category)| *category)
        })?,
        http_status: optional(fields["http"], |value| {
            value
                .parse::<u16>()
                .ok()
                .filter(|value| (100..=599).contains(value))
        })?,
        os_code: optional(fields["os"], |value| value.parse().ok())?,
        correlation: Correlation::RuntimeRecord,
    })
}

struct DetailRecord {
    pid: u32,
    epoch: u64,
    run_id: uuid::Uuid,
    detail: OuterTransportDetail,
}
fn parse_detail(line: &str) -> Option<DetailRecord> {
    if line.len() > LINE_BYTES || !line.is_ascii() {
        return None;
    }
    let tokens: Vec<_> = line.split_ascii_whitespace().take(9).collect();
    if tokens.len() != 8 || tokens[2] != "host.outer_detail" || !valid_timestamp(tokens[0]) {
        return None;
    }
    let fields: BTreeMap<_, _> = tokens
        .iter()
        .skip(1)
        .filter(|token| **token != "host.outer_detail")
        .map(|token| token.split_once('='))
        .collect::<Option<_>>()?;
    if fields.len() != 6
        || fields.keys().copied().collect::<Vec<_>>() != ["epoch", "io", "os", "pid", "run", "ws"]
    {
        return None;
    }
    let pid = fields["pid"].parse().ok()?;
    if pid == 0 {
        return None;
    }
    let run_id = uuid::Uuid::parse_str(fields["run"]).ok()?;
    if run_id.to_string() != fields["run"] {
        return None;
    }
    Some(DetailRecord {
        pid,
        epoch: fields["epoch"].parse().ok()?,
        run_id,
        detail: OuterTransportDetail {
            io_kind: OuterIoKind::from_code(fields["io"])?,
            websocket: optional(fields["ws"], WebSocketErrorKind::from_code)?,
            os_code: optional(fields["os"], |s| {
                s.parse().ok().and_then(allowlisted_os_code)
            })?,
        },
    })
}

// Attach only to the following cleanup row, never all rows sharing a run.
// RuntimeServe separates attempts even when an in-process retry keeps its run ID.
fn correlate_detail(record: &mut Record, pending: &mut Option<DetailRecord>) {
    if let Some(detail) = pending.take().filter(|d| {
        d.pid == record.pid
            && d.epoch == record.epoch
            && d.run_id == record.run_id
            && record.phase == Phase::RelayCleanup
            && record.outer == Some("host.outer_transport")
    }) {
        record.outer_detail = Some(detail.detail);
    }
}

/// Refresh-only optional history. Missing, old or malformed evidence never fails
/// status observation. Protected history correlates records; it grants no authority.
pub fn read(store: &Store, state: &Path) -> Vec<Record> {
    let managed = managed::last_report(store).ok().flatten();
    read_history(store, state, managed.as_ref()).unwrap_or_default()
}

fn read_history(
    store: &Store,
    state: &Path,
    managed: Option<&managed::Report>,
) -> io::Result<Vec<Record>> {
    let allowed = store.with_locked(|directory, snapshot| {
        let mut allowed = Vec::new();
        if let Some(run) = read_run_record(directory, snapshot)? {
            allowed.push((run.epoch, run.run_id, Correlation::RuntimeRecord));
        }
        if let Some(report) = managed.filter(|report| {
            report.installation == snapshot.installation
                && report.origin == snapshot.origin
                && report.epoch <= snapshot.epoch
        }) {
            if let Some(run) = &report.run_id {
                allowed.push((report.epoch, run.clone(), Correlation::ManagedHistory));
            }
        }
        Ok(allowed)
    })?;
    // Correlation is only a protected-history snapshot. Release the authority
    // lease before all optional log I/O and parsing; history grants no authority.
    if allowed.is_empty() {
        return Ok(Vec::new());
    }
    let logs = private_storage::private_directory(state, false)?;
    let mut records = Vec::new();
    let mut pending_detail = None;
    for name in ["worker.log.1", "worker.log"] {
        let Ok(bytes) = private_storage::read_private(&logs, Path::new(name), FILE_BYTES) else {
            continue;
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        if text.lines().take(LINE_COUNT + 1).count() > LINE_COUNT {
            continue;
        }
        for line in text.lines() {
            if let Some(detail) = parse_detail(line) {
                pending_detail = Some(detail);
                continue;
            }
            if line.split_ascii_whitespace().nth(2) == Some("host.outer_detail") {
                pending_detail = None;
            }
            let Some(mut record) = parse(line) else {
                continue;
            };
            correlate_detail(&mut record, &mut pending_detail);
            if let Some((_, _, correlation)) = allowed
                .iter()
                .rev()
                .find(|(epoch, run, _)| *epoch == record.epoch && *run == record.run_id.to_string())
            {
                record.correlation = *correlation;
                if records.len() == RECORD_COUNT {
                    records.remove(0);
                }
                records.push(record);
            }
        }
    }
    Ok(records)
}

#[cfg(test)]
mod owner_admission_tests {
    use super::*;
    use crate::{
        controller::RunState,
        enrollment::{
            OwnerAdmissionEvent as Event, OwnerAdmissionFailure as Failure,
            OwnerAdmissionStage as Stage,
        },
    };

    #[test]
    fn host_owner_setup_log_has_no_run_and_retains_bounds_and_old_reader_skip() {
        let root = private_storage::private_test_directory();
        foreground_owner_event(
            root.path(),
            6,
            Event::Fail(Stage::PolicyPublish, Failure::Unclassified),
        );
        let text = std::fs::read_to_string(root.path().join("worker.log")).unwrap();
        assert!(text.contains(
            "host.owner_setup epoch=6 stage=policy_publish outcome=error category=unclassified"
        ));
        assert!(text.contains(&format!("pid={} ", std::process::id())));
        assert!(!text.contains("run="));
        assert!(text.len() < LINE_BYTES);
        assert!(parse(text.trim()).is_none());
        std::fs::write(root.path().join("worker.log"), vec![b'x'; 256 * 1024]).unwrap();
        foreground_owner_event(root.path(), 6, Event::Pass(Stage::NativeRegistration));
        assert_eq!(
            std::fs::metadata(root.path().join("worker.log.1"))
                .unwrap()
                .len(),
            256 * 1024
        );
        assert!(
            std::fs::metadata(root.path().join("worker.log"))
                .unwrap()
                .len()
                < LINE_BYTES as u64
        );
        // A missing/unusable log root must not create an installation or panic.
        let absent = root.path().join("absent-private-canary");
        foreground_owner_event(&absent, 6, Event::Begin(Stage::StoreOpen));
        assert!(!absent.exists());
    }

    #[test]
    fn host_owner_admission_log_is_bounded_and_old_runtime_reader_skips_it() {
        let root = private_storage::private_test_directory();
        let run = RunRecord {
            version: 1,
            installation: "public-fixture".into(),
            epoch: 2,
            run_id: uuid::Uuid::new_v4().to_string(),
            state: RunState::Starting,
            failure: None,
        };
        let log = Log::new(root.path(), &run);
        log.event(Phase::HistoryPersist, Outcome::Ok, None, None, None);
        log.owner_admission(Event::Begin(Stage::StoreOpen));
        log.owner_admission(Event::Fail(Stage::AnchorRead, Failure::LockedOrUnavailable));
        log.event(Phase::RuntimeServe, Outcome::Closed, None, None, None);
        let bytes = std::fs::read(root.path().join("worker.log")).unwrap();
        let text = std::str::from_utf8(&bytes).unwrap();
        assert!(text.lines().all(|line| line.len() < LINE_BYTES));
        let parsed: Vec<_> = text.lines().filter_map(parse).collect();
        assert_eq!(
            parsed.len(),
            2,
            "new line kind must not pollute old runtime records"
        );
        assert_eq!(parsed[0].phase, Phase::HistoryPersist);
        assert_eq!(parsed[1].phase, Phase::RuntimeServe);
        assert!(text
            .lines()
            .all(|line| line.contains(&format!("pid={} ", std::process::id()))));
        // Exercise existing rotation with one bounded new-kind append.
        std::fs::write(root.path().join("worker.log"), vec![b'x'; 256 * 1024]).unwrap();
        log.owner_admission(Event::Pass(Stage::Snapshot));
        assert_eq!(
            std::fs::metadata(root.path().join("worker.log.1"))
                .unwrap()
                .len(),
            256 * 1024
        );
        let newest = std::fs::read_to_string(root.path().join("worker.log")).unwrap();
        assert!(newest.len() < LINE_BYTES);
        assert!(newest.contains("host.owner_admission"));
        assert!(parse(newest.trim()).is_none());
    }
}

#[cfg(test)]
mod outer_detail_tests {
    use super::*;
    use crate::controller::RunState;
    fn logged() -> (String, uuid::Uuid) {
        let root = private_storage::private_test_directory();
        let id = uuid::Uuid::new_v4();
        let run = RunRecord {
            version: 1,
            installation: "fixture".into(),
            epoch: 6,
            run_id: id.to_string(),
            state: RunState::Listening,
            failure: None,
        };
        let log = Log::new(root.path(), &run);
        log.event(
            Phase::RuntimeServe,
            Outcome::Closed,
            None,
            Some("host.outer_transport"),
            Some(HostFailureDisposition::Permanent),
        );
        log.outer_detail(OuterTransportDetail {
            io_kind: OuterIoKind::Other,
            websocket: Some(WebSocketErrorKind::AbruptClose),
            os_code: Some(10054),
        });
        log.event(
            Phase::RelayCleanup,
            Outcome::Ok,
            None,
            Some("host.outer_transport"),
            Some(HostFailureDisposition::Permanent),
        );
        (
            std::fs::read_to_string(root.path().join("worker.log")).unwrap(),
            id,
        )
    }
    #[test]
    fn outer_detail_companion_preserves_legacy_rows_and_projects_only_finite_metadata() {
        let (text, _) = logged();
        assert!(text.lines().all(|line| line.len() < LINE_BYTES));
        let old: Vec<_> = text.lines().filter_map(parse).collect();
        assert_eq!(old.len(), 2, "legacy reader ignores only the new companion");
        assert!(old.iter().all(|row| row.outer_detail.is_none()));
        let line = text
            .lines()
            .find(|line| line.contains("host.outer_detail"))
            .unwrap();
        assert!(parse(line).is_none());
        let detail = parse_detail(line).unwrap();
        assert_eq!(detail.detail.io_kind, OuterIoKind::Other);
        assert_eq!(
            detail.detail.websocket,
            Some(WebSocketErrorKind::AbruptClose)
        );
        assert_eq!(detail.detail.os_code, Some(10054));
        let mut cleanup = old[1].clone();
        correlate_detail(&mut cleanup, &mut Some(detail));
        assert_eq!(
            cleanup.outer_detail.unwrap().websocket,
            Some(WebSocketErrorKind::AbruptClose)
        );
        for (from, to) in [
            ("io=other", "io=SECRET"),
            ("ws=abrupt_close", "ws=https://private.invalid/SECRET"),
            ("os=10054", "os=123456789"),
            ("host.outer_detail", "host.runtime"),
        ] {
            assert!(parse_detail(&line.replace(from, to)).is_none());
        }
        assert!(parse_detail(&"x".repeat(LINE_BYTES + 1)).is_none());
    }
    #[test]
    fn outer_detail_wrong_run_epoch_pid_or_attempt_never_attaches_to_runtime_history() {
        let (text, id) = logged();
        let line = text
            .lines()
            .find(|line| line.contains("host.outer_detail"))
            .unwrap();
        let cleanup = text.lines().filter_map(parse).next_back().unwrap();
        for change in ["run", "epoch", "pid", "phase", "outer"] {
            let mut row = cleanup.clone();
            match change {
                "run" => row.run_id = uuid::Uuid::new_v4(),
                "epoch" => row.epoch += 1,
                "pid" => row.pid += 1,
                "phase" => row.phase = Phase::RuntimeServe,
                "outer" => row.outer = Some("host.outer_auth_state"),
                _ => unreachable!(),
            }
            let mut pending = Some(parse_detail(line).unwrap());
            assert_eq!(pending.as_ref().unwrap().run_id, id);
            correlate_detail(&mut row, &mut pending);
            assert!(row.outer_detail.is_none(), "{change}");
            assert!(
                pending.is_none(),
                "a mismatched/next-attempt row consumes stale detail"
            );
            let mut later = cleanup.clone();
            correlate_detail(&mut later, &mut pending);
            assert!(later.outer_detail.is_none());
        }
    }
}
