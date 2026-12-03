//! Client backend for fesTerm's native local session persistence daemon.

mod detached;
pub mod host_control;
pub mod host_lease;
pub mod lifecycle;
pub mod native_binding;
pub mod private_storage;
mod remote;
mod startup_diagnostics;
pub use startup_diagnostics::{StartupDiagnostics, StartupPhase};
#[cfg(unix)]
#[doc(hidden)]
pub mod unix_endpoint;
pub use detached::{
    ensure_detached, ensure_detached_in, ensure_owned_detached_in, spawn_fingerprint,
    verify_spawn_fingerprint_in, DetachedSessionRequest,
};
#[doc(hidden)]
pub use detached::{
    lock_legacy_start_in, lock_native_start_in, normalize_spawn_profile, prepare_native_runtime,
};
pub use remote::{RemoteSessionInventory, RemoteSessionTarget, RemoteSshEndpoint};

/// Queries Windows Job state before reservation, failing closed on query error.
/// Initial Job membership uses the bounded WMI starter route. A false result
/// is not readiness or evidence that the later independent start succeeds.
pub fn independent_host_start_blocked() -> std::io::Result<bool> {
    #[cfg(windows)]
    {
        festerm_windows_job::current_process_child_job_policy().map(|_| false)
    }
    #[cfg(not(windows))]
    {
        Ok(false)
    }
}

use std::{
    collections::{BTreeMap, VecDeque},
    fmt,
    fs::OpenOptions,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use bincode::Options;
#[cfg(any(windows, test))]
use std::fs::{self, File};

#[cfg(unix)]
use std::os::unix::net::UnixStream;

use festerm_core::{ColorScheme, Terminal};
use festerm_pty::{EnvironmentPolicy, LocalProfile};
use festerm_session::{
    noop_session_event_notifier, AutomationEpoch, Session, SessionError, SessionErrorKind,
    SessionEvent, SessionEventNotifier, SessionExit, SessionId, SessionLifecycle, SessionMetrics,
    SessionOperation, SessionSendError, SessionTryReceiveError, ShutdownError, ShutdownResult,
    TerminalSize, DEFAULT_COMMAND_QUEUE_CAPACITY, DEFAULT_EVENT_QUEUE_CAPACITY, MAX_IO_CHUNK_BYTES,
};
use festerm_ssh::PersistentSessionName;
use fs2::FileExt;
use serde::{Deserialize, Serialize};

const POLL_INTERVAL: Duration = Duration::from_millis(20);
const WRITE_TIMEOUT: Duration = Duration::from_secs(1);
#[cfg(windows)]
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const FRAME_MAGIC: &[u8; 4] = b"FSD1";
const FRAME_INPUT: u8 = 1;
const FRAME_RESIZE: u8 = 2;
const FRAME_RECOVERY_SYNC: u8 = 3;
const FRAME_RECOVERY_ADOPTED: u8 = 4;
const MAX_FRAME_BYTES: usize = 64 * 1024;
const SERVER_FRAME_MAGIC: &[u8; 4] = b"FSO1";
const SERVER_FRAME_HEADER_BYTES: usize = 9;
const SERVER_FRAME_OUTPUT: u8 = 1;
const SERVER_FRAME_RECOVERY_SYNC: u8 = 2;
const SERVER_FRAME_STOLEN: u8 = 3;
const SERVER_FRAME_EXITED: u8 = 4;
const SERVER_FRAME_RESIZE_APPLIED: u8 = 5;
const RECOVERY_MAGIC: &[u8; 4] = b"FSD2";
const RECOVERY_HEADER_BYTES: usize = 12;
/// Allows the largest supported 256 MiB scrollback setting plus bounded
/// screen/history serialization overhead without trusting arbitrary lengths.
const MAX_RECOVERY_SNAPSHOT_BYTES: usize = 768 * 1024 * 1024;
const RECOVERY_READ_CHUNK_BYTES: usize = 64 * 1024;
const MAX_REGISTRY_SERIALIZED_BYTES: usize = 4 * 1024 * 1024;
const MAX_DISCOVERY_RECORD_COUNT: usize = 4096;

struct RecoveryWireBuffer {
    // Retire the allocation before its test-only lifetime observation.
    bytes: Vec<u8>,
    #[cfg(test)]
    _observation: RecoveryWireObservation,
}

impl RecoveryWireBuffer {
    fn zeroed(length: usize) -> Result<Self, std::collections::TryReserveError> {
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(length)?;
        bytes.resize(length, 0);
        Ok(Self::from_vec(bytes))
    }

    fn from_vec(bytes: Vec<u8>) -> Self {
        #[cfg(test)]
        let observation = RecoveryWireObservation::new(bytes.capacity());
        Self {
            bytes,
            #[cfg(test)]
            _observation: observation,
        }
    }

    fn grow_for_read(
        &mut self,
        next_len: usize,
        maximum: usize,
    ) -> Result<(), std::collections::TryReserveError> {
        if next_len > self.bytes.capacity() {
            let capacity = self
                .bytes
                .capacity()
                .saturating_mul(2)
                .max(RECOVERY_READ_CHUNK_BYTES)
                .max(next_len)
                .min(maximum);
            self.bytes.try_reserve_exact(capacity - self.bytes.len())?;
            #[cfg(test)]
            self._observation.resize(self.bytes.capacity());
        }
        self.bytes.resize(next_len, 0);
        Ok(())
    }

    fn into_vec(self) -> Vec<u8> {
        // Measurement ends at the encoder's ownership handoff, not allocation retirement.
        self.bytes
    }
}

#[cfg(test)]
#[derive(Clone, Copy, Default)]
struct RecoveryWireMeasurements {
    current: usize,
    peak: usize,
    before_restore: Option<usize>,
}

#[cfg(test)]
thread_local! {
    static RECOVERY_WIRE_MEASUREMENTS: std::cell::Cell<Option<RecoveryWireMeasurements>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(test)]
struct RecoveryWireObservation {
    bytes: usize,
    tracked: bool,
}

#[cfg(test)]
impl RecoveryWireObservation {
    fn new(bytes: usize) -> Self {
        let tracked = RECOVERY_WIRE_MEASUREMENTS.with(|slot| {
            let Some(mut measurement) = slot.get() else {
                return false;
            };
            measurement.current += bytes;
            measurement.peak = measurement.peak.max(measurement.current);
            slot.set(Some(measurement));
            true
        });
        Self { bytes, tracked }
    }

    fn resize(&mut self, bytes: usize) {
        if self.tracked {
            RECOVERY_WIRE_MEASUREMENTS.with(|slot| {
                let mut measurement = slot.get().expect("wire measurement is active");
                measurement.current -= self.bytes;
                measurement.current += bytes;
                measurement.peak = measurement.peak.max(measurement.current);
                slot.set(Some(measurement));
            });
        }
        self.bytes = bytes;
    }
}

#[cfg(test)]
impl Drop for RecoveryWireObservation {
    fn drop(&mut self) {
        if self.tracked {
            RECOVERY_WIRE_MEASUREMENTS.with(|slot| {
                let mut measurement = slot.get().expect("wire measurement is active");
                measurement.current -= self.bytes;
                slot.set(Some(measurement));
            });
        }
    }
}

#[inline]
fn observe_recovery_allocation_restore() {
    #[cfg(test)]
    RECOVERY_WIRE_MEASUREMENTS.with(|slot| {
        if let Some(mut measurement) = slot.get() {
            measurement.before_restore = Some(measurement.current);
            slot.set(Some(measurement));
        }
    });
}

/// Compatibility epoch for registry records and the persistent-session client protocol.
///
/// This changes only when the daemon introduces an incompatible wire format.
pub const PROTOCOL_VERSION: u16 = 3;
/// Recovery snapshot schema used by protocol-v2 sessions started by this build.
pub const RECOVERY_SNAPSHOT_SCHEMA_VERSION: u16 = 5;
const TAGGED_RECOVERY_SNAPSHOT_SCHEMA_VERSION: u16 = 4;
/// Schema version for machine-readable helper metadata.
pub const MACHINE_READABLE_SCHEMA_VERSION: u32 = 1;
const LEGACY_RECOVERY_SNAPSHOT_SCHEMA_VERSION: u16 = 0;
/// Oldest daemon protocol this client can attach to safely.
///
/// A release that increments [`PROTOCOL_VERSION`] must retain adapters down to
/// this version for every daemon expected to survive a supported upgrade.
pub const MIN_SUPPORTED_PROTOCOL_VERSION: u16 = 1;
/// Lifecycle reason reported to a client whose attachment another client took.
pub const DISPLACED_REASON: &str = "persistent session was attached by another client";
const STOLEN_NOTICE_BYTES: &[u8] =
    b"\n[festerm-sessiond] SESSION_STOLEN: reattached from another client\n";
const EXITED_NOTICE_BYTES: &[u8] = b"\n[festerm-sessiond] SESSION_EXITED\n";

trait SessionStream: Read + Write + Send {}
impl<T: Read + Write + Send> SessionStream for T {}

const RECOVERY_DISCONNECT_MESSAGE: &str =
    "persistent-session daemon closed before recovery completed; it may be busy or shutting down";
/// Content-free guidance suitable for the visible GUI recovery controls.
pub const RECOVERY_RETRY_MESSAGE: &str =
    "persistent-session daemon closed before recovery completed; it may be busy or shutting down; retry Reconnect or Resume";
const RECONNECT_PROTOCOL_CHANGED: &str = "The session's recovery protocol changed. Open the selected session in a new tab instead of reconnecting.";

struct ConnectedSession {
    stream: Box<dyn SessionStream>,
    protocol_version: u16,
    snapshot_schema_version: u16,
    identity: Option<NativeSessionIdentity>,
    local_root: Option<PathBuf>,
}

/// Connected local provenance only, not sharing consent or generation authority.
/// Remote transports cannot construct this target.
#[derive(Clone, Eq, PartialEq)]
pub struct LocalSessionTarget {
    root: PathBuf,
    identity: NativeSessionIdentity,
}

impl std::fmt::Debug for LocalSessionTarget {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("LocalSessionTarget { .. }")
    }
}

impl LocalSessionTarget {
    pub fn identity(&self) -> &NativeSessionIdentity {
        &self.identity
    }
    pub fn runtime_root(&self) -> &Path {
        &self.root
    }
}

struct ConnectionProvenance {
    identity: Option<NativeSessionIdentity>,
    local_root: Option<PathBuf>,
}

#[cfg(test)]
#[test]
fn private_local_provenance_never_promotes_validated_transport_or_identity_metadata() {
    let remote = PersistentSession::from_validated_transport(
        std::io::Cursor::new(Vec::<u8>::new()),
        noop_session_event_notifier(),
    )
    .unwrap();
    assert!(remote.local_session_target().is_none());
    let asserted = PersistentSession::from_stream_with_protocol_and_identity(
        Box::new(std::io::Cursor::new(Vec::<u8>::new())),
        noop_session_event_notifier(),
        None,
        3,
        RECOVERY_SNAPSHOT_SCHEMA_VERSION,
        Some(NativeSessionIdentity {
            name: "metadata-only".into(),
            pid: std::process::id(),
            created_at_unix_ms: 123,
            endpoint: "not-connected-local-provenance".into(),
        }),
        None,
    )
    .unwrap();
    assert!(asserted.native_identity().is_some());
    assert!(asserted.local_session_target().is_none());
}

type Reconnector =
    dyn Fn(&AtomicBool) -> Result<ConnectedSession, PersistentSessionError> + Send + Sync;

#[derive(Clone, Debug, Deserialize)]
struct SessionRecord {
    #[serde(default)]
    spawn_fingerprint: Option<String>,
    #[serde(default)]
    launch_request: Option<String>,
    #[serde(default)]
    correlation_id: Option<String>,
    #[serde(default)]
    name: String,
    pid: u32,
    socket: String,
    #[serde(default)]
    shell: String,
    #[serde(default)]
    arguments: Vec<String>,
    #[serde(default)]
    working_directory: Option<String>,
    #[serde(default)]
    created_at_unix_ms: u128,
    #[serde(default)]
    attached: bool,
    /// Which kind of client holds the session; absent for legacy daemons and
    /// whenever the session is unattached.
    #[serde(default)]
    attached_by: Option<AttachKind>,
    /// Set by daemons that understand `FSA4` admission. Older clients ignore
    /// it and keep attaching with `FSA3`, so the wire protocol stays at 3.
    #[serde(default)]
    attach_kinds: bool,
    #[serde(default = "legacy_protocol_version")]
    protocol_version: u16,
    #[serde(default = "legacy_recovery_snapshot_schema_version")]
    snapshot_schema_version: u16,
    #[serde(default = "default_scrollback_limit_bytes")]
    #[allow(dead_code)]
    scrollback_limit_bytes: usize,
    /// File name of the helper image this generation executes.
    ///
    /// Only Windows keeps per-release runtime copies, but every platform
    /// records the identity so one registry schema serves all of them.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    #[serde(default)]
    helper_identity: Option<String>,
}

const fn legacy_protocol_version() -> u16 {
    1
}

const fn legacy_recovery_snapshot_schema_version() -> u16 {
    LEGACY_RECOVERY_SNAPSHOT_SCHEMA_VERSION
}

const fn default_scrollback_limit_bytes() -> usize {
    festerm_core::DEFAULT_SCROLLBACK_LIMIT_BYTES
}

#[derive(Default)]
struct SessionRegistry {
    sessions: BTreeMap<String, SessionRecord>,
    /// Sessions this build could not interpret, by name and declared epoch.
    ///
    /// A future helper may write records this release cannot deserialize. One
    /// such record must cost its own session, not the whole registry, so the
    /// name is kept to explain the gap when someone asks for it.
    unreadable: BTreeMap<String, Option<u16>>,
}

impl<'de> Deserialize<'de> for SessionRegistry {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Default, Deserialize)]
        struct Raw {
            #[serde(default)]
            sessions: BTreeMap<String, serde_json::Value>,
        }

        let raw = Raw::deserialize(deserializer)?;
        let mut registry = SessionRegistry::default();
        for (name, value) in raw.sessions {
            match serde_json::from_value::<SessionRecord>(value.clone()) {
                Ok(record) => {
                    registry.sessions.insert(name, record);
                }
                Err(_) => {
                    let declared = value
                        .get("protocol_version")
                        .and_then(serde_json::Value::as_u64)
                        .and_then(|version| u16::try_from(version).ok());
                    registry.unreadable.insert(name, declared);
                }
            }
        }
        Ok(registry)
    }
}

/// The kind of client attached to a daemon session. A `Remote` client is the
/// Dev Tunnel bridge relaying for another machine; `Local` is a fesTerm that
/// runs on this machine.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AttachKind {
    Local,
    Remote,
}

impl AttachKind {
    pub const fn code(self) -> u8 {
        match self {
            Self::Local => 0,
            Self::Remote => 1,
        }
    }

    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Local),
            1 => Some(Self::Remote),
            _ => None,
        }
    }
}

/// A live daemon session and, when a client holds it, which kind of client.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RunningSession {
    pub session: UnattachedSession,
    /// `None` when unattached. An attached legacy daemon reports `Local`.
    pub attached_by: Option<AttachKind>,
}

/// A locally running `festerm-sessiond` session with no attached client.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UnattachedSession {
    pub name: String,
    pub shell: String,
    pub arguments: Vec<String>,
    pub working_directory: Option<String>,
    pub created_at_unix_ms: u128,
    /// Daemon generation, not just the reusable display name.
    pub pid: u32,
    pub endpoint: String,
}

/// Read-only identity of the registry generation actually connected.
/// Display metadata may use these existing facts without changing attach
/// policy or storing launch instructions in the daemon.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeSessionIdentity {
    pub name: String,
    pub pid: u32,
    pub created_at_unix_ms: u128,
    pub endpoint: String,
}

impl NativeSessionIdentity {
    fn from_record(record: &SessionRecord) -> Self {
        Self {
            name: record.name.clone(),
            pid: record.pid,
            created_at_unix_ms: record.created_at_unix_ms,
            endpoint: record.socket.clone(),
        }
    }
}

/// Enumerates locally registered `festerm-sessiond` sessions that are alive
/// but currently have no attached client, suitable for surfacing as
/// one-click "resume" entries on the New Session/Launcher screen.
///
/// A missing registry is ordinary absence; corrupt, inaccessible, or busy
/// registries are explicit errors. The registry lock has a bounded deadline.
pub fn list_unattached_local_sessions() -> Result<Vec<UnattachedSession>, PersistentSessionError> {
    list_unattached_sessions_in(&runtime_root()?)
}

/// Builds a generation-pinned termination request for an unattached discovery entry.
///
/// Run this command off the UI thread with a bounded subprocess runner. The helper
/// revalidates the generation and attachment state while holding the registry lock.
pub fn terminate_unattached_session_command(
    selected: &UnattachedSession,
) -> Result<Command, PersistentSessionError> {
    terminate_unattached_session_command_in(selected, &runtime_root()?)
}

/// Builds the same generation-pinned request for an explicit runtime root.
pub fn terminate_unattached_session_command_in(
    selected: &UnattachedSession,
    root: &std::path::Path,
) -> Result<Command, PersistentSessionError> {
    PersistentSessionName::new(&selected.name)
        .map_err(|error| PersistentSessionError::new(error.to_string()))?;
    if !root.is_absolute() {
        return Err(PersistentSessionError::new("invalid native runtime root"));
    }
    let mut command = Command::new(daemon_executable_for_root(Some(root))?);
    command.env("FESTERM_SESSIOND_RUNTIME_ROOT", root);
    command.args([
        "kill-unattached",
        "--name",
        &selected.name,
        "--pid",
        &selected.pid.to_string(),
        "--created-at",
        &selected.created_at_unix_ms.to_string(),
        "--endpoint",
        &selected.endpoint,
    ]);
    Ok(command)
}

/// Explicit runtime-root seam for isolated native validation.
pub fn list_unattached_sessions_in(
    root: &std::path::Path,
) -> Result<Vec<UnattachedSession>, PersistentSessionError> {
    Ok(list_running_sessions_in(root)?
        .into_iter()
        .filter(|running| running.attached_by.is_none())
        .map(|running| running.session)
        .collect())
}

/// Every live daemon session, attached or not, for takeover-aware listings.
pub fn list_running_sessions_in(
    root: &std::path::Path,
) -> Result<Vec<RunningSession>, PersistentSessionError> {
    running_sessions_from_registry(root, load_registry_in(root)?)
}

/// Migration must not interpret a partial older-version inventory as absence.
pub fn list_running_sessions_strict_in(
    root: &std::path::Path,
) -> Result<Vec<RunningSession>, PersistentSessionError> {
    let registry = load_registry_in(root)?;
    if !registry.unreadable.is_empty() {
        return Err(PersistentSessionError::new(
            "native session inventory is incomplete; update the session helper before migrating",
        ));
    }
    running_sessions_from_registry(root, registry)
}

fn running_sessions_from_registry(
    root: &std::path::Path,
    registry: SessionRegistry,
) -> Result<Vec<RunningSession>, PersistentSessionError> {
    let mut sessions = Vec::new();
    for (name, record) in registry.sessions {
        if record.name != name || PersistentSessionName::new(&name).is_err() {
            return Err(PersistentSessionError::new(
                "session registry contains an invalid or inconsistent session identity",
            ));
        }
        if !record_is_live(root, &record)? {
            continue;
        }
        let attached_by = record
            .attached
            .then(|| record.attached_by.unwrap_or(AttachKind::Local));
        sessions.push(RunningSession {
            session: UnattachedSession {
                name: record.name,
                shell: record.shell,
                arguments: record.arguments,
                working_directory: record.working_directory,
                created_at_unix_ms: record.created_at_unix_ms,
                pid: record.pid,
                endpoint: record.socket,
            },
            attached_by,
        });
    }
    sessions.sort_by(|a, b| {
        a.session
            .name
            .cmp(&b.session.name)
            .then(a.session.endpoint.cmp(&b.session.endpoint))
    });
    Ok(sessions)
}

pub const SESSION_CORRELATION_ENV: &str = "FESTERM_SESSION_CORRELATION";
#[doc(hidden)]
pub const CALLER_RUNTIME_ROOT_ENV: &str = "FESTERM_SESSIOND_CALLER_RUNTIME_ROOT";

/// Read-only evidence for one exact, lease-backed generation; never admission.
pub fn session_correlation_in(
    root: &std::path::Path,
    selected: &NativeSessionIdentity,
) -> Result<Option<String>, PersistentSessionError> {
    let registry = load_registry_in(root)?;
    let record = registry.sessions.get(&selected.name).ok_or_else(|| {
        PersistentSessionError::new("observation.selected_generation_unavailable")
    })?;
    let suffix = format!("{}-{}", selected.pid, selected.created_at_unix_ms);
    #[cfg(unix)]
    let generation_endpoint =
        unix_endpoint::matches_generation(root, &suffix, Path::new(&selected.endpoint))
            .map_err(|error| PersistentSessionError::new(error.to_string()))?;
    #[cfg(not(unix))]
    let generation_endpoint = selected.endpoint.ends_with(&suffix);
    if selected.pid == 0
        || selected.created_at_unix_ms == 0
        || record.name != selected.name
        || record.pid != selected.pid
        || record.created_at_unix_ms != selected.created_at_unix_ms
        || record.socket != selected.endpoint
        || !generation_endpoint
        || !record_is_live(root, record)?
    {
        return Err(PersistentSessionError::new(
            "observation.selected_generation_unavailable",
        ));
    }
    let expected = format!("fesTerm:{}:{}", selected.pid, selected.created_at_unix_ms);
    match &record.correlation_id {
        Some(marker) if marker == &expected => Ok(Some(marker.clone())),
        None => Ok(None),
        Some(_) => Err(PersistentSessionError::new(
            "observation.invalid_generation_correlation",
        )),
    }
}

/// Returns machine-readable helper capabilities without touching the runtime registry.
pub fn capabilities() -> SessiondCapabilities {
    SessiondCapabilities {
        schema_version: MACHINE_READABLE_SCHEMA_VERSION,
        package_version: env!("CARGO_PKG_VERSION"),
        platform: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        daemon_protocol: SupportedVersionRange {
            minimum: MIN_SUPPORTED_PROTOCOL_VERSION,
            maximum: PROTOCOL_VERSION,
        },
        recovery_snapshot_schema: SupportedVersions {
            supported_versions: vec![
                2,
                3,
                TAGGED_RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            ],
        },
        remote_attachment: true,
    }
}

/// Discovers current-user daemon metadata without starting, pruning, or attaching.
pub fn discover_current_user_sessions() -> Result<SessionDiscovery, PersistentSessionError> {
    discover_current_user_sessions_in(&runtime_root()?)
}

/// Explicit runtime-root seam for isolated machine-readable discovery validation.
pub fn discover_current_user_sessions_in(
    root: &std::path::Path,
) -> Result<SessionDiscovery, PersistentSessionError> {
    discover_current_user_sessions_in_with_limits(
        root,
        MAX_DISCOVERY_RECORD_COUNT,
        MAX_REGISTRY_SERIALIZED_BYTES,
    )
}

fn discover_current_user_sessions_in_with_limits(
    root: &std::path::Path,
    record_limit: usize,
    max_registry_bytes: usize,
) -> Result<SessionDiscovery, PersistentSessionError> {
    let bytes =
        load_registry_bytes_in_with_cancel(root, &AtomicBool::new(false), max_registry_bytes)?;
    let serialized_bytes = bytes.as_ref().map_or(0, Vec::len);
    let sessions = parse_registry_entries(bytes.as_deref())?;
    if sessions.len() > record_limit {
        return Err(PersistentSessionError::new(format!(
            "session discovery aborted: registry contains {} records, limit is {}",
            sessions.len(),
            record_limit
        )));
    }
    let mut discovered = Vec::with_capacity(sessions.len());
    let mut status_counts = BTreeMap::<String, usize>::new();
    for (name, value) in sessions {
        let session = classify_discovered_session(root, name, value)?;
        *status_counts
            .entry(session.status.as_count_key().to_owned())
            .or_default() += 1;
        discovered.push(session);
    }
    Ok(SessionDiscovery {
        schema_version: MACHINE_READABLE_SCHEMA_VERSION,
        package_version: env!("CARGO_PKG_VERSION"),
        inventory: DiscoveryInventory {
            record_count: discovered.len(),
            serialized_bytes,
            status_counts,
        },
        sessions: discovered,
    })
}

fn parse_registry_entries(
    bytes: Option<&[u8]>,
) -> Result<BTreeMap<String, serde_json::Value>, PersistentSessionError> {
    #[derive(Default, Deserialize)]
    struct RawRegistry {
        #[serde(default)]
        sessions: BTreeMap<String, serde_json::Value>,
    }

    match bytes {
        None => Ok(BTreeMap::new()),
        Some(bytes) => serde_json::from_slice::<RawRegistry>(bytes)
            .map(|registry| registry.sessions)
            .map_err(registry_parse_error),
    }
}

fn classify_discovered_session(
    root: &std::path::Path,
    name: String,
    value: serde_json::Value,
) -> Result<DiscoveredSession, PersistentSessionError> {
    match serde_json::from_value::<SessionRecord>(value.clone()) {
        Ok(record) => classify_parsed_discovered_session(root, name, record),
        Err(_) => Ok(classify_unreadable_discovered_session(name, &value)),
    }
}

fn classify_parsed_discovered_session(
    root: &std::path::Path,
    name: String,
    record: SessionRecord,
) -> Result<DiscoveredSession, PersistentSessionError> {
    let validated_name = record.name == name && PersistentSessionName::new(&name).is_ok();
    let daemon_protocol = DiscoveredVersion {
        version: Some(record.protocol_version),
        supported: protocol_is_supported(record.protocol_version),
    };
    let recovery_snapshot_schema = DiscoveredVersion {
        version: Some(record.snapshot_schema_version),
        supported: snapshot_schema_is_supported(record.snapshot_schema_version),
    };
    let status = if !validated_name {
        DiscoveryStatus::InvalidIdentity
    } else if !record_is_live(root, &record)? {
        DiscoveryStatus::Stale
    } else if !daemon_protocol.supported {
        DiscoveryStatus::IncompatibleProtocol
    } else if record.protocol_version >= 2 && !recovery_snapshot_schema.supported {
        DiscoveryStatus::IncompatibleRecoverySchema
    } else if record.attached {
        DiscoveryStatus::Attached
    } else {
        DiscoveryStatus::Available
    };
    Ok(DiscoveredSession {
        name,
        validated_name,
        pid: Some(record.pid),
        created_at_unix_ms: Some(record.created_at_unix_ms),
        attached: Some(record.attached),
        status,
        daemon_protocol,
        recovery_snapshot_schema,
    })
}

fn classify_unreadable_discovered_session(
    name: String,
    value: &serde_json::Value,
) -> DiscoveredSession {
    let metadata = raw_record_metadata(value);
    DiscoveredSession {
        validated_name: PersistentSessionName::new(&name).is_ok(),
        name,
        pid: metadata.pid,
        created_at_unix_ms: metadata.created_at_unix_ms,
        attached: metadata.attached,
        status: DiscoveryStatus::Unreadable,
        daemon_protocol: DiscoveredVersion {
            version: metadata.protocol_version,
            supported: metadata.protocol_version.is_some_and(protocol_is_supported),
        },
        recovery_snapshot_schema: DiscoveredVersion {
            version: metadata.snapshot_schema_version,
            supported: metadata
                .snapshot_schema_version
                .is_some_and(snapshot_schema_is_supported),
        },
    }
}

fn raw_record_metadata(value: &serde_json::Value) -> RawRecordMetadata {
    let Some(record) = value.as_object() else {
        return RawRecordMetadata::default();
    };
    RawRecordMetadata {
        pid: record
            .get("pid")
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u32::try_from(value).ok()),
        created_at_unix_ms: record
            .get("created_at_unix_ms")
            .and_then(serde_json::Value::as_u64)
            .map(u128::from),
        attached: record.get("attached").and_then(serde_json::Value::as_bool),
        protocol_version: record
            .get("protocol_version")
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u16::try_from(value).ok()),
        snapshot_schema_version: record
            .get("snapshot_schema_version")
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| u16::try_from(value).ok()),
    }
}

fn registry_parse_error(error: serde_json::Error) -> PersistentSessionError {
    PersistentSessionError::new(format!(
        "could not parse session registry at line {}, column {}",
        error.line(),
        error.column()
    ))
}

fn record_is_live(
    root: &std::path::Path,
    record: &SessionRecord,
) -> Result<bool, PersistentSessionError> {
    if cfg!(unix) && !std::path::Path::new(&record.socket).exists() {
        return Ok(false);
    }
    daemon_generation_is_live(root, record.pid, record.created_at_unix_ms, &record.socket)
}

/// Shared by Launcher discovery and the helper's list/start/kill operations.
/// New generations hold a lifetime lease; a reused PID is not a live daemon.
/// Legacy endpoints retain their older PID-based compatibility behavior.
pub fn daemon_generation_is_live(
    root: &std::path::Path,
    pid: u32,
    created_at_unix_ms: u128,
    endpoint: &str,
) -> Result<bool, PersistentSessionError> {
    if !process_alive(pid) {
        return Ok(false);
    }
    let generation = format!("{pid}-{created_at_unix_ms}");
    // Older helpers used name-based endpoints and have no lifetime lease.
    #[cfg(unix)]
    let short_generation = if Path::new(endpoint).file_name() == Some(std::ffi::OsStr::new("s")) {
        if !unix_endpoint::matches_generation(root, &generation, Path::new(endpoint))
            .map_err(|error| PersistentSessionError::new(error.to_string()))?
        {
            return Err(PersistentSessionError::new(
                "invalid short generation endpoint",
            ));
        }
        true
    } else {
        false
    };
    #[cfg(not(unix))]
    let short_generation = false;
    if !short_generation
        && !endpoint.ends_with(&generation)
        && !endpoint.ends_with(&format!("{generation}.sock"))
    {
        return Ok(true);
    }
    let path = root.join(format!("lease-{generation}"));
    let lease = match OpenOptions::new().read(true).open(path) {
        Ok(lease) => private_storage::UnlockOnDrop(lease),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => {
            return Err(PersistentSessionError::new(format!(
                "could not inspect daemon lifetime: {error}"
            )))
        }
    };
    match FileExt::try_lock_shared(&*lease) {
        Ok(()) => Ok(false),
        Err(error) if lock_is_contended(&error) => Ok(true),
        Err(error) => Err(PersistentSessionError::new(format!(
            "could not inspect daemon lifetime: {error}"
        ))),
    }
}

pub fn lock_is_contended(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::WouldBlock
        || error.raw_os_error() == fs2::lock_contended_error().raw_os_error()
}

#[cfg(unix)]
pub fn process_alive(pid: u32) -> bool {
    use nix::{errno::Errno, sys::signal::kill, unistd::Pid};
    match kill(Pid::from_raw(pid as i32), None) {
        Ok(()) => true,
        Err(Errno::EPERM) => true,
        Err(_) => false,
    }
}

#[cfg(windows)]
pub fn process_alive(pid: u32) -> bool {
    festerm_windows_job::process_is_alive(pid)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PersistentSessionError {
    message: String,
    recovery_failure: Option<lifecycle::RecoveryFailureCategory>,
    startup_diagnostics: Option<Box<StartupDiagnostics>>,
    #[cfg(any(test, feature = "test-support"))]
    native_failure: Option<NativeConnectionFailure>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NativeConnectionBoundary {
    Registry,
    Generation,
    Protocol,
    Connect,
    #[cfg(unix)]
    StreamOptions,
    AdmissionWrite,
    TicketWrite,
    AdmissionRead,
    AdmissionRefused,
    StreamStart,
}

#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct NativeConnectionFailure {
    boundary: NativeConnectionBoundary,
    io_kind: Option<io::ErrorKind>,
    raw_os: Option<i32>,
}

impl PersistentSessionError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            recovery_failure: None,
            startup_diagnostics: None,
            #[cfg(any(test, feature = "test-support"))]
            native_failure: None,
        }
    }

    /// Local parent-boundary evidence only; the original Display/error remains unchanged.
    pub fn startup_diagnostics(&self) -> Option<&StartupDiagnostics> {
        self.startup_diagnostics.as_deref()
    }

    fn with_startup_diagnostics(mut self, diagnostics: StartupDiagnostics) -> Self {
        self.startup_diagnostics = Some(Box::new(diagnostics));
        self
    }

    #[cfg(feature = "test-support")]
    pub fn startup_diagnostics_fixture() -> Self {
        Self::new("fixture secret stderr/path must not enter diagnostic snapshot")
            .with_startup_diagnostics(StartupDiagnostics::boundary(
                StartupPhase::Spawn,
                Some(&io::Error::from_raw_os_error(5)),
            ))
    }

    /// Content-free classification only; Display retains the original cause.
    pub fn recovery_failure_category(&self) -> lifecycle::RecoveryFailureCategory {
        self.recovery_failure
            .unwrap_or(lifecycle::RecoveryFailureCategory::Unclassified)
    }

    fn at_recovery_boundary(mut self, category: lifecycle::RecoveryFailureCategory) -> Self {
        self.recovery_failure = Some(category);
        self
    }

    fn at_native_boundary(
        self,
        boundary: NativeConnectionBoundary,
        error: Option<&io::Error>,
    ) -> Self {
        #[cfg(any(test, feature = "test-support"))]
        {
            Self {
                native_failure: Some(NativeConnectionFailure {
                    boundary,
                    io_kind: error.map(io::Error::kind),
                    raw_os: error.and_then(io::Error::raw_os_error),
                }),
                ..self
            }
        }
        #[cfg(not(any(test, feature = "test-support")))]
        {
            let _ = (boundary, error);
            self
        }
    }
}

impl fmt::Display for PersistentSessionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for PersistentSessionError {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SessiondCapabilities {
    pub schema_version: u32,
    pub package_version: &'static str,
    pub platform: &'static str,
    pub arch: &'static str,
    pub daemon_protocol: SupportedVersionRange,
    pub recovery_snapshot_schema: SupportedVersions,
    pub remote_attachment: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SupportedVersionRange {
    pub minimum: u16,
    pub maximum: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SupportedVersions {
    pub supported_versions: Vec<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SessionDiscovery {
    pub schema_version: u32,
    pub package_version: &'static str,
    pub inventory: DiscoveryInventory,
    pub sessions: Vec<DiscoveredSession>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveryInventory {
    pub record_count: usize,
    pub serialized_bytes: usize,
    pub status_counts: BTreeMap<String, usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredSession {
    pub name: String,
    pub validated_name: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at_unix_ms: Option<u128>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attached: Option<bool>,
    pub status: DiscoveryStatus,
    pub daemon_protocol: DiscoveredVersion,
    pub recovery_snapshot_schema: DiscoveredVersion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryStatus {
    Available,
    Attached,
    Stale,
    IncompatibleProtocol,
    IncompatibleRecoverySchema,
    InvalidIdentity,
    Unreadable,
}

impl DiscoveryStatus {
    fn as_count_key(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Attached => "attached",
            Self::Stale => "stale",
            Self::IncompatibleProtocol => "incompatible_protocol",
            Self::IncompatibleRecoverySchema => "incompatible_recovery_schema",
            Self::InvalidIdentity => "invalid_identity",
            Self::Unreadable => "unreadable",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredVersion {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u16>,
    pub supported: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct RawRecordMetadata {
    pid: Option<u32>,
    created_at_unix_ms: Option<u128>,
    attached: Option<bool>,
    protocol_version: Option<u16>,
    snapshot_schema_version: Option<u16>,
}

enum SessionCommand {
    Input(Vec<u8>),
    Resize(TerminalSize),
    RecoverySync(Vec<u8>),
    Shutdown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecoverySyncCommand {
    SetScrollbackLimit { limit_bytes: usize },
    SetColorScheme(ColorScheme),
    MirrorBytes(Vec<u8>),
    ResetToInitialState,
}

struct Shared {
    id: SessionId,
    automation_epoch: Arc<AutomationEpoch>,
    lifecycle_transition: Mutex<()>,
    lifecycle: Mutex<SessionLifecycle>,
    metrics: Mutex<SessionMetrics>,
    protocol_version: Mutex<u16>,
    identity: Mutex<ConnectionProvenance>,
    recovered_terminal: Mutex<Option<Terminal>>,
    recovery_limit: usize,
    recovery_work: Mutex<Option<Arc<dyn Send + Sync>>>,
    recovery_resize_blocked: AtomicBool,
    recovery_adoption_blocked: AtomicBool,
    #[cfg(test)]
    before_command_drain: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    events: SyncSender<SessionEvent>,
    notifier: Arc<dyn SessionEventNotifier>,
    cancelled: AtomicBool,
    reconnecting: AtomicBool,
    completion: Mutex<Option<ShutdownResult>>,
    completion_receiver: Mutex<Receiver<ShutdownResult>>,
}

impl Shared {
    fn lifecycle(&self) -> SessionLifecycle {
        self.lifecycle
            .lock()
            .expect("persistent session lifecycle lock is not poisoned")
            .clone()
    }

    fn set_lifecycle(&self, lifecycle: SessionLifecycle) {
        self.update_lifecycle(lifecycle.clone());
        self.send_event(SessionEvent::Lifecycle(lifecycle));
    }

    fn update_lifecycle(&self, lifecycle: SessionLifecycle) {
        let transition = self.lifecycle_transition.lock();
        let healthy = transition.is_ok();
        let _transition = transition.unwrap_or_else(|poisoned| poisoned.into_inner());
        self.automation_epoch.transition(
            healthy
                && matches!(&lifecycle, SessionLifecycle::Running)
                && !self.cancelled.load(Ordering::Acquire),
        );
        *self
            .lifecycle
            .lock()
            .expect("persistent session lifecycle lock is not poisoned") = lifecycle;
    }

    fn invalidate_automation_epoch(&self) {
        let _transition = self
            .lifecycle_transition
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.automation_epoch.transition(false);
    }

    fn request_stop(&self) {
        let _transition = self
            .lifecycle_transition
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.cancelled.store(true, Ordering::Release);
        self.automation_epoch.transition(false);
    }

    fn send_event(&self, event: SessionEvent) {
        let mut event = event;
        loop {
            match self.try_send_event(event) {
                Ok(()) => return,
                Err(rejected) => {
                    if self.cancelled.load(Ordering::Acquire) {
                        return;
                    }
                    event = rejected;
                    thread::sleep(POLL_INTERVAL);
                }
            }
        }
    }

    /// Offers an event to the application without waiting for room, handing
    /// the event back when the queue is full.
    ///
    /// The client worker is the only thread that can write input to the
    /// daemon, so it must never park waiting for the GUI to drain output: the
    /// interrupt the user is trying to send is queued behind that wait. Giving
    /// the event back lets the worker hold it, keep servicing commands, and
    /// retry on the next pass.
    fn try_send_event(&self, event: SessionEvent) -> Result<(), SessionEvent> {
        match self.events.try_send(event) {
            Ok(()) => {
                let mut metrics = self
                    .metrics
                    .lock()
                    .expect("persistent session metrics lock is not poisoned");
                metrics.event_queue_depth += 1;
                metrics.event_queue_high_watermark = metrics
                    .event_queue_high_watermark
                    .max(metrics.event_queue_depth);
                drop(metrics);
                self.notifier.notify();
                Ok(())
            }
            Err(TrySendError::Full(event)) => Err(event),
            Err(TrySendError::Disconnected(_)) => Ok(()),
        }
    }

    fn record_error(&self, error: SessionError) {
        self.metrics
            .lock()
            .expect("persistent session metrics lock is not poisoned")
            .error_count += 1;
        self.send_event(SessionEvent::Error(error));
    }
}

/// A bounded `festerm-session` backend attached to one daemon-owned local PTY.
pub struct PersistentSession {
    shared: Arc<Shared>,
    worker: Mutex<ClientWorker>,
    events: Mutex<Receiver<SessionEvent>>,
    reconnector: Option<Arc<Reconnector>>,
}

struct ClientWorker {
    commands: SyncSender<SessionCommand>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for PersistentSession {
    fn drop(&mut self) {
        self.shared.request_stop();
    }
}

impl PersistentSession {
    /// Application adapter for an already negotiated, validated transport.
    /// This consumes the trusted local framing contract, not arbitrary network
    /// bytes. Remote adapters must validate/convert snapshots before using it.
    pub fn from_validated_transport(
        stream: impl Read + Write + Send + 'static,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        Self::from_stream_with_protocol_and_identity(
            Box::new(stream),
            notifier,
            None,
            3,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            None,
            None,
        )
    }

    /// Connects only to the exact selected generation, without takeover, creation
    /// or reconnect. Protocol 3 admission is serialized by the daemon itself.
    pub fn resume_exclusive(
        selected: &NativeSessionIdentity,
        maximum_recovery_bytes: u32,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        Self::resume_exclusive_in(selected, &runtime_root()?, maximum_recovery_bytes, notifier)
    }

    /// [`Self::resume_exclusive`] against an explicit runtime root.
    pub fn resume_exclusive_in(
        selected: &NativeSessionIdentity,
        root: &std::path::Path,
        maximum_recovery_bytes: u32,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        Self::resume_remote_in(selected, root, false, maximum_recovery_bytes, notifier)
    }

    /// The Dev Tunnel bridge's attach, recorded as `Remote`. With `takeover`
    /// it deliberately displaces whichever client holds the session; without
    /// it an occupied session is refused. Never reconnects automatically.
    pub fn resume_remote_in(
        selected: &NativeSessionIdentity,
        root: &std::path::Path,
        takeover: bool,
        maximum_recovery_bytes: u32,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        let registry = load_registry_in(root)?;
        let record = registry
            .sessions
            .get(&selected.name)
            .ok_or_else(|| PersistentSessionError::new("exported session is unavailable"))?;
        if NativeSessionIdentity::from_record(record) != *selected || record.protocol_version < 3 {
            return Err(PersistentSessionError::new(
                "exported generation requires a compatible protocol-3 daemon",
            ));
        }
        let connection = connect_record_admitted(
            record,
            &AtomicBool::new(false),
            takeover,
            AttachKind::Remote,
            maximum_recovery_bytes,
        )?;
        Self::from_stream_with_reconnector(connection, notifier, None)
    }

    pub(crate) fn resume_host_reserved_with_recovery_work(
        selected: &NativeSessionIdentity,
        root: &Path,
        takeover: bool,
        maximum_recovery_bytes: u32,
        ticket: &festerm_host_protocol::OperationId,
        notifier: Arc<dyn SessionEventNotifier>,
        recovery_work: Option<Arc<dyn Send + Sync>>,
    ) -> Result<Self, PersistentSessionError> {
        let registry = load_registry_in(root)
            .map_err(|error| error.at_native_boundary(NativeConnectionBoundary::Registry, None))?;
        let record = registry.sessions.get(&selected.name).ok_or_else(|| {
            PersistentSessionError::new("host generation unavailable")
                .at_native_boundary(NativeConnectionBoundary::Generation, None)
        })?;
        if NativeSessionIdentity::from_record(record) != *selected
            || record.protocol_version != 3
            || !record.attach_kinds
        {
            return Err(
                PersistentSessionError::new("host lease admission unavailable")
                    .at_native_boundary(NativeConnectionBoundary::Generation, None),
            );
        }
        let connection = connect_record_admitted_ticket(
            record,
            &AtomicBool::new(false),
            takeover,
            AttachKind::Remote,
            maximum_recovery_bytes,
            Some(ticket),
        )?;
        Self::from_stream_with_protocol_identity_and_recovery(
            connection.stream,
            notifier,
            None,
            connection.protocol_version,
            connection.snapshot_schema_version,
            connection.identity,
            connection.local_root,
            maximum_recovery_bytes as usize,
            recovery_work,
        )
        .map_err(|error| error.at_native_boundary(NativeConnectionBoundary::StreamStart, None))
    }

    pub fn start(
        name: &str,
        profile: &LocalProfile,
        size: TerminalSize,
        scrollback_limit_bytes: usize,
    ) -> Result<Self, PersistentSessionError> {
        Self::start_with_notifier(
            name,
            profile,
            size,
            scrollback_limit_bytes,
            noop_session_event_notifier(),
        )
    }

    pub fn start_with_notifier(
        name: &str,
        profile: &LocalProfile,
        size: TerminalSize,
        scrollback_limit_bytes: usize,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        let name = PersistentSessionName::new(name.to_owned())
            .map_err(|error| PersistentSessionError::new(error.to_string()))?;
        profile
            .validate()
            .map_err(|error| PersistentSessionError::new(error.to_string()))?;

        let connection =
            connect_or_start(name.as_str(), profile, size, scrollback_limit_bytes, true)?;
        Self::from_named_stream(connection, notifier, name.as_str().to_owned())
    }

    /// Opens an ordinary named profile without taking over a concurrent client.
    pub fn start_unattached_with_notifier(
        name: &str,
        profile: &LocalProfile,
        size: TerminalSize,
        scrollback_limit_bytes: usize,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        let name = PersistentSessionName::new(name.to_owned())
            .map_err(|error| PersistentSessionError::new(error.to_string()))?;
        profile
            .validate()
            .map_err(|error| PersistentSessionError::new(error.to_string()))?;
        let connection =
            connect_or_start(name.as_str(), profile, size, scrollback_limit_bytes, false)?;
        let identity = connection.identity.clone().ok_or_else(|| {
            PersistentSessionError::new("the started daemon did not report its generation")
        })?;
        let selected = UnattachedSession {
            name: identity.name,
            pid: identity.pid,
            endpoint: identity.endpoint,
            created_at_unix_ms: identity.created_at_unix_ms,
            shell: String::new(),
            arguments: Vec::new(),
            working_directory: None,
        };
        Self::from_discovered_stream(connection, selected, runtime_root()?, true, notifier)
    }

    /// Attaches to an already-running, unattached `festerm-sessiond` session
    /// by name, without spawning a new session if one isn't already
    /// registered. Intended for resuming a session surfaced via
    /// [`list_unattached_local_sessions`] rather than starting one from a
    /// saved profile.
    pub fn resume(name: &str) -> Result<Self, PersistentSessionError> {
        Self::resume_with_notifier(name, noop_session_event_notifier())
    }

    /// Like [`PersistentSession::resume`], but delivers session events
    /// through the given notifier.
    pub fn resume_with_notifier(
        name: &str,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        let name = PersistentSessionName::new(name.to_owned())
            .map_err(|error| PersistentSessionError::new(error.to_string()))?;
        let connection = connect_existing(name.as_str())?;
        Self::from_named_stream(connection, notifier, name.as_str().to_owned())
    }

    /// Attach the selected generation only. A replaced name or newly attached
    /// session is not permission to create a shell or steal another GUI client.
    pub fn resume_discovered_with_notifier(
        selected: &UnattachedSession,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        Self::resume_discovered_in(selected, &runtime_root()?, notifier)
    }

    pub fn resume_discovered_in(
        selected: &UnattachedSession,
        root: &std::path::Path,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        Self::resume_local_in(selected, root, true, false, notifier)
    }

    /// Deliberately takes a session that another client already holds. The
    /// caller must have confirmed the takeover; the displaced client is told
    /// the session was stolen.
    pub fn take_over_discovered_in(
        selected: &UnattachedSession,
        root: &std::path::Path,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        Self::resume_local_in(selected, root, false, false, notifier)
    }

    /// Attach only while unattached, including on later manual reconnects.
    pub fn resume_unattached_in(
        selected: &UnattachedSession,
        root: &std::path::Path,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        Self::resume_local_in(selected, root, true, true, notifier)
    }

    /// Take over once; later reconnects require the generation to be unattached.
    pub fn take_over_once_in(
        selected: &UnattachedSession,
        root: &std::path::Path,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        Self::resume_local_in(selected, root, false, true, notifier)
    }

    fn resume_local_in(
        selected: &UnattachedSession,
        root: &std::path::Path,
        require_unattached: bool,
        reconnect_requires_unattached: bool,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        let connection = connect_discovered_with_cancel(
            selected,
            root,
            require_unattached,
            &AtomicBool::new(false),
            None,
        )?;
        Self::from_discovered_stream(
            connection,
            selected.clone(),
            root.to_owned(),
            reconnect_requires_unattached,
            notifier,
        )
    }

    fn from_discovered_stream(
        connection: ConnectedSession,
        selected: UnattachedSession,
        root: PathBuf,
        reconnect_requires_unattached: bool,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        let snapshot_protocol = connection.protocol_version >= 2;
        Self::from_stream_with_reconnector(
            connection,
            notifier,
            Some(Arc::new(move |cancelled| {
                connect_discovered_with_cancel(
                    &selected,
                    &root,
                    reconnect_requires_unattached,
                    cancelled,
                    Some(snapshot_protocol),
                )
            })),
        )
    }

    pub fn sync_recovery_scrollback_limit(
        &self,
        limit_bytes: usize,
    ) -> Result<(), PersistentSessionError> {
        self.send_recovery_sync(RecoverySyncCommand::SetScrollbackLimit { limit_bytes })
    }

    pub fn sync_recovery_color_scheme(
        &self,
        scheme: ColorScheme,
    ) -> Result<(), PersistentSessionError> {
        self.send_recovery_sync(RecoverySyncCommand::SetColorScheme(scheme))
    }

    pub fn sync_recovery_bytes(&self, bytes: &[u8]) -> Result<(), PersistentSessionError> {
        self.send_recovery_sync(RecoverySyncCommand::MirrorBytes(bytes.to_vec()))
    }

    pub fn sync_recovery_reset(&self) -> Result<(), PersistentSessionError> {
        self.send_recovery_sync(RecoverySyncCommand::ResetToInitialState)
    }

    fn from_named_stream(
        connection: ConnectedSession,
        notifier: Arc<dyn SessionEventNotifier>,
        name: String,
    ) -> Result<Self, PersistentSessionError> {
        let snapshot_protocol = connection.protocol_version >= 2;
        Self::from_stream_with_reconnector(
            connection,
            notifier,
            Some(Arc::new(move |cancelled| {
                connect_existing_with_cancel(&name, cancelled, Some(snapshot_protocol))
            })),
        )
    }

    #[cfg(test)]
    fn from_stream(
        stream: Box<dyn SessionStream>,
        notifier: Arc<dyn SessionEventNotifier>,
    ) -> Result<Self, PersistentSessionError> {
        Self::from_stream_with_protocol(
            stream,
            notifier,
            None,
            1,
            LEGACY_RECOVERY_SNAPSHOT_SCHEMA_VERSION,
        )
    }

    fn from_stream_with_reconnector(
        connection: ConnectedSession,
        notifier: Arc<dyn SessionEventNotifier>,
        reconnector: Option<Arc<Reconnector>>,
    ) -> Result<Self, PersistentSessionError> {
        Self::from_stream_with_protocol_and_identity(
            connection.stream,
            notifier,
            reconnector,
            connection.protocol_version,
            connection.snapshot_schema_version,
            connection.identity,
            connection.local_root,
        )
    }

    #[cfg(test)]
    fn from_stream_with_protocol(
        stream: Box<dyn SessionStream>,
        notifier: Arc<dyn SessionEventNotifier>,
        reconnector: Option<Arc<Reconnector>>,
        protocol_version: u16,
        snapshot_schema_version: u16,
    ) -> Result<Self, PersistentSessionError> {
        Self::from_stream_with_protocol_and_identity(
            stream,
            notifier,
            reconnector,
            protocol_version,
            snapshot_schema_version,
            None,
            None,
        )
    }

    fn from_stream_with_protocol_and_identity(
        stream: Box<dyn SessionStream>,
        notifier: Arc<dyn SessionEventNotifier>,
        reconnector: Option<Arc<Reconnector>>,
        protocol_version: u16,
        snapshot_schema_version: u16,
        identity: Option<NativeSessionIdentity>,
        local_root: Option<PathBuf>,
    ) -> Result<Self, PersistentSessionError> {
        Self::from_stream_with_protocol_identity_and_recovery(
            stream,
            notifier,
            reconnector,
            protocol_version,
            snapshot_schema_version,
            identity,
            local_root,
            MAX_RECOVERY_SNAPSHOT_BYTES,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn from_stream_with_protocol_identity_and_recovery(
        stream: Box<dyn SessionStream>,
        notifier: Arc<dyn SessionEventNotifier>,
        reconnector: Option<Arc<Reconnector>>,
        protocol_version: u16,
        snapshot_schema_version: u16,
        identity: Option<NativeSessionIdentity>,
        local_root: Option<PathBuf>,
        recovery_limit: usize,
        recovery_work: Option<Arc<dyn Send + Sync>>,
    ) -> Result<Self, PersistentSessionError> {
        let (events_tx, events_rx) = mpsc::sync_channel(DEFAULT_EVENT_QUEUE_CAPACITY);
        let (commands_tx, commands_rx) = mpsc::sync_channel(DEFAULT_COMMAND_QUEUE_CAPACITY);
        let (completion_tx, completion_rx) = mpsc::sync_channel(1);
        let shared = Arc::new(Shared {
            id: SessionId::next(),
            automation_epoch: Arc::new(AutomationEpoch::new()),
            lifecycle_transition: Mutex::new(()),
            lifecycle: Mutex::new(SessionLifecycle::Starting),
            metrics: Mutex::new(SessionMetrics {
                event_queue_capacity: DEFAULT_EVENT_QUEUE_CAPACITY,
                ..SessionMetrics::default()
            }),
            protocol_version: Mutex::new(protocol_version),
            identity: Mutex::new(ConnectionProvenance {
                identity,
                local_root,
            }),
            recovered_terminal: Mutex::new(None),
            recovery_limit: recovery_limit.min(MAX_RECOVERY_SNAPSHOT_BYTES),
            recovery_work: Mutex::new(recovery_work),
            recovery_resize_blocked: AtomicBool::new(recovery_snapshot_required(
                protocol_version,
                snapshot_schema_version,
            )),
            recovery_adoption_blocked: AtomicBool::new(recovery_snapshot_required(
                protocol_version,
                snapshot_schema_version,
            )),
            #[cfg(test)]
            before_command_drain: Mutex::new(None),
            events: events_tx,
            notifier,
            cancelled: AtomicBool::new(false),
            reconnecting: AtomicBool::new(false),
            completion: Mutex::new(None),
            completion_receiver: Mutex::new(completion_rx),
        });
        shared.set_lifecycle(SessionLifecycle::Starting);

        let worker_shared = Arc::clone(&shared);
        let thread = thread::Builder::new()
            .name(format!("festerm-sessiond-client-{}", shared.id))
            .spawn(move || {
                client_worker(
                    worker_shared,
                    stream,
                    protocol_version,
                    snapshot_schema_version,
                    commands_rx,
                    completion_tx,
                )
            })
            .map_err(|error| {
                PersistentSessionError::new(format!(
                    "could not start persistent-session worker: {error}"
                ))
            })?;

        Ok(Self {
            shared,
            worker: Mutex::new(ClientWorker {
                commands: commands_tx,
                thread: Some(thread),
            }),
            events: Mutex::new(events_rx),
            reconnector,
        })
    }

    pub fn native_identity(&self) -> Option<NativeSessionIdentity> {
        self.shared
            .identity
            .lock()
            .expect("healthy native-identity lock")
            .identity
            .clone()
    }

    /// No filesystem discovery, IPC, attachment or environment lookup.
    pub fn local_session_target(&self) -> Option<LocalSessionTarget> {
        if self.shared.cancelled.load(Ordering::Acquire)
            || self.shared.reconnecting.load(Ordering::Acquire)
        {
            return None;
        }
        let provenance = self
            .shared
            .identity
            .lock()
            .expect("healthy native-identity lock");
        Some(LocalSessionTarget {
            root: provenance.local_root.clone()?,
            identity: provenance.identity.clone()?,
        })
    }

    /// Whether a manual, resume-only reconnect can currently be requested.
    pub fn reconnect_available(&self) -> bool {
        self.reconnector.is_some()
            && !self.shared.cancelled.load(Ordering::Acquire)
            && !self.shared.reconnecting.load(Ordering::Acquire)
            && matches!(
                self.lifecycle(),
                SessionLifecycle::Disconnected(_) | SessionLifecycle::Failed(_)
            )
    }

    /// Returns a newly attached daemon's recovered terminal state, if one has
    /// arrived since the previous call, and immediately acknowledges adoption.
    /// Use [`Self::take_recovered_terminal_deferred`] when takeover must wait
    /// until the snapshot has been installed.
    pub fn take_recovered_terminal(&self) -> Option<Terminal> {
        let terminal = self.take_recovered_terminal_deferred();
        if terminal.is_some() {
            self.acknowledge_recovery_adoption();
        }
        terminal
    }

    /// Transfers the snapshot without acknowledging frontend adoption. The
    /// caller must acknowledge only after its frontend has accepted it.
    pub fn take_recovered_terminal_deferred(&self) -> Option<Terminal> {
        let terminal = self
            .shared
            .recovered_terminal
            .lock()
            .expect("persistent session recovery lock is healthy")
            .take();
        if terminal.is_some() {
            self.shared
                .recovery_work
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .take();
        }
        terminal
    }

    pub fn acknowledge_recovery_adoption(&self) {
        self.shared
            .recovery_adoption_blocked
            .store(false, Ordering::Release);
        self.shared
            .recovery_resize_blocked
            .store(false, Ordering::Release);
    }

    pub fn recovery_protocol_is_authoritative(&self) -> bool {
        *self
            .shared
            .protocol_version
            .lock()
            .expect("persistent protocol-version lock is healthy")
            >= 2
    }

    /// Starts an asynchronous attachment to the existing named daemon.
    ///
    /// This never starts a shell. `Ok(())` acknowledges the request; connection
    /// failures arrive through the normal error/lifecycle events. Commands from
    /// the previous transport are discarded, and input is rejected while the
    /// connection is being established.
    pub fn try_reconnect(&self) -> Result<(), PersistentSessionError> {
        self.try_reconnect_selected(None)
    }

    /// One explicitly confirmed take-back of this displaced local attachment.
    /// The exact connected provenance is required; no discovery by name, shell
    /// creation or persistent change to ordinary reconnect policy is permitted.
    /// Read-only occupied-generation validation runs on the reconnect worker.
    pub fn try_take_back(
        &self,
        expected: &LocalSessionTarget,
    ) -> Result<(), PersistentSessionError> {
        self.try_reconnect_selected(Some(expected.clone()))
    }

    fn try_reconnect_selected(
        &self,
        take_back: Option<LocalSessionTarget>,
    ) -> Result<(), PersistentSessionError> {
        let mut worker = self
            .worker
            .lock()
            .expect("persistent worker lock is healthy");
        if !self.reconnect_available() {
            return Err(PersistentSessionError::new(
                "persistent session is not available for reconnect",
            ));
        }
        if let Some(expected) = &take_back {
            if self.local_session_target().as_ref() != Some(expected)
                || !matches!(self.lifecycle(), SessionLifecycle::Disconnected(error)
                    if error.message() == DISPLACED_REASON)
            {
                return Err(PersistentSessionError::new(
                    "The displaced local session changed. No client was disconnected.",
                ));
            }
        }
        let reconnector = Arc::clone(self.reconnector.as_ref().expect("named session"));
        let drop_pending_events = *self
            .shared
            .protocol_version
            .lock()
            .expect("persistent protocol-version lock is healthy")
            >= 2;
        self.shared.reconnecting.store(true, Ordering::Release);
        self.shared.update_lifecycle(SessionLifecycle::Starting);
        self.shared
            .recovered_terminal
            .lock()
            .expect("healthy recovery lock")
            .take();
        self.shared
            .recovery_resize_blocked
            .store(false, Ordering::Release);
        self.shared
            .recovery_adoption_blocked
            .store(false, Ordering::Release);
        if drop_pending_events {
            self.drain_pending_events();
        }
        self.shared.notifier.notify();

        let previous = Arc::new(Mutex::new(worker.thread.take()));
        let previous_worker = Arc::clone(&previous);
        let (commands, receiver) = mpsc::sync_channel(DEFAULT_COMMAND_QUEUE_CAPACITY);
        let (completion, completion_receiver) = mpsc::sync_channel(1);
        let failure_completion = completion.clone();
        worker.commands = commands;
        *self
            .shared
            .completion
            .lock()
            .expect("healthy completion lock") = None;
        *self
            .shared
            .completion_receiver
            .lock()
            .expect("healthy completion receiver lock") = completion_receiver;
        let shared = Arc::clone(&self.shared);
        match thread::Builder::new()
            .name(format!("festerm-sessiond-reconnect-{}", shared.id))
            .spawn(move || {
                let previous = previous_worker
                    .lock()
                    .expect("healthy previous worker lock")
                    .take();
                if let Some(previous) = previous {
                    if previous.join().is_err() {
                        reconnect_failed(&shared, "previous session worker panicked");
                        let _ = completion.send(ShutdownResult::AlreadyStopped);
                        return;
                    }
                }
                if shared.cancelled.load(Ordering::Acquire) {
                    finish_cancelled_reconnect(&shared, &completion);
                    return;
                }
                shared.set_lifecycle(SessionLifecycle::Starting);
                let connection = if let Some(target) = take_back {
                    connect_local_take_back(&target, &shared.cancelled, drop_pending_events)
                } else {
                    reconnector(&shared.cancelled)
                };
                if shared.cancelled.load(Ordering::Acquire) {
                    finish_cancelled_reconnect(&shared, &completion);
                    return;
                }
                match connection {
                    Ok(connection) => {
                        if (connection.protocol_version >= 2) != drop_pending_events {
                            reconnect_failed(&shared, RECONNECT_PROTOCOL_CHANGED);
                            let _ = completion.send(ShutdownResult::AlreadyStopped);
                            return;
                        }
                        *shared
                            .identity
                            .lock()
                            .expect("healthy native-identity lock") = ConnectionProvenance {
                            identity: connection.identity,
                            local_root: connection.local_root,
                        };
                        *shared
                            .protocol_version
                            .lock()
                            .expect("healthy protocol-version lock") = connection.protocol_version;
                        shared.recovery_resize_blocked.store(
                            recovery_snapshot_required(
                                connection.protocol_version,
                                connection.snapshot_schema_version,
                            ),
                            Ordering::Release,
                        );
                        shared.recovery_adoption_blocked.store(
                            recovery_snapshot_required(
                                connection.protocol_version,
                                connection.snapshot_schema_version,
                            ),
                            Ordering::Release,
                        );
                        shared.reconnecting.store(false, Ordering::Release);
                        client_worker(
                            shared,
                            connection.stream,
                            connection.protocol_version,
                            connection.snapshot_schema_version,
                            receiver,
                            completion,
                        );
                    }
                    Err(error) => {
                        reconnect_failed(&shared, error.to_string());
                        let _ = completion.send(ShutdownResult::AlreadyStopped);
                    }
                }
            }) {
            Ok(thread) => {
                worker.thread = Some(thread);
                Ok(())
            }
            Err(error) => {
                worker.thread = previous
                    .lock()
                    .expect("healthy previous worker lock")
                    .take();
                self.shared.reconnecting.store(false, Ordering::Release);
                let error = PersistentSessionError::new(format!(
                    "could not start persistent-session reconnect worker: {error}"
                ));
                self.shared
                    .update_lifecycle(SessionLifecycle::Failed(SessionError::new(
                        SessionErrorKind::Output,
                        error.to_string(),
                    )));
                let _ = failure_completion.try_send(ShutdownResult::AlreadyStopped);
                self.shared.notifier.notify();
                Err(error)
            }
        }
    }

    fn send(
        &self,
        command: SessionCommand,
        operation: SessionOperation,
    ) -> Result<(), SessionSendError> {
        let worker = self
            .worker
            .lock()
            .expect("persistent worker lock is healthy");
        if operation != SessionOperation::Shutdown
            && (self.shared.cancelled.load(Ordering::Acquire)
                || self.shared.reconnecting.load(Ordering::Acquire)
                || self
                    .shared
                    .recovery_adoption_blocked
                    .load(Ordering::Acquire)
                || !matches!(
                    self.lifecycle(),
                    SessionLifecycle::Starting | SessionLifecycle::Running
                ))
        {
            return Err(SessionSendError::Closed { operation });
        }
        send_command(&worker.commands, command, operation)
    }

    fn send_recovery_sync(
        &self,
        command: RecoverySyncCommand,
    ) -> Result<(), PersistentSessionError> {
        let protocol_version = *self
            .shared
            .protocol_version
            .lock()
            .expect("persistent session protocol-version lock is not poisoned");
        if protocol_version < 2
            || self.shared.cancelled.load(Ordering::Acquire)
            || self.shared.reconnecting.load(Ordering::Acquire)
            || self
                .shared
                .recovery_adoption_blocked
                .load(Ordering::Acquire)
            || !matches!(
                self.lifecycle(),
                SessionLifecycle::Starting | SessionLifecycle::Running
            )
        {
            return Ok(());
        }
        let payload = encode_recovery_sync_command(&command)?;
        let worker = self
            .worker
            .lock()
            .expect("persistent worker lock is healthy");
        match worker
            .commands
            .try_send(SessionCommand::RecoverySync(payload))
        {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(PersistentSessionError::new(
                "persistent-session recovery sync queue is full",
            )),
            Err(TrySendError::Disconnected(_)) => Err(PersistentSessionError::new(
                "persistent-session recovery sync worker is no longer running",
            )),
        }
    }

    fn drain_pending_events(&self) {
        let receiver = self
            .events
            .lock()
            .expect("persistent session event receiver lock is not poisoned");
        let mut drained = 0usize;
        while receiver.try_recv().is_ok() {
            drained += 1;
        }
        if drained > 0 {
            let mut metrics = self
                .shared
                .metrics
                .lock()
                .expect("persistent session metrics lock is not poisoned");
            metrics.event_queue_depth = metrics.event_queue_depth.saturating_sub(drained);
        }
    }
}

fn reconnect_failed(shared: &Shared, message: impl Into<String>) {
    let error = SessionError::new(SessionErrorKind::Output, message.into());
    shared.record_error(error.clone());
    shared.set_lifecycle(SessionLifecycle::Disconnected(error));
    shared.reconnecting.store(false, Ordering::Release);
    shared.notifier.notify();
}

fn finish_cancelled_reconnect(shared: &Shared, completion: &SyncSender<ShutdownResult>) {
    shared.reconnecting.store(false, Ordering::Release);
    shared.set_lifecycle(SessionLifecycle::Stopped);
    let _ = completion.send(ShutdownResult::Stopped);
}

fn connect_existing(name: &str) -> Result<ConnectedSession, PersistentSessionError> {
    connect_existing_with_cancel(name, &AtomicBool::new(false), None)
}

// The normal connector performs a second exact registry/liveness check and
// protocol-3 admission. This observation never authorizes another generation.
fn connect_local_take_back(
    target: &LocalSessionTarget,
    cancelled: &AtomicBool,
    snapshot_protocol: bool,
) -> Result<ConnectedSession, PersistentSessionError> {
    let registry = load_registry_in_with_cancel(&target.root, cancelled)?;
    let original = &target.identity;
    let record = registry
        .sessions
        .get(&original.name)
        .filter(|record| NativeSessionIdentity::from_record(record) == *original && record.attached)
        .ok_or_else(|| {
            PersistentSessionError::new(
        "The reviewed session changed or is no longer occupied. No client was disconnected.",
    )
        })?;
    let selected = UnattachedSession {
        name: original.name.clone(),
        pid: original.pid,
        endpoint: original.endpoint.clone(),
        created_at_unix_ms: original.created_at_unix_ms,
        shell: record.shell.clone(),
        arguments: record.arguments.clone(),
        working_directory: record.working_directory.clone(),
    };
    connect_discovered_with_cancel(
        &selected,
        &target.root,
        false,
        cancelled,
        Some(snapshot_protocol),
    )
}

fn connect_discovered_with_cancel(
    selected: &UnattachedSession,
    root: &std::path::Path,
    require_unattached: bool,
    cancelled: &AtomicBool,
    snapshot_protocol: Option<bool>,
) -> Result<ConnectedSession, PersistentSessionError> {
    let registry = load_registry_in_with_cancel(root, cancelled)?;
    let record = registry.sessions.get(&selected.name).filter(|record| {
        record.pid == selected.pid
            && record.created_at_unix_ms == selected.created_at_unix_ms
            && record.socket == selected.endpoint
            && (!require_unattached || !record.attached)
    }).ok_or_else(|| PersistentSessionError::new(
        "The selected native session exited, changed, or attached elsewhere. Refresh Running Sessions and try again."
    ))?;
    ensure_reconnect_protocol(record, snapshot_protocol)?;
    if !record_is_live(root, record)? {
        return Err(PersistentSessionError::new(
            "The selected native daemon is no longer running. Refresh Running Sessions.",
        ));
    }
    if record.protocol_version < 3 {
        return Err(PersistentSessionError::new(
            "This older native daemon cannot verify the selected generation at admission. Use its compatible fesTerm version to access or end the session.",
        ));
    }
    let mut connected = connect_record_admitted(
        record,
        cancelled,
        !require_unattached,
        AttachKind::Local,
        MAX_RECOVERY_SNAPSHOT_BYTES as u32,
    )?;
    connected.local_root = Some(root.into());
    Ok(connected)
}

fn connect_existing_with_cancel(
    name: &str,
    cancelled: &AtomicBool,
    snapshot_protocol: Option<bool>,
) -> Result<ConnectedSession, PersistentSessionError> {
    if cancelled.load(Ordering::Acquire) {
        return Err(PersistentSessionError::new("session connection cancelled"));
    }
    let root = runtime_root()?;
    let registry = load_registry_in_with_cancel(&root, cancelled)?;
    let mut connected =
        connect_existing_in_registry_with_cancel(&registry, name, cancelled, snapshot_protocol)?;
    connected.local_root = Some(root);
    Ok(connected)
}

#[cfg(test)]
fn connect_existing_in_registry(
    registry: &SessionRegistry,
    name: &str,
) -> Result<ConnectedSession, PersistentSessionError> {
    connect_existing_in_registry_with_cancel(registry, name, &AtomicBool::new(false), None)
}

fn connect_existing_in_registry_with_cancel(
    registry: &SessionRegistry,
    name: &str,
    cancelled: &AtomicBool,
    snapshot_protocol: Option<bool>,
) -> Result<ConnectedSession, PersistentSessionError> {
    let record = match registry.sessions.get(name) {
        Some(record) => record,
        None => {
            if let Some(declared) = registry.unreadable.get(name) {
                return Err(unreadable_record_error(name, *declared));
            }
            return Err(PersistentSessionError::new(format!(
                "no locally running session named '{name}' is registered"
            )));
        }
    };
    ensure_protocol_compatible(record)?;
    ensure_reconnect_protocol(record, snapshot_protocol)?;
    connect_record_with_cancel(record, cancelled).map_err(|error| {
        PersistentSessionError::new(format!(
            "session '{name}' is registered to process {} but is not accepting connections \
             ({error}); run `festerm-sessiond kill --name {name}` to clear it",
            record.pid,
        ))
    })
}

fn ensure_reconnect_protocol(
    record: &SessionRecord,
    snapshot_protocol: Option<bool>,
) -> Result<(), PersistentSessionError> {
    if snapshot_protocol.is_some_and(|expected| expected != (record.protocol_version >= 2)) {
        return Err(PersistentSessionError::new(RECONNECT_PROTOCOL_CHANGED));
    }
    Ok(())
}

impl Session for PersistentSession {
    fn id(&self) -> SessionId {
        self.shared.id
    }

    fn lifecycle(&self) -> SessionLifecycle {
        self.shared.lifecycle()
    }

    fn automation_epoch(&self) -> Option<Arc<AutomationEpoch>> {
        Some(Arc::clone(&self.shared.automation_epoch))
    }

    fn metrics(&self) -> SessionMetrics {
        *self
            .shared
            .metrics
            .lock()
            .expect("persistent session metrics lock is not poisoned")
    }

    fn try_send_input(&self, bytes: &[u8]) -> Result<(), SessionSendError> {
        if bytes.len() > MAX_IO_CHUNK_BYTES {
            return Err(SessionSendError::TooLarge {
                operation: SessionOperation::Input,
                maximum: MAX_IO_CHUNK_BYTES,
                actual: bytes.len(),
            });
        }
        self.send(
            SessionCommand::Input(bytes.to_vec()),
            SessionOperation::Input,
        )
    }

    fn try_resize(&self, size: TerminalSize) -> Result<(), SessionSendError> {
        if self.shared.recovery_resize_blocked.load(Ordering::Acquire) {
            return Err(SessionSendError::Full {
                operation: SessionOperation::Resize,
                capacity: DEFAULT_COMMAND_QUEUE_CAPACITY,
            });
        }
        self.send(SessionCommand::Resize(size), SessionOperation::Resize)
    }

    fn try_shutdown(&self) -> Result<(), SessionSendError> {
        self.shared.request_stop();
        match self.send(SessionCommand::Shutdown, SessionOperation::Shutdown) {
            // Cancellation is out of band, so a saturated command queue
            // cannot prevent the worker from observing shutdown.
            Err(SessionSendError::Full { .. }) => Ok(()),
            result => result,
        }
    }

    fn try_recv_event(&self) -> Result<SessionEvent, SessionTryReceiveError> {
        match self
            .events
            .lock()
            .expect("persistent session event receiver lock is not poisoned")
            .try_recv()
        {
            Ok(event) => {
                let mut metrics = self
                    .shared
                    .metrics
                    .lock()
                    .expect("persistent session metrics lock is not poisoned");
                metrics.event_queue_depth = metrics.event_queue_depth.saturating_sub(1);
                Ok(event)
            }
            Err(TryRecvError::Empty) => Err(SessionTryReceiveError::Empty),
            Err(TryRecvError::Disconnected) => Err(SessionTryReceiveError::Closed),
        }
    }

    fn terminal_replies_owned_by_backend(&self) -> bool {
        self.recovery_protocol_is_authoritative()
    }

    fn shutdown(&self, timeout: Duration) -> Result<ShutdownResult, ShutdownError> {
        if let Some(result) = *self
            .shared
            .completion
            .lock()
            .expect("persistent session completion lock is not poisoned")
        {
            return Ok(result);
        }
        match self.try_shutdown() {
            Ok(()) | Err(SessionSendError::Closed { .. }) => {}
            Err(error) => return Err(ShutdownError::Request(error)),
        }
        let result = self
            .shared
            .completion_receiver
            .lock()
            .expect("persistent session completion receiver lock is not poisoned")
            .recv_timeout(timeout)
            .map_err(|error| match error {
                RecvTimeoutError::Timeout => ShutdownError::TimedOut { timeout },
                RecvTimeoutError::Disconnected => ShutdownError::Failed(SessionError::new(
                    SessionErrorKind::Shutdown,
                    "persistent-session worker closed before shutdown completed",
                )),
            })?;
        *self
            .shared
            .completion
            .lock()
            .expect("persistent session completion lock is not poisoned") = Some(result);
        Ok(result)
    }
}

fn send_command(
    sender: &SyncSender<SessionCommand>,
    command: SessionCommand,
    operation: SessionOperation,
) -> Result<(), SessionSendError> {
    match sender.try_send(command) {
        Ok(()) => Ok(()),
        Err(TrySendError::Full(_)) => Err(SessionSendError::Full {
            operation,
            capacity: DEFAULT_COMMAND_QUEUE_CAPACITY,
        }),
        Err(TrySendError::Disconnected(_)) => Err(SessionSendError::Closed { operation }),
    }
}

/// One protocol frame waiting for room on the transport, and what the
/// application should be told once the daemon has all of it.
struct OutboundFrame {
    bytes: Vec<u8>,
    written: usize,
    input_bytes: usize,
    resize_applied: Option<TerminalSize>,
}

impl OutboundFrame {
    fn remaining(&self) -> &[u8] {
        &self.bytes[self.written..]
    }
}

/// Frames the client still owes the daemon, in the order they were requested.
///
/// Input is queued rather than written where it is requested so that a daemon
/// which is momentarily refusing bytes cannot stop this client reading. Both
/// ends of this transport write to each other, and both apply backpressure by
/// simply not reading, so a client that blocks inside a write until it
/// succeeds can deadlock against a daemon doing the same thing. Making partial
/// progress and coming back next pass is what breaks that cycle.
/// At most one command-channel's worth of frames is staged here; later
/// commands stay in that bounded channel until the transport makes room.
#[derive(Default)]
struct OutboundFrames {
    frames: VecDeque<OutboundFrame>,
    legacy_resize_ack: bool,
}

impl OutboundFrames {
    fn new(protocol_version: u16) -> Self {
        Self {
            frames: VecDeque::new(),
            legacy_resize_ack: protocol_version < 2,
        }
    }
    fn is_full(&self) -> bool {
        self.frames.len() >= DEFAULT_COMMAND_QUEUE_CAPACITY
    }

    fn push_input(&mut self, bytes: &[u8]) {
        debug_assert!(!self.is_full());
        let input_bytes = bytes.len();
        self.frames.push_back(OutboundFrame {
            bytes: encode_frame(FRAME_INPUT, bytes),
            written: 0,
            input_bytes,
            resize_applied: None,
        });
    }

    fn push_resize(&mut self, size: TerminalSize) {
        debug_assert!(!self.is_full());
        self.frames.push_back(OutboundFrame {
            bytes: encode_frame(FRAME_RESIZE, &encode_resize(size)),
            written: 0,
            input_bytes: 0,
            resize_applied: Some(size),
        });
    }

    fn push_recovery_sync(&mut self, payload: Vec<u8>) {
        debug_assert!(!self.is_full());
        self.frames.push_back(OutboundFrame {
            bytes: encode_frame(FRAME_RECOVERY_SYNC, &payload),
            written: 0,
            input_bytes: 0,
            resize_applied: None,
        });
    }

    fn push_recovery_adopted(&mut self) {
        debug_assert!(!self.is_full());
        self.frames.push_back(OutboundFrame {
            bytes: encode_frame(FRAME_RECOVERY_ADOPTED, &[]),
            written: 0,
            input_bytes: 0,
            resize_applied: None,
        });
    }

    fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    fn recovery_adoption_pending(&self) -> bool {
        // Reuse the canonical encoder rather than duplicating header offsets.
        // Written offsets do not alter a frame's bytes until the whole frame
        // has been delivered and removed from this bounded queue.
        let adopted = encode_frame(FRAME_RECOVERY_ADOPTED, &[]);
        self.frames.iter().any(|frame| frame.bytes == adopted)
    }

    /// Writes as much as the transport will accept right now, recording the
    /// offset reached so a frame is never partially rewritten.
    ///
    /// The stream carries a write timeout so a wedged daemon cannot pin this
    /// thread forever, but a timeout is backpressure, not a failure: the
    /// daemon is busy, usually because it is trying to hand us output we have
    /// not read yet. Treating it as a transport failure used to end this
    /// worker, which dropped the command channel and left the session unable
    /// to accept another keystroke for the rest of its life.
    fn pump<W: Write + ?Sized>(
        &mut self,
        writer: &mut W,
        shared: &Shared,
        events: &mut VecDeque<SessionEvent>,
    ) -> io::Result<()> {
        let mut budget = MAX_IO_CHUNK_BYTES;
        while let Some(frame) = self.frames.front_mut() {
            if frame.resize_applied.is_some() && events.len() >= DEFAULT_EVENT_QUEUE_CAPACITY {
                return Ok(());
            }
            while frame.written < frame.bytes.len() {
                if budget == 0 || shared.cancelled.load(Ordering::Acquire) {
                    return Ok(());
                }
                let count = budget.min(frame.remaining().len());
                match writer.write(&frame.remaining()[..count]) {
                    Ok(0) => {
                        return Err(io::Error::new(
                            io::ErrorKind::WriteZero,
                            "persistent-session daemon accepted no bytes",
                        ))
                    }
                    Ok(count) => {
                        frame.written += count;
                        budget -= count;
                    }
                    Err(error) if is_retryable_write(&error) => return Ok(()),
                    Err(error) => return Err(error),
                }
            }
            // Windows named-pipe `flush` maps to `FlushFileBuffers`, which
            // blocks until the peer has drained everything written - exactly
            // the wait this loop exists to avoid. The pipe delivers without
            // it; only the Unix socket needs the nudge.
            #[cfg(not(windows))]
            match writer.flush() {
                Ok(()) => {}
                Err(error) if is_retryable_write(&error) => {}
                Err(error) => return Err(error),
            }
            let frame = self
                .frames
                .pop_front()
                .expect("the front frame stays queued until it is fully written");
            if 0 < frame.input_bytes {
                shared
                    .metrics
                    .lock()
                    .expect("persistent session metrics lock is not poisoned")
                    .input_bytes += frame.input_bytes as u64;
            }
            if let Some(size) = frame.resize_applied {
                shared
                    .metrics
                    .lock()
                    .expect("persistent session metrics lock is not poisoned")
                    .resize_count += 1;
                if self.legacy_resize_ack {
                    events.push_back(SessionEvent::ResizeApplied(size));
                }
            }
        }
        Ok(())
    }
}

fn is_retryable_write(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}

fn read_initial_recovery_terminal(
    stream: &mut dyn SessionStream,
    cancelled: &AtomicBool,
    protocol_version: u16,
    snapshot_schema_version: u16,
    maximum: usize,
) -> Result<Option<Terminal>, io::Error> {
    read_recovery_terminal_with_abort(
        stream,
        protocol_version,
        snapshot_schema_version,
        maximum,
        || {
            cancelled.load(Ordering::Acquire).then(|| {
                io::Error::new(
                    io::ErrorKind::Interrupted,
                    "persistent-session recovery read cancelled",
                )
            })
        },
    )
}

pub fn read_attach_recovery_terminal<R: Read>(
    stream: &mut R,
    protocol_version: u16,
    snapshot_schema_version: u16,
    deadline: Instant,
) -> Result<Option<Terminal>, io::Error> {
    read_recovery_terminal_with_abort(
        stream,
        protocol_version,
        snapshot_schema_version,
        MAX_RECOVERY_SNAPSHOT_BYTES,
        || {
            (Instant::now() >= deadline).then(|| {
                io::Error::new(
                    io::ErrorKind::TimedOut,
                    "attach recovery prelude exceeded the read deadline",
                )
            })
        },
    )
}

fn read_recovery_terminal_with_abort<R: Read + ?Sized>(
    stream: &mut R,
    protocol_version: u16,
    snapshot_schema_version: u16,
    maximum: usize,
    mut should_abort: impl FnMut() -> Option<io::Error>,
) -> Result<Option<Terminal>, io::Error> {
    if protocol_version < 2 {
        return Ok(None);
    }
    if !snapshot_schema_is_supported(snapshot_schema_version) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "persistent-session recovery snapshot schema {} is unsupported",
                snapshot_schema_version
            ),
        ));
    }

    let mut header = [0u8; RECOVERY_HEADER_BYTES];
    read_protocol_bytes(stream, &mut header, &mut should_abort)?;
    if &header[..RECOVERY_MAGIC.len()] != RECOVERY_MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "persistent-session recovery prelude has an invalid magic value",
        ));
    }
    let payload_len = usize::try_from(u64::from_be_bytes(
        header[RECOVERY_MAGIC.len()..RECOVERY_HEADER_BYTES]
            .try_into()
            .expect("fixed recovery header"),
    ))
    .map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "persistent-session recovery snapshot length overflows usize",
        )
    })?;
    if payload_len > maximum {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "persistent-session recovery snapshot exceeds the protocol limit",
        ));
    }
    let mut payload = RecoveryWireBuffer::from_vec(Vec::new());
    while payload.bytes.len() < payload_len {
        let start = payload.bytes.len();
        let end = start + (payload_len - start).min(RECOVERY_READ_CHUNK_BYTES);
        payload.grow_for_read(end, payload_len).map_err(|error| {
            io::Error::new(
                io::ErrorKind::OutOfMemory,
                format!("could not allocate persistent-session recovery snapshot: {error}"),
            )
        })?;
        read_protocol_bytes(stream, &mut payload.bytes[start..end], &mut should_abort)?;
    }
    let (semantics, bytes) = if snapshot_schema_version < TAGGED_RECOVERY_SNAPSHOT_SCHEMA_VERSION {
        (
            festerm_core::TerminalSemantics::Legacy,
            payload.bytes.as_slice(),
        )
    } else {
        payload
            .bytes
            .split_first()
            .and_then(|(&id, bytes)| {
                let semantics = festerm_core::TerminalSemantics::from_wire_id(id)?;
                (semantics != festerm_core::TerminalSemantics::SafeFraming
                    || snapshot_schema_version >= RECOVERY_SNAPSHOT_SCHEMA_VERSION)
                    .then_some((semantics, bytes))
            })
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "persistent-session recovery snapshot has unsupported terminal semantics",
                )
            })?
    };
    let decoded = if snapshot_schema_version == 2 {
        bincode_options()
            .with_limit(maximum as u64)
            .deserialize::<Schema2RecoveryTerminal>(bytes)
            .map(|snapshot| snapshot.0)
    } else {
        bincode_options()
            .with_limit(maximum as u64)
            .deserialize::<Terminal>(bytes)
    };
    let mut terminal = decoded.map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("persistent-session recovery snapshot is invalid: {error}"),
        )
    })?;
    terminal.set_semantics(semantics);
    drop(payload);
    terminal.validate_recovery_snapshot().map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("persistent-session recovery snapshot is invalid: {error}"),
        )
    })?;
    if terminal.scrollback_stats().charged_bytes() > maximum
        || (maximum < MAX_RECOVERY_SNAPSHOT_BYTES
            && terminal.scrollback_stats().limit_bytes() > 64 * 1024 * 1024)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "persistent-session retained history allocation exceeds the protocol limit",
        ));
    }
    observe_recovery_allocation_restore();
    terminal.restore_recovery_snapshot_allocations();
    Ok(Some(terminal))
}

struct Schema2RecoveryTerminal(Terminal);

impl<'de> Deserialize<'de> for Schema2RecoveryTerminal {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Terminal::deserialize_recovery_snapshot_v2(deserializer).map(Self)
    }
}

fn read_protocol_bytes(
    stream: &mut (impl Read + ?Sized),
    mut destination: &mut [u8],
    should_abort: &mut impl FnMut() -> Option<io::Error>,
) -> Result<(), io::Error> {
    while !destination.is_empty() {
        if let Some(error) = should_abort() {
            return Err(error);
        }
        match stream.read(destination) {
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!("{RECOVERY_DISCONNECT_MESSAGE}; retry attachment"),
                ))
            }
            Ok(count) => {
                let (_, remaining) = destination.split_at_mut(count);
                destination = remaining;
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn client_worker(
    shared: Arc<Shared>,
    mut stream: Box<dyn SessionStream>,
    protocol_version: u16,
    snapshot_schema_version: u16,
    commands: Receiver<SessionCommand>,
    completion: SyncSender<ShutdownResult>,
) {
    // Retain actual reader work even after the frontend/actor is dropped.
    let recovery_work = shared
        .recovery_work
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    match read_initial_recovery_terminal(
        &mut *stream,
        &shared.cancelled,
        protocol_version,
        snapshot_schema_version,
        shared.recovery_limit,
    ) {
        Ok(Some(terminal)) => {
            drop(recovery_work); // payload gone; Shared still owns recovered state.

            *shared
                .recovered_terminal
                .lock()
                .expect("persistent session recovery lock is not poisoned") = Some(terminal);
            shared.notifier.notify();
        }
        Ok(None) => {}
        Err(error) if error.kind() == io::ErrorKind::Interrupted => {
            shared.set_lifecycle(SessionLifecycle::Stopped);
            let _ = completion.send(ShutdownResult::Stopped);
            return;
        }
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
            shared.set_lifecycle(SessionLifecycle::Disconnected(SessionError::new(
                SessionErrorKind::Output,
                RECOVERY_RETRY_MESSAGE,
            )));
            let _ = completion.send(ShutdownResult::AlreadyStopped);
            return;
        }
        Err(error) => {
            fail_transport(&shared, SessionErrorKind::Output, error);
            let _ = completion.send(ShutdownResult::AlreadyStopped);
            return;
        }
    }
    shared.set_lifecycle(SessionLifecycle::Running);
    let mut legacy_scanner = OutputScanner::default();
    let mut server_parser = ServerFrameParser::default();
    let mut buffer = [0u8; 4096];
    let mut outbound = OutboundFrames::new(protocol_version);
    let mut adoption_sent = protocol_version < 2;
    // Events the application has not taken yet. Holding them here rather than
    // blocking inside the send is what keeps input flowing while the GUI is
    // behind. Resize acknowledgements also occupy this bounded queue; once
    // full, later commands wait in order rather than building a hidden backlog.
    let mut pending_events: VecDeque<SessionEvent> = VecDeque::new();
    loop {
        if shared.cancelled.load(Ordering::Acquire) {
            shared.set_lifecycle(SessionLifecycle::Stopped);
            let _ = completion.send(ShutdownResult::Stopped);
            return;
        }
        if !adoption_sent && !shared.recovery_adoption_blocked.load(Ordering::Acquire) {
            outbound.push_recovery_adopted();
            adoption_sent = true;
        }
        #[cfg(test)]
        if let Some(pause) = shared.before_command_drain.lock().unwrap().take() {
            pause();
        }
        // Frontend adoption may change after the sample above. Only this
        // worker's queued adoption frame permits later commands onto the wire.
        while adoption_sent && !outbound.is_full() {
            match commands.try_recv() {
                Ok(SessionCommand::Input(bytes)) => outbound.push_input(&bytes),
                Ok(SessionCommand::Resize(size)) => outbound.push_resize(size),
                Ok(SessionCommand::RecoverySync(payload)) => outbound.push_recovery_sync(payload),
                Ok(SessionCommand::Shutdown) => {
                    shared.set_lifecycle(SessionLifecycle::Stopped);
                    let _ = completion.send(ShutdownResult::Stopped);
                    return;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }

        if let Err(error) = outbound.pump(&mut stream, &shared, &mut pending_events) {
            // A displaced daemon writes STOLEN then closes this duplex stream.
            // A queued write can fail before our next read consumes that notice.
            // Only an actual framed notice may override the original failure.
            if protocol_version >= 2
                && adoption_sent
                && !outbound.recovery_adoption_pending()
                && !shared.recovery_adoption_blocked.load(Ordering::Acquire)
                && read_stolen_after_write_failure(
                    &mut *stream,
                    &mut server_parser,
                    &mut pending_events,
                    &shared,
                )
            {
                finish_displaced(&shared, &mut pending_events, &completion);
                return;
            }
            fail_transport(&shared, SessionErrorKind::Input, error);
            let _ = completion.send(ShutdownResult::Stopped);
            return;
        }

        while let Some(event) = pending_events.pop_front() {
            if let Err(rejected) = shared.try_send_event(event) {
                pending_events.push_front(rejected);
                break;
            }
        }

        // Output the application has not taken yet must reach it before any
        // more is read. Input can still advance above while ordinary output
        // waits, but a full resize-acknowledgement backlog also stalls later
        // commands to preserve their order without unbounded buffering.
        if !pending_events.is_empty() {
            thread::sleep(POLL_INTERVAL);
            continue;
        }

        if shared.recovery_adoption_blocked.load(Ordering::Acquire) {
            thread::sleep(POLL_INTERVAL);
            continue;
        }

        match stream.read(&mut buffer) {
            Ok(0) => {
                shared.invalidate_automation_epoch();
                if protocol_version < 2 {
                    if let Some(output) = legacy_scanner.close() {
                        send_output(&shared, output);
                    }
                } else {
                    match server_parser.close() {
                        Ok(Some(output)) => send_output(&shared, output),
                        Ok(None) => {}
                        Err(error) => {
                            fail_transport(&shared, SessionErrorKind::Output, error);
                        }
                    }
                }
                shared.set_lifecycle(SessionLifecycle::Disconnected(SessionError::new(
                    SessionErrorKind::Output,
                    "persistent-session daemon closed unexpectedly",
                )));
                let _ = completion.send(ShutdownResult::AlreadyStopped);
                return;
            }
            Ok(count) => {
                if protocol_version >= 2 {
                    if let Err(error) = server_parser.push(&buffer[..count]) {
                        fail_transport(&shared, SessionErrorKind::Output, error);
                        let _ = completion.send(ShutdownResult::AlreadyStopped);
                        return;
                    }
                    loop {
                        match server_parser.next_event() {
                            Ok(Some(ServerFrameEvent::Output(output))) => {
                                pending_events.push_back(count_output(&shared, output));
                            }
                            Ok(Some(ServerFrameEvent::RecoverySync(payload))) => {
                                pending_events.push_back(SessionEvent::RecoverySync(payload));
                            }
                            Ok(Some(ServerFrameEvent::ResizeApplied(size))) => {
                                pending_events.push_back(SessionEvent::ResizeApplied(size));
                            }
                            Ok(Some(ServerFrameEvent::Stolen)) => {
                                finish_displaced(&shared, &mut pending_events, &completion);
                                return;
                            }
                            Ok(Some(ServerFrameEvent::Exited)) => {
                                shared.invalidate_automation_epoch();
                                while let Some(event) = pending_events.pop_front() {
                                    shared.send_event(event);
                                }
                                shared.set_lifecycle(SessionLifecycle::Exited(
                                    SessionExit::with_exit_code(0),
                                ));
                                let _ = completion.send(ShutdownResult::AlreadyStopped);
                                return;
                            }
                            Ok(None) => break,
                            Err(error) => {
                                fail_transport(&shared, SessionErrorKind::Output, error);
                                let _ = completion.send(ShutdownResult::AlreadyStopped);
                                return;
                            }
                        }
                    }
                } else {
                    match legacy_scanner.push(&buffer[..count]) {
                        ScanResult::Output(output) => {
                            pending_events.push_back(count_output(&shared, output))
                        }
                        ScanResult::Pending => {}
                        ScanResult::Stolen(output) => {
                            shared.invalidate_automation_epoch();
                            if !output.is_empty() {
                                send_output(&shared, output);
                            }
                            shared.set_lifecycle(SessionLifecycle::Disconnected(
                                SessionError::new(SessionErrorKind::Output, DISPLACED_REASON),
                            ));
                            let _ = completion.send(ShutdownResult::AlreadyStopped);
                            return;
                        }
                        ScanResult::Exited(output) => {
                            shared.invalidate_automation_epoch();
                            if !output.is_empty() {
                                send_output(&shared, output);
                            }
                            shared.set_lifecycle(SessionLifecycle::Exited(
                                SessionExit::with_exit_code(0),
                            ));
                            let _ = completion.send(ShutdownResult::AlreadyStopped);
                            return;
                        }
                    }
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                // A read timeout is the idle case, but the daemon may still be
                // refusing input, so keep the loop hot until it is all gone.
                if outbound.is_empty() {
                    continue;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {
                shared.set_lifecycle(SessionLifecycle::Disconnected(SessionError::new(
                    SessionErrorKind::Output,
                    "persistent-session daemon closed unexpectedly",
                )));
                let _ = completion.send(ShutdownResult::AlreadyStopped);
                return;
            }
            Err(error) => {
                fail_transport(&shared, SessionErrorKind::Output, error);
                let _ = completion.send(ShutdownResult::AlreadyStopped);
                return;
            }
        }
    }
}

fn finish_displaced(
    shared: &Shared,
    pending_events: &mut VecDeque<SessionEvent>,
    completion: &SyncSender<ShutdownResult>,
) {
    shared.invalidate_automation_epoch();
    while let Some(event) = pending_events.pop_front() {
        shared.send_event(event);
    }
    shared.set_lifecycle(SessionLifecycle::Disconnected(SessionError::new(
        SessionErrorKind::Output,
        DISPLACED_REASON,
    )));
    let _ = completion.send(ShutdownResult::AlreadyStopped);
}

/// Failure-only, bounded read of the retiring current stream. Healthy input /
/// output scheduling and recovery adoption never enter this path. A complete
/// STOLEN must follow all preceding valid events; no raw marker scan, write
/// retry, extra queue, or inference from EOF / BrokenPipe is permitted.
fn read_stolen_after_write_failure(
    stream: &mut dyn SessionStream,
    parser: &mut ServerFrameParser,
    events: &mut VecDeque<SessionEvent>,
    shared: &Shared,
) -> bool {
    let deadline = Instant::now() + POLL_INTERVAL;
    let mut remaining =
        (2 * (MAX_FRAME_BYTES + SERVER_FRAME_HEADER_BYTES)).saturating_sub(parser.bytes.len());
    let mut buffer = [0u8; 4096];
    loop {
        if shared.cancelled.load(Ordering::Acquire) || Instant::now() >= deadline {
            return false;
        }
        match parser.next_event() {
            Ok(Some(ServerFrameEvent::Stolen)) => return true,
            Ok(Some(ServerFrameEvent::Exited)) | Err(_) => return false,
            Ok(Some(event)) => {
                if events.len() >= DEFAULT_EVENT_QUEUE_CAPACITY {
                    return false;
                }
                events.push_back(match event {
                    ServerFrameEvent::Output(output) => count_output(shared, output),
                    ServerFrameEvent::RecoverySync(payload) => SessionEvent::RecoverySync(payload),
                    ServerFrameEvent::ResizeApplied(size) => SessionEvent::ResizeApplied(size),
                    ServerFrameEvent::Stolen | ServerFrameEvent::Exited => unreachable!(),
                });
            }
            Ok(None) => {
                if remaining == 0 {
                    return false;
                }
                let maximum = remaining.min(buffer.len());
                // Native Unix sockets and Windows pipes already have the
                // POLL_INTERVAL read timeout. At most that single read can
                // overrun this absolute drain deadline; it is never restarted.
                match stream.read(&mut buffer[..maximum]) {
                    Ok(0) => return false,
                    Ok(count) => {
                        remaining -= count;
                        if parser.push(&buffer[..count]).is_err() {
                            return false;
                        }
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => return false,
                }
            }
        }
    }
}

fn fail_transport(shared: &Shared, kind: SessionErrorKind, error: io::Error) {
    shared.invalidate_automation_epoch();
    let error = SessionError::new(
        kind,
        format!("persistent-session transport failed: {error}"),
    );
    shared.record_error(error.clone());
    shared.set_lifecycle(SessionLifecycle::Disconnected(error));
}

fn send_output(shared: &Shared, output: Vec<u8>) {
    shared
        .metrics
        .lock()
        .expect("persistent session metrics lock is not poisoned")
        .output_bytes += output.len() as u64;
    shared.send_event(SessionEvent::Output(output));
}

/// Accounts for output the worker is about to hand the application, returning
/// the event to deliver.
///
/// Counting here rather than at delivery keeps the metric honest about what
/// the daemon actually sent us even while the application is behind and the
/// event is still queued.
fn count_output(shared: &Shared, output: Vec<u8>) -> SessionEvent {
    shared
        .metrics
        .lock()
        .expect("persistent session metrics lock is not poisoned")
        .output_bytes += output.len() as u64;
    SessionEvent::Output(output)
}

/// Environment variables the macOS launchd-environment correction
/// (`app/festerm/src/environment.rs::with_corrected_local_path`) is allowed
/// to backfill on a profile before it reaches a persistent session: `PATH`
/// plus the locale variables `LANG`, `LC_ALL`, and `LC_CTYPE`. These are the
/// only variables that correction ever adds, they carry no secrets, and
/// forwarding them through the `festerm-sessiond start` launch command
/// (whose own environment the daemon's spawned shell inherits) is what lets
/// a native persistent session render UTF-8 glyphs and resolve `PATH`
/// correctly when fesTerm itself was launched from Finder/Launchpad under
/// launchd. An explicit environment map containing any other key is
/// rejected below. Native host account HOME/USERPROFILE is also forwardable;
/// persistent sessions do not otherwise support arbitrary
/// per-profile environment overrides.
fn is_local_startup_variable(key: &std::ffi::OsStr) -> bool {
    #[cfg(unix)]
    const ALLOWED: [&str; 5] = ["PATH", "LANG", "LC_ALL", "LC_CTYPE", "HOME"];
    #[cfg(windows)]
    const ALLOWED: [&str; 5] = ["PATH", "LANG", "LC_ALL", "LC_CTYPE", "USERPROFILE"];
    ALLOWED
        .iter()
        .any(|name| key.to_string_lossy().eq_ignore_ascii_case(name))
}

fn run_local_start_command(
    command: &mut Command,
    daemon: &Path,
    root: &Path,
    name: &str,
) -> Result<(std::process::Output, u32), PersistentSessionError> {
    // Identical stdio/flags and blocking wait to Command::output, retaining only
    // the PID of the child we actually own. Ordinary local startup has no trusted
    // caller-issued generation: never infer one from inherited environment.
    let child = command.spawn().map_err(|error| {
        let diagnostics = StartupDiagnostics::boundary(StartupPhase::Spawn, Some(&error));
        PersistentSessionError::new(format!("could not start {}: {error}", daemon.display()))
            .with_startup_diagnostics(diagnostics)
    })?;
    let starter_pid = child.id();
    let output = child.wait_with_output().map_err(|error| {
        let diagnostics = StartupDiagnostics::boundary(StartupPhase::Wait, Some(&error))
            .for_attempt(root, name, starter_pid, None, None);
        PersistentSessionError::new(format!("could not start {}: {error}", daemon.display()))
            .with_startup_diagnostics(diagnostics)
    })?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        return Err(PersistentSessionError::new(format!(
            "session daemon could not start '{name}': {}",
            message.trim()
        ))
        .with_startup_diagnostics(
            StartupDiagnostics::boundary(StartupPhase::ChildExit, None).for_attempt(
                root,
                name,
                starter_pid,
                None,
                output.status.code(),
            ),
        ));
    }

    Ok((output, starter_pid))
}

fn connect_or_start(
    name: &str,
    profile: &LocalProfile,
    size: TerminalSize,
    scrollback_limit_bytes: usize,
    takeover: bool,
) -> Result<ConnectedSession, PersistentSessionError> {
    let root = runtime_root().map_err(|error| {
        error.with_startup_diagnostics(StartupDiagnostics::boundary(StartupPhase::Runtime, None))
    })?;
    let registry = load_registry_in(&root).map_err(|error| {
        error.with_startup_diagnostics(StartupDiagnostics::boundary(StartupPhase::Registry, None))
    })?;
    if let Some(declared) = registry.unreadable.get(name) {
        // Starting a replacement would overwrite a record this build cannot
        // read, so an unreadable name is a refusal rather than a fresh shell.
        return Err(unreadable_record_error(name, *declared));
    }
    if let Some(record) = registry.sessions.get(name) {
        ensure_protocol_compatible(record)?;
        if !takeover && record.name != name {
            return Err(PersistentSessionError::new(
                "The native session registry identity changed; no client was disconnected.",
            ));
        }
        if !takeover && process_alive(record.pid) {
            let mut connected = connect_unattached_record(record)?;
            connected.local_root = Some(root);
            return Ok(connected);
        }
        if takeover {
            if let Ok(mut stream) = connect_record(record) {
                stream.local_root = Some(root);
                return Ok(stream);
            }
        }
    }

    let daemon = daemon_executable().map_err(|error| {
        error.with_startup_diagnostics(StartupDiagnostics::boundary(StartupPhase::Helper, None))
    })?;
    let mut command = Command::new(&daemon);
    command
        .env("FESTERM_SESSIOND_RUNTIME_ROOT", &root)
        .arg("start")
        .arg("--name")
        .arg(name)
        .arg("--shell")
        .arg(profile.executable())
        .arg("--cols")
        .arg(size.columns().to_string())
        .arg("--rows")
        .arg(size.rows().to_string())
        .arg("--scrollback-limit-bytes")
        .arg(scrollback_limit_bytes.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    for argument in profile.arguments() {
        command.arg("--arg").arg(argument);
    }
    if let Some(directory) = profile.working_directory() {
        command.arg("--cwd").arg(directory);
    }
    match profile.environment() {
        EnvironmentPolicy::Inherit => {}
        EnvironmentPolicy::InheritWith(environment)
            if environment.keys().all(|key| is_local_startup_variable(key)) =>
        {
            command.envs(environment);
        }
        EnvironmentPolicy::Clear(_) | EnvironmentPolicy::InheritWith(_) => {
            return Err(PersistentSessionError::new(
                "persistent local sessions do not support explicit environment maps",
            ))
        }
    }
    let (output, starter_pid) = run_local_start_command(&mut command, &daemon, &root, name)?;

    let attach_diagnostics = StartupDiagnostics::boundary(StartupPhase::Attach, None).for_attempt(
        &root,
        name,
        starter_pid,
        None,
        output.status.code(),
    );
    let attach = || -> Result<ConnectedSession, PersistentSessionError> {
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut last_refusal = None;
        loop {
            if let Some(record) = load_registry_in(&root)?.sessions.get(name) {
                if !takeover && record.name != name {
                    return Err(PersistentSessionError::new(
                        "The native session registry identity changed; no client was disconnected.",
                    ));
                }
                let connection = if takeover {
                    connect_record(record)
                } else {
                    connect_unattached_record(record)
                };
                match connection {
                    Ok(mut stream) => {
                        stream.local_root = Some(root);
                        return Ok(stream);
                    }
                    Err(error) if !takeover => last_refusal = Some(error),
                    Err(_) => {}
                }
            }
            if Instant::now() >= deadline {
                if let Some(error) = last_refusal {
                    return Err(error);
                }
                return Err(PersistentSessionError::new(format!(
                    "timed out attaching to persistent session '{name}'"
                )));
            }
            thread::sleep(Duration::from_millis(25));
        }
    };
    attach().map_err(|error| error.with_startup_diagnostics(attach_diagnostics))
}
fn connect_unattached_record(
    record: &SessionRecord,
) -> Result<ConnectedSession, PersistentSessionError> {
    if record.attached || record.protocol_version < 3 {
        return Err(PersistentSessionError::new(
            "The native session is attached or uses an older daemon that cannot guarantee an unattached-only connection. No client was disconnected.",
        ));
    }
    connect_record_admitted(
        record,
        &AtomicBool::new(false),
        false,
        AttachKind::Local,
        MAX_RECOVERY_SNAPSHOT_BYTES as u32,
    )
}

fn connect_record(record: &SessionRecord) -> Result<ConnectedSession, PersistentSessionError> {
    connect_record_with_cancel(record, &AtomicBool::new(false))
}

fn connect_record_with_cancel(
    record: &SessionRecord,
    cancelled: &AtomicBool,
) -> Result<ConnectedSession, PersistentSessionError> {
    connect_record_admitted(
        record,
        cancelled,
        true,
        AttachKind::Local,
        MAX_RECOVERY_SNAPSHOT_BYTES as u32,
    )
}

fn connect_record_admitted(
    record: &SessionRecord,
    cancelled: &AtomicBool,
    takeover: bool,
    kind: AttachKind,
    maximum_recovery_bytes: u32,
) -> Result<ConnectedSession, PersistentSessionError> {
    connect_record_admitted_ticket(
        record,
        cancelled,
        takeover,
        kind,
        maximum_recovery_bytes,
        None,
    )
}

fn connect_record_admitted_ticket(
    record: &SessionRecord,
    cancelled: &AtomicBool,
    takeover: bool,
    kind: AttachKind,
    maximum_recovery_bytes: u32,
    ticket: Option<&festerm_host_protocol::OperationId>,
) -> Result<ConnectedSession, PersistentSessionError> {
    if cancelled.load(Ordering::Acquire) {
        return Err(PersistentSessionError::new("session connection cancelled"));
    }
    ensure_protocol_compatible(record)
        .map_err(|error| error.at_native_boundary(NativeConnectionBoundary::Protocol, None))?;
    let _pid = record.pid;
    #[cfg(unix)]
    {
        let connect = || -> io::Result<UnixStream> {
            let socket = socket2::Socket::new(socket2::Domain::UNIX, socket2::Type::STREAM, None)?;
            socket.connect_timeout(
                &socket2::SockAddr::unix(&record.socket)?,
                Duration::from_secs(2),
            )?;
            Ok(socket.into())
        };
        let mut stream = connect().map_err(|error| {
            PersistentSessionError::new(format!("could not connect to session daemon: {error}"))
                .at_native_boundary(NativeConnectionBoundary::Connect, Some(&error))
        })?;
        stream
            .set_read_timeout(Some(POLL_INTERVAL))
            .map_err(|error| {
                PersistentSessionError::new(error.to_string())
                    .at_native_boundary(NativeConnectionBoundary::StreamOptions, Some(&error))
            })?;
        stream
            .set_write_timeout(Some(WRITE_TIMEOUT))
            .map_err(|error| {
                PersistentSessionError::new(error.to_string())
                    .at_native_boundary(NativeConnectionBoundary::StreamOptions, Some(&error))
            })?;
        admit_record_ticket(
            &mut stream,
            record,
            takeover,
            kind,
            maximum_recovery_bytes,
            ticket,
        )?;
        Ok(ConnectedSession {
            stream: Box::new(stream),
            protocol_version: record.protocol_version,
            snapshot_schema_version: record.snapshot_schema_version,
            identity: Some(NativeSessionIdentity::from_record(record)),
            local_root: None,
        })
    }

    #[cfg(windows)]
    {
        let mut stream = festerm_windows_security::named_pipe::Pipe::connect(
            &record.socket,
            CONNECT_TIMEOUT,
            cancelled,
        )
        .map_err(|error| {
            PersistentSessionError::new(format!("could not connect to session daemon: {error}"))
                .at_native_boundary(NativeConnectionBoundary::Connect, Some(&error))
        })?;
        stream.set_read_timeout(POLL_INTERVAL);
        stream.set_write_timeout(WRITE_TIMEOUT);
        admit_record_ticket(
            &mut stream,
            record,
            takeover,
            kind,
            maximum_recovery_bytes,
            ticket,
        )?;
        Ok(ConnectedSession {
            stream: Box::new(stream),
            protocol_version: record.protocol_version,
            snapshot_schema_version: record.snapshot_schema_version,
            identity: Some(NativeSessionIdentity::from_record(record)),
            local_root: None,
        })
    }
}

/// Fixed-size local protocol-3 admission. The daemon checks this before
/// replacing any client; earlier protocol daemons never receive this message.
pub const ADMISSION_BYTES: usize = 29;

pub fn encode_admission(
    pid: u32,
    generation: u128,
    takeover: bool,
    maximum_recovery_bytes: u32,
) -> [u8; ADMISSION_BYTES] {
    let mut bytes = [0; ADMISSION_BYTES];
    bytes[..4].copy_from_slice(b"FSA3");
    bytes[4] = u8::from(takeover);
    bytes[5..9].copy_from_slice(&pid.to_be_bytes());
    bytes[9..25].copy_from_slice(&generation.to_be_bytes());
    bytes[25..].copy_from_slice(&maximum_recovery_bytes.to_be_bytes());
    bytes
}

/// Kind-aware admission, advertised by `attach_kinds`: same layout, but the magic is `FSA4` and byte 4 holds
/// the takeover flag in bit 0 and the [`AttachKind`] code in bit 1.
pub fn encode_admission_for(
    pid: u32,
    generation: u128,
    takeover: bool,
    kind: AttachKind,
    maximum_recovery_bytes: u32,
) -> [u8; ADMISSION_BYTES] {
    let mut bytes = encode_admission(pid, generation, takeover, maximum_recovery_bytes);
    bytes[..4].copy_from_slice(b"FSA4");
    bytes[4] = u8::from(takeover) | (kind.code() << 1);
    bytes
}

/// Splits a request into its takeover flag and attach kind, or `None` for any
/// byte combination neither protocol defines. Protocol 3 clients are `Local`.
pub fn decode_admission_header(request: &[u8; ADMISSION_BYTES]) -> Option<(bool, AttachKind)> {
    match (&request[..4], request[4]) {
        (b"FSA3", flag @ 0..=1) => Some((flag == 1, AttachKind::Local)),
        (b"FSA4", flags @ 0..=3) => Some((flags & 1 == 1, AttachKind::from_code(flags >> 1)?)),
        _ => None,
    }
}

fn admit_record_ticket(
    stream: &mut (impl Read + Write),
    record: &SessionRecord,
    takeover: bool,
    kind: AttachKind,
    maximum_recovery_bytes: u32,
    ticket: Option<&festerm_host_protocol::OperationId>,
) -> Result<(), PersistentSessionError> {
    if record.protocol_version < 3 {
        return Ok(());
    }
    let mut request = if record.attach_kinds {
        encode_admission_for(
            record.pid,
            record.created_at_unix_ms,
            takeover,
            kind,
            maximum_recovery_bytes,
        )
    } else {
        encode_admission(
            record.pid,
            record.created_at_unix_ms,
            takeover,
            maximum_recovery_bytes,
        )
    };
    if ticket.is_some() {
        request[3] = b'5';
    }
    stream.write_all(&request).map_err(|error| {
        PersistentSessionError::new("daemon admission write failed")
            .at_native_boundary(NativeConnectionBoundary::AdmissionWrite, Some(&error))
    })?;
    if let Some(ticket) = ticket {
        stream
            .write_all(ticket.as_str().as_bytes())
            .map_err(|error| {
                PersistentSessionError::new("host lease ticket write failed")
                    .at_native_boundary(NativeConnectionBoundary::TicketWrite, Some(&error))
            })?;
    }
    let mut reply = [0];
    let deadline = Instant::now() + Duration::from_secs(3);
    read_protocol_bytes(stream, &mut reply, &mut || {
        (Instant::now() >= deadline)
            .then(|| io::Error::new(io::ErrorKind::TimedOut, "admission timed out"))
    })
    .map_err(|error| {
        PersistentSessionError::new("daemon admission unavailable")
            .at_native_boundary(NativeConnectionBoundary::AdmissionRead, Some(&error))
    })?;
    if reply != [1] {
        return Err(
            PersistentSessionError::new("daemon refused occupied or changed generation")
                .at_native_boundary(NativeConnectionBoundary::AdmissionRefused, None),
        );
    }
    Ok(())
}
fn ensure_protocol_compatible(record: &SessionRecord) -> Result<(), PersistentSessionError> {
    if !protocol_is_supported(record.protocol_version) {
        return Err(PersistentSessionError::new(format!(
            "session '{}' uses persistent-session protocol {}, but this fesTerm supports protocol {}; \
             keep using a compatible fesTerm version or terminate that session before replacing it",
            record.name, record.protocol_version, PROTOCOL_VERSION
        )));
    }
    if record.protocol_version >= 2 && !snapshot_schema_is_supported(record.snapshot_schema_version)
    {
        return Err(PersistentSessionError::new(format!(
            "session '{}' uses recovery snapshot schema {}, but this fesTerm supports schemas 2, 3 and {}; \
             keep using a compatible fesTerm version or terminate that session before replacing it",
            record.name, record.snapshot_schema_version, RECOVERY_SNAPSHOT_SCHEMA_VERSION
        )));
    }
    Ok(())
}

/// Returns whether this client can attach to a daemon protocol epoch.
pub const fn protocol_is_supported(version: u16) -> bool {
    version >= MIN_SUPPORTED_PROTOCOL_VERSION && version <= PROTOCOL_VERSION
}

/// Schemas 2–4 retain their original framing; new helpers emit schema 5.
pub const fn snapshot_schema_is_supported(version: u16) -> bool {
    matches!(
        version,
        2 | 3 | TAGGED_RECOVERY_SNAPSHOT_SCHEMA_VERSION | RECOVERY_SNAPSHOT_SCHEMA_VERSION
    )
}

const fn recovery_snapshot_required(protocol_version: u16, snapshot_schema_version: u16) -> bool {
    protocol_version >= 2 && snapshot_schema_is_supported(snapshot_schema_version)
}

fn bincode_options() -> impl Options {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(MAX_RECOVERY_SNAPSHOT_BYTES as u64)
        .reject_trailing_bytes()
}

fn unreadable_record_error(name: &str, declared: Option<u16>) -> PersistentSessionError {
    match declared {
        Some(version) => PersistentSessionError::new(format!(
            "session '{name}' was registered by persistent-session protocol {version}, but this \
             fesTerm supports protocol {PROTOCOL_VERSION}; keep using a compatible fesTerm \
             version or terminate that session before replacing it"
        )),
        None => PersistentSessionError::new(format!(
            "session '{name}' has a registry record this fesTerm cannot read; keep using the \
             fesTerm version that created it or terminate that session before replacing it"
        )),
    }
}

fn daemon_executable() -> Result<PathBuf, PersistentSessionError> {
    daemon_executable_for_root(None)
}

fn daemon_executable_for_root(
    explicit_root: Option<&std::path::Path>,
) -> Result<PathBuf, PersistentSessionError> {
    let current = std::env::current_exe().map_err(|error| {
        PersistentSessionError::new(format!("could not locate fesTerm executable: {error}"))
    })?;
    let directory = current.parent().ok_or_else(|| {
        PersistentSessionError::new("fesTerm executable has no containing directory")
    })?;
    #[cfg(windows)]
    let packaged = resolve_windows_packaged_daemon(directory);
    #[cfg(not(windows))]
    let packaged = directory.join("festerm-sessiond");
    if !packaged.is_file() {
        return Err(PersistentSessionError::new(format!(
            "persistent-session helper is not installed beside fesTerm: {}",
            packaged.display()
        )));
    }

    #[cfg(windows)]
    {
        let root = explicit_root
            .map(Path::to_path_buf)
            .map(Ok)
            .unwrap_or_else(runtime_root)?;
        let staged = stage_windows_daemon(&packaged, &root)?;
        if explicit_root.is_none() {
            prune_packaged_windows_daemons(directory, &packaged, &root)?;
        }
        Ok(staged)
    }
    #[cfg(not(windows))]
    {
        let _ = explicit_root;
        Ok(packaged)
    }
}

/// Removes superseded Windows package helper sources when no legacy daemon
/// still owns the stable executable.
///
/// Development and non-Windows builds have no versioned package source and
/// therefore have nothing to clean.
pub fn cleanup_superseded_package_helpers() -> Result<(), PersistentSessionError> {
    #[cfg(windows)]
    {
        let executable = std::env::current_exe().map_err(|error| {
            PersistentSessionError::new(format!("could not locate fesTerm executable: {error}"))
        })?;
        let directory = executable.parent().ok_or_else(|| {
            PersistentSessionError::new("fesTerm executable has no containing directory")
        })?;
        let current = directory.join(windows_packaged_daemon_name());
        if current.is_file() {
            prune_packaged_windows_daemons(directory, &current, &runtime_root()?)?;
        }
    }
    Ok(())
}

#[cfg(any(windows, test))]
fn windows_packaged_daemon_name() -> String {
    format!("festerm-sessiond-{}.exe", env!("CARGO_PKG_VERSION"))
}

#[cfg(any(windows, test))]
fn resolve_windows_packaged_daemon(directory: &Path) -> PathBuf {
    let versioned = directory.join(windows_packaged_daemon_name());
    if versioned.is_file() {
        versioned
    } else {
        directory.join("festerm-sessiond.exe")
    }
}

#[cfg(any(windows, test))]
/// Copies the packaged Windows helper to its immutable per-release runtime path.
///
/// Long-lived daemons execute this copy so an installer can replace the
/// package-owned source executable while compatible sessions remain alive.
///
/// The copy is a *directory* rather than a bare executable because the helper
/// needs more than its own image. ADR-0011 resolves the ConPTY sidecar at the
/// fixed path `runtime\conpty` relative to the canonical executable, so a
/// helper staged on its own finds no sidecar and silently falls back to the
/// inbox ConPTY - losing the resize fix that ADR-0011 exists for. Pointing the
/// helper back at the installed sidecar instead would keep `conpty.dll` mapped
/// out of the install directory for the lifetime of the daemon, which is
/// exactly the upgrade conflict this staging was introduced to avoid. Each
/// generation therefore gets its own complete, self-contained copy.
pub fn stage_windows_daemon(
    packaged: &Path,
    runtime_root: &Path,
) -> Result<PathBuf, PersistentSessionError> {
    // GUI staging precedes the starter. Recursive helper creation must not
    // materialize the runtime with inherited, unprotected Windows permissions.
    // Existing unsafe roots are refused, never repaired.
    #[cfg(windows)]
    let _runtime = prepare_native_runtime(runtime_root)?;
    let helpers = runtime_root.join("helpers");
    let identity = windows_helper_identity();
    let generation = helpers.join(helper_generation_directory(&identity));
    fs::create_dir_all(&generation).map_err(|error| {
        PersistentSessionError::new(format!(
            "could not create persistent-session helper directory '{}': {error}",
            generation.display()
        ))
    })?;
    let staged = generation.join(&identity);
    if staged.is_file() && files_match(packaged, &staged)? {
        stage_conpty_sidecar(packaged, &generation)?;
        prune_windows_daemons(&helpers, &identity)?;
        return Ok(staged);
    }
    if staged.is_file() {
        // A rebuild or a re-signed package can change the bytes without
        // changing the release identity. Replacing the copy is safe whenever
        // no live generation is still executing it; when one is, its image is
        // both locked and still needed, so refuse with actionable guidance.
        if helper_identity_is_live(runtime_root, &identity)? {
            return Err(PersistentSessionError::new(format!(
                "persistent-session helper '{}' differs from the packaged {} build and a live \
                 session is still running it; terminate sessions using that build before \
                 starting a new one",
                staged.display(),
                env!("CARGO_PKG_VERSION")
            )));
        }
    }

    let temporary = generation.join(format!(".{identity}.{}.tmp", std::process::id()));
    match fs::copy(packaged, &temporary) {
        Ok(_) => {}
        Err(error) => {
            return Err(PersistentSessionError::new(format!(
                "could not stage persistent-session helper '{}': {error}",
                staged.display()
            )))
        }
    }
    if let Err(error) = fs::rename(&temporary, &staged) {
        let _ = fs::remove_file(&temporary);
        if !(staged.is_file() && files_match(packaged, &staged)?) {
            return Err(PersistentSessionError::new(format!(
                "could not publish persistent-session helper '{}': {error}",
                staged.display()
            )));
        }
    }
    stage_conpty_sidecar(packaged, &generation)?;
    prune_windows_daemons(&helpers, &identity)?;
    Ok(staged)
}

#[cfg(any(windows, test))]
fn windows_helper_identity() -> String {
    format!(
        "festerm-sessiond-{}-{}.exe",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH
    )
}

/// The per-generation directory name for a helper identity.
///
/// The identity itself is unchanged and is still what the registry records, so
/// a daemon from a release that staged its helper as a bare file stays
/// recognisable - and therefore stays retained while it is alive.
#[cfg(any(windows, test))]
fn helper_generation_directory(identity: &str) -> &str {
    identity.strip_suffix(".exe").unwrap_or(identity)
}

/// Copies the verified ConPTY sidecar next to a staged helper.
///
/// The source is the directory holding the executable being staged: the
/// install directory when fesTerm stages the packaged helper, and the
/// generation directory itself when the staged helper re-stages on startup,
/// which makes the second call a no-op.
///
/// A missing source sidecar is not an error - an installation may legitimately
/// have none, and the helper then uses the inbox ConPTY exactly as fesTerm
/// does. A sidecar that exists but cannot be copied *is* an error: silently
/// downgrading a durable session to a different ConPTY implementation than the
/// one fesTerm itself selected is precisely the failure this staging prevents.
#[cfg(any(windows, test))]
fn stage_conpty_sidecar(packaged: &Path, generation: &Path) -> Result<(), PersistentSessionError> {
    let Some(source_root) = packaged.parent() else {
        return Ok(());
    };
    if source_root == generation {
        return Ok(());
    }

    for relative in festerm_windows_runtime::bundled_runtime_relative_paths() {
        let source = source_root.join(&relative);
        let destination = generation.join(&relative);
        if !source.is_file() {
            // An incomplete sidecar is the same as none: ADR-0011 requires the
            // matched pair, and the loader rejects a partial one anyway.
            return Ok(());
        }
        if destination.is_file() && files_match(&source, &destination)? {
            continue;
        }
        let parent = destination
            .parent()
            .expect("sidecar destination has a parent directory");
        fs::create_dir_all(parent).map_err(|error| {
            PersistentSessionError::new(format!(
                "could not create ConPTY sidecar directory '{}': {error}",
                parent.display()
            ))
        })?;
        let temporary = parent.join(format!(
            ".{}.{}.tmp",
            relative
                .file_name()
                .expect("sidecar path has a file name")
                .to_string_lossy(),
            std::process::id()
        ));
        fs::copy(&source, &temporary).map_err(|error| {
            PersistentSessionError::new(format!(
                "could not stage the ConPTY sidecar file '{}': {error}",
                destination.display()
            ))
        })?;
        if let Err(error) = fs::rename(&temporary, &destination) {
            let _ = fs::remove_file(&temporary);
            // A concurrent start may have published the same bytes first,
            // which is the one way this can fail harmlessly.
            if !(destination.is_file() && files_match(&source, &destination)?) {
                return Err(PersistentSessionError::new(format!(
                    "could not publish the ConPTY sidecar file '{}': {error}",
                    destination.display()
                )));
            }
        }
    }

    // The bytes were verified when fesTerm loaded them; this confirms the copy
    // that the daemon will actually load, rather than trusting that `copy`
    // returning success means the destination is intact.
    #[cfg(windows)]
    if festerm_windows_runtime::bundled_runtime_is_verified_in(source_root)
        && !festerm_windows_runtime::bundled_runtime_is_verified_in(generation)
    {
        return Err(PersistentSessionError::new(format!(
            "the ConPTY sidecar staged in '{}' does not match the pinned hashes; refusing to \
             start a durable session on a different ConPTY runtime than fesTerm selected",
            generation.display()
        )));
    }

    Ok(())
}

#[cfg(any(windows, test))]
fn files_match(left: &Path, right: &Path) -> Result<bool, PersistentSessionError> {
    let left_metadata = fs::metadata(left).map_err(|error| {
        PersistentSessionError::new(format!("could not inspect '{}': {error}", left.display()))
    })?;
    let right_metadata = fs::metadata(right).map_err(|error| {
        PersistentSessionError::new(format!("could not inspect '{}': {error}", right.display()))
    })?;
    if left_metadata.len() != right_metadata.len() {
        return Ok(false);
    }
    let mut left =
        File::open(left).map_err(|error| PersistentSessionError::new(error.to_string()))?;
    let mut right =
        File::open(right).map_err(|error| PersistentSessionError::new(error.to_string()))?;
    let mut left_buffer = [0_u8; 64 * 1024];
    let mut right_buffer = [0_u8; 64 * 1024];
    loop {
        // `read` may legally return a short chunk for reasons unrelated to
        // content, so each side is filled before the contents are compared.
        let left_read = fill(&mut left, &mut left_buffer)?;
        let right_read = fill(&mut right, &mut right_buffer)?;
        if left_read != right_read || left_buffer[..left_read] != right_buffer[..right_read] {
            return Ok(false);
        }
        if left_read == 0 {
            return Ok(true);
        }
    }
}

#[cfg(any(windows, test))]
fn fill(file: &mut File, buffer: &mut [u8]) -> Result<usize, PersistentSessionError> {
    let mut filled = 0;
    while filled < buffer.len() {
        let read = file
            .read(&mut buffer[filled..])
            .map_err(|error| PersistentSessionError::new(error.to_string()))?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    Ok(filled)
}

/// Returns whether a live registry generation still executes a helper copy.
#[cfg(any(windows, test))]
fn helper_identity_is_live(
    runtime_root: &Path,
    identity: &str,
) -> Result<bool, PersistentSessionError> {
    for record in load_registry_in(runtime_root)?.sessions.values() {
        let matches = record
            .helper_identity
            .as_deref()
            .is_some_and(|recorded| recorded.eq_ignore_ascii_case(identity));
        if matches && record_is_live(runtime_root, record)? {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(any(windows, test))]
fn prune_windows_daemons(
    helpers: &Path,
    current_identity: &str,
) -> Result<(), PersistentSessionError> {
    let registry = load_registry_in(helpers.parent().ok_or_else(|| {
        PersistentSessionError::new("persistent-session helper directory has no runtime root")
    })?)?;
    let root = helpers.parent().expect("helper directory parent checked");
    let mut retained = std::collections::BTreeSet::new();
    for record in registry.sessions.values() {
        if record_is_live(root, record)? {
            if let Some(identity) = record.helper_identity.as_deref() {
                retained.insert(identity.to_ascii_lowercase());
            }
        }
    }
    for entry in
        fs::read_dir(helpers).map_err(|error| PersistentSessionError::new(error.to_string()))?
    {
        let entry = entry.map_err(|error| PersistentSessionError::new(error.to_string()))?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("festerm-sessiond-") {
            continue;
        }
        // A generation directory is named for its identity without the
        // extension; releases before the sidecar was staged alongside the
        // helper left bare executables here instead.
        let is_generation_directory = entry.path().is_dir();
        let identity = if is_generation_directory {
            format!("{name}.exe")
        } else if name.ends_with(".exe") {
            name.to_string()
        } else {
            continue;
        };
        // Windows compares file names case-insensitively, so retention must
        // too or a live generation's image becomes a deletion candidate.
        if identity.eq_ignore_ascii_case(current_identity)
            || retained.contains(&identity.to_ascii_lowercase())
        {
            continue;
        }
        let removed = if is_generation_directory {
            fs::remove_dir_all(entry.path())
        } else {
            fs::remove_file(entry.path())
        };
        match removed {
            Ok(()) => {}
            // A start helper may be executing before its daemon publishes the
            // registry record. Preserve that locked image and retry pruning
            // on the next launch rather than making the concurrent start fail.
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                tracing::debug!(
                    helper = %entry.path().display(),
                    "leaving a locked persistent-session helper for a later launch"
                );
            }
            Err(error) => {
                return Err(PersistentSessionError::new(format!(
                    "could not remove stale persistent-session helper '{}': {error}",
                    entry.path().display()
                )))
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn prune_packaged_windows_daemons(
    directory: &Path,
    current: &Path,
    runtime_root: &Path,
) -> Result<(), PersistentSessionError> {
    let registry = load_registry_in(runtime_root)?;
    let mut live_legacy_daemon = false;
    for record in registry.sessions.values() {
        let legacy = record
            .helper_identity
            .as_deref()
            .is_none_or(|identity| identity.eq_ignore_ascii_case("festerm-sessiond.exe"));
        if legacy && record_is_live(runtime_root, record)? {
            live_legacy_daemon = true;
            break;
        }
    }

    for entry in
        fs::read_dir(directory).map_err(|error| PersistentSessionError::new(error.to_string()))?
    {
        let entry = entry.map_err(|error| PersistentSessionError::new(error.to_string()))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|error| PersistentSessionError::new(error.to_string()))?;
        if path == current || !file_type.is_file() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let legacy = name.eq_ignore_ascii_case("festerm-sessiond.exe");
        let versioned = name.starts_with("festerm-sessiond-") && name.ends_with(".exe");
        if !versioned && !legacy {
            continue;
        }
        if legacy && live_legacy_daemon {
            continue;
        }
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            // A process can appear between the registry snapshot and deletion.
            // A reboot or later launch releases/retries this obsolete image.
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                tracing::debug!(
                    helper = %path.display(),
                    "leaving a locked superseded package helper for a later launch"
                );
            }
            Err(error) => {
                return Err(PersistentSessionError::new(format!(
                    "could not remove superseded packaged session helper '{}': {error}",
                    path.display()
                )))
            }
        }
    }
    Ok(())
}

fn load_registry_in(root: &std::path::Path) -> Result<SessionRegistry, PersistentSessionError> {
    load_registry_in_with_cancel(root, &AtomicBool::new(false))
}

fn load_registry_in_with_cancel(
    root: &std::path::Path,
    cancelled: &AtomicBool,
) -> Result<SessionRegistry, PersistentSessionError> {
    let bytes = load_registry_bytes_in_with_cancel(root, cancelled, MAX_REGISTRY_SERIALIZED_BYTES)?;
    match bytes {
        Some(bytes) => serde_json::from_slice(&bytes).map_err(registry_parse_error),
        None => Ok(SessionRegistry::default()),
    }
}

fn load_registry_bytes_in_with_cancel(
    root: &std::path::Path,
    cancelled: &AtomicBool,
    max_bytes: usize,
) -> Result<Option<Vec<u8>>, PersistentSessionError> {
    if cancelled.load(Ordering::Acquire) {
        return Err(PersistentSessionError::new("session connection cancelled"));
    }
    let lock_path = root.join("registry.lock");
    let registry_path = root.join("registry.json");
    let lock = match OpenOptions::new().read(true).open(&lock_path) {
        Ok(lock) => private_storage::UnlockOnDrop(lock),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return read_registry_bytes(&registry_path, max_bytes)
        }
        Err(error) => return Err(PersistentSessionError::new(error.to_string())),
    };
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err(PersistentSessionError::new("session connection cancelled"));
        }
        match FileExt::try_lock_shared(&*lock) {
            Ok(()) => break,
            Err(error) if lock_is_contended(&error) && Instant::now() < deadline => {
                thread::sleep(POLL_INTERVAL);
            }
            Err(error) => {
                return Err(PersistentSessionError::new(format!(
                    "session registry unavailable (lock deadline 500 ms): {error}"
                )))
            }
        }
    }
    let registry = read_registry_bytes(&registry_path, max_bytes);
    FileExt::unlock(&*lock).map_err(|error| PersistentSessionError::new(error.to_string()))?;
    registry
}

fn read_registry_bytes(
    path: &Path,
    max_bytes: usize,
) -> Result<Option<Vec<u8>>, PersistentSessionError> {
    let bytes = std::fs::File::open(path).and_then(|file| {
        let mut bytes = Vec::new();
        file.take(max_bytes as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > max_bytes {
            return Err(io::Error::other(format!(
                "session registry exceeds {} bytes",
                max_bytes
            )));
        }
        Ok(bytes)
    });
    match bytes {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(PersistentSessionError::new(error.to_string())),
    }
}

pub fn runtime_root() -> Result<PathBuf, PersistentSessionError> {
    // Per-child override used by isolated providers and fixture-owned helpers.
    if let Some(root) = std::env::var_os("FESTERM_SESSIOND_RUNTIME_ROOT") {
        let root = PathBuf::from(root);
        if !root.is_absolute() {
            return Err(PersistentSessionError::new("invalid native runtime root"));
        }
        return Ok(root);
    }
    #[cfg(unix)]
    {
        if let Some(root) = std::env::var_os("XDG_STATE_HOME") {
            return Ok(PathBuf::from(root).join("festerm").join("sessiond"));
        }
        if let Some(home) = std::env::var_os("HOME") {
            return Ok(PathBuf::from(home)
                .join(".local")
                .join("state")
                .join("festerm")
                .join("sessiond"));
        }
        Err(PersistentSessionError::new(
            "neither XDG_STATE_HOME nor HOME is set; refusing an unscoped runtime directory",
        ))
    }

    #[cfg(windows)]
    {
        if let Some(root) = std::env::var_os("LOCALAPPDATA") {
            Ok(PathBuf::from(root).join("fesTerm").join("sessiond"))
        } else if let Some(root) = std::env::var_os("USERPROFILE") {
            Ok(PathBuf::from(root)
                .join("AppData")
                .join("Local")
                .join("fesTerm")
                .join("sessiond"))
        } else {
            Err(PersistentSessionError::new(
                "neither LOCALAPPDATA nor USERPROFILE is set; refusing an unscoped runtime directory",
            ))
        }
    }
}

pub fn encode_recovery_snapshot(terminal: &Terminal) -> Result<Vec<u8>, PersistentSessionError> {
    encode_recovery_snapshot_with_limit(terminal, MAX_RECOVERY_SNAPSHOT_BYTES)
}

fn recovery_sizing_category(error: &bincode::ErrorKind) -> lifecycle::RecoveryFailureCategory {
    match error {
        bincode::ErrorKind::SizeLimit => lifecycle::RecoveryFailureCategory::Budget,
        _ => lifecycle::RecoveryFailureCategory::Serialization,
    }
}

fn recovery_allocation_error(error: std::collections::TryReserveError) -> PersistentSessionError {
    PersistentSessionError::new(format!(
        "could not allocate terminal recovery snapshot: {error}"
    ))
    .at_recovery_boundary(lifecycle::RecoveryFailureCategory::Allocation)
}

pub fn encode_recovery_snapshot_with_limit(
    terminal: &Terminal,
    maximum: usize,
) -> Result<Vec<u8>, PersistentSessionError> {
    use lifecycle::RecoveryFailureCategory as Category;
    if maximum < MAX_RECOVERY_SNAPSHOT_BYTES {
        if terminal.scrollback_stats().charged_bytes() > maximum {
            return Err(PersistentSessionError::new(
                "retained history exceeds recovery request budget",
            )
            .at_recovery_boundary(Category::Budget));
        }
        // Check the borrowed state before cloning potentially large history.
        // Ephemeral input/reply queues disappear in recovery_clone below.
        let preflight = maximum.saturating_add(2 * festerm_core::TRANSPORT_QUEUE_HIGH_WATERMARK);
        let encoded_size = bincode_options()
            .with_limit(preflight as u64)
            .serialized_size(terminal)
            .map_err(|error| {
                PersistentSessionError::new("terminal exceeds recovery request budget")
                    .at_recovery_boundary(recovery_sizing_category(&error))
            })?;
        if encoded_size > preflight as u64 {
            return Err(
                PersistentSessionError::new("terminal exceeds recovery request budget")
                    .at_recovery_boundary(Category::Budget),
            );
        }
    }
    let snapshot = terminal.recovery_clone();
    snapshot.validate_recovery_snapshot().map_err(|error| {
        PersistentSessionError::new(error.to_string()).at_recovery_boundary(Category::Validation)
    })?;
    let payload_len = bincode_options()
        .with_limit(maximum as u64)
        .serialized_size(&snapshot)
        .map_err(|error| {
            PersistentSessionError::new(format!(
                "could not size terminal recovery snapshot: {error}"
            ))
            .at_recovery_boundary(recovery_sizing_category(&error))
        })?;
    let terminal_len = usize::try_from(payload_len).map_err(|_| {
        PersistentSessionError::new("terminal recovery snapshot length overflows usize")
            .at_recovery_boundary(Category::Length)
    })?;
    let payload_len = terminal_len.checked_add(1).ok_or_else(|| {
        PersistentSessionError::new("terminal recovery snapshot length overflows usize")
            .at_recovery_boundary(Category::Length)
    })?;
    if payload_len > maximum {
        return Err(PersistentSessionError::new(format!(
            "terminal recovery snapshot exceeds the {}-byte protocol limit",
            maximum
        ))
        .at_recovery_boundary(Category::Budget));
    }
    let encoded_len = RECOVERY_HEADER_BYTES
        .checked_add(payload_len)
        .ok_or_else(|| {
            PersistentSessionError::new("terminal recovery prelude length overflows usize")
                .at_recovery_boundary(Category::Length)
        })?;
    let mut encoded = RecoveryWireBuffer::zeroed(encoded_len).map_err(recovery_allocation_error)?;
    encoded.bytes[..RECOVERY_MAGIC.len()].copy_from_slice(RECOVERY_MAGIC);
    encoded.bytes[RECOVERY_MAGIC.len()..RECOVERY_HEADER_BYTES]
        .copy_from_slice(&(payload_len as u64).to_be_bytes());
    encoded.bytes[RECOVERY_HEADER_BYTES] = snapshot.semantics().wire_id();
    let mut destination = io::Cursor::new(&mut encoded.bytes[RECOVERY_HEADER_BYTES + 1..]);
    // The sized slice enforces the wire bound without a third sizing traversal.
    bincode_options()
        .with_no_limit()
        .serialize_into(&mut destination, &snapshot)
        .map_err(|error| {
            PersistentSessionError::new(format!(
                "could not serialize terminal recovery snapshot: {error}"
            ))
            .at_recovery_boundary(Category::Serialization)
        })?;
    if destination.position() != terminal_len as u64 {
        return Err(PersistentSessionError::new(
            "terminal recovery snapshot serialized length changed",
        )
        .at_recovery_boundary(Category::Length));
    }
    Ok(encoded.into_vec())
}

pub fn encode_recovery_sync_command(
    command: &RecoverySyncCommand,
) -> Result<Vec<u8>, PersistentSessionError> {
    let payload = bincode::serialize(command).map_err(|error| {
        PersistentSessionError::new(format!(
            "could not serialize terminal recovery sync command: {error}"
        ))
    })?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(PersistentSessionError::new(format!(
            "terminal recovery sync command exceeds the {}-byte protocol limit",
            MAX_FRAME_BYTES
        )));
    }
    Ok(payload)
}

pub fn decode_recovery_sync_command(
    payload: &[u8],
) -> Result<RecoverySyncCommand, PersistentSessionError> {
    bincode::deserialize(payload).map_err(|error| {
        PersistentSessionError::new(format!(
            "persistent-session recovery-sync payload is invalid: {error}"
        ))
    })
}

/// Serializes one protocol frame into a single buffer.
///
/// Frames are built whole rather than written field by field so a write that
/// only partially completes can be resumed from an offset. Writing the header
/// with one call and the payload with another leaves no way to tell how much
/// of the frame the peer already has, which is how a timed-out write used to
/// desynchronize the stream.
fn encode_frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    debug_assert!(
        payload.len() <= MAX_FRAME_BYTES,
        "session command exceeds the protocol limit"
    );
    let mut frame = Vec::with_capacity(FRAME_MAGIC.len() + 5 + payload.len());
    frame.extend_from_slice(FRAME_MAGIC);
    frame.push(kind);
    frame.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    frame.extend_from_slice(payload);
    frame
}

pub fn encode_server_frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    debug_assert!(
        payload.len() <= MAX_FRAME_BYTES,
        "session output frame exceeds the protocol limit"
    );
    let mut frame = Vec::with_capacity(SERVER_FRAME_HEADER_BYTES + payload.len());
    frame.extend_from_slice(SERVER_FRAME_MAGIC);
    frame.push(kind);
    frame.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    frame.extend_from_slice(payload);
    frame
}

pub fn encode_server_output_frame(payload: &[u8]) -> Vec<u8> {
    encode_server_frame(SERVER_FRAME_OUTPUT, payload)
}

pub fn encode_server_recovery_sync_frame(payload: &[u8]) -> Vec<u8> {
    encode_server_frame(SERVER_FRAME_RECOVERY_SYNC, payload)
}

pub fn encode_server_stolen_frame() -> Vec<u8> {
    encode_server_frame(SERVER_FRAME_STOLEN, &[])
}

pub fn encode_server_exited_frame() -> Vec<u8> {
    encode_server_frame(SERVER_FRAME_EXITED, &[])
}

pub fn encode_server_resize_applied_frame(payload: &[u8]) -> Vec<u8> {
    encode_server_frame(SERVER_FRAME_RESIZE_APPLIED, payload)
}

fn encode_resize(size: TerminalSize) -> Vec<u8> {
    let mut payload = Vec::with_capacity(8);
    for value in [
        size.columns(),
        size.rows(),
        size.pixel_width().unwrap_or(0),
        size.pixel_height().unwrap_or(0),
    ] {
        payload.extend_from_slice(&value.to_be_bytes());
    }
    payload
}

#[derive(Default)]
struct OutputScanner {
    pending: Vec<u8>,
}

enum ScanResult {
    Output(Vec<u8>),
    Pending,
    Exited(Vec<u8>),
    Stolen(Vec<u8>),
}

impl OutputScanner {
    fn push(&mut self, bytes: &[u8]) -> ScanResult {
        self.pending.extend_from_slice(bytes);
        if let Some(position) = find_bytes(&self.pending, STOLEN_NOTICE_BYTES) {
            let output = self.pending[..position].to_vec();
            self.pending.clear();
            return ScanResult::Stolen(output);
        }
        if let Some(position) = find_bytes(&self.pending, EXITED_NOTICE_BYTES) {
            let output = self.pending[..position].to_vec();
            self.pending.clear();
            return ScanResult::Exited(output);
        }
        let retained = partial_marker_suffix_len(&self.pending);
        let flush_count = self.pending.len() - retained;
        if flush_count == 0 {
            ScanResult::Pending
        } else {
            let output = self.pending.drain(..flush_count).collect();
            ScanResult::Output(output)
        }
    }

    fn close(&mut self) -> Option<Vec<u8>> {
        (!self.pending.is_empty()).then(|| std::mem::take(&mut self.pending))
    }
}

pub enum ServerFrameEvent {
    Output(Vec<u8>),
    RecoverySync(Vec<u8>),
    ResizeApplied(TerminalSize),
    Stolen,
    Exited,
}

#[derive(Default)]
pub struct ServerFrameParser {
    bytes: Vec<u8>,
}

impl ServerFrameParser {
    pub fn push(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.bytes.len().saturating_add(bytes.len())
            > 2 * (MAX_FRAME_BYTES + SERVER_FRAME_HEADER_BYTES)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "session daemon frame exceeds the protocol limit",
            ));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(())
    }

    pub fn next_event(&mut self) -> io::Result<Option<ServerFrameEvent>> {
        if self.bytes.len() < SERVER_FRAME_HEADER_BYTES {
            return Ok(None);
        }
        if &self.bytes[..SERVER_FRAME_MAGIC.len()] != SERVER_FRAME_MAGIC {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "session daemon frame has an invalid magic value",
            ));
        }
        let kind = self.bytes[4];
        let payload_len =
            u32::from_be_bytes(self.bytes[5..9].try_into().expect("fixed frame header")) as usize;
        if payload_len > MAX_FRAME_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "session daemon frame payload exceeds the protocol limit",
            ));
        }
        let frame_len = SERVER_FRAME_HEADER_BYTES + payload_len;
        if self.bytes.len() < frame_len {
            return Ok(None);
        }
        let payload = self.bytes[SERVER_FRAME_HEADER_BYTES..frame_len].to_vec();
        self.bytes.drain(..frame_len);
        let event = match kind {
            SERVER_FRAME_OUTPUT => ServerFrameEvent::Output(payload),
            SERVER_FRAME_RECOVERY_SYNC => {
                decode_recovery_sync_command(&payload).map_err(io::Error::other)?;
                ServerFrameEvent::RecoverySync(payload)
            }
            SERVER_FRAME_STOLEN if payload.is_empty() => ServerFrameEvent::Stolen,
            SERVER_FRAME_EXITED if payload.is_empty() => ServerFrameEvent::Exited,
            SERVER_FRAME_RESIZE_APPLIED => {
                ServerFrameEvent::ResizeApplied(Self::parse_resize_payload(&payload)?)
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "session daemon frame has an invalid kind or payload",
                ))
            }
        };
        Ok(Some(event))
    }

    pub fn close(&mut self) -> io::Result<Option<Vec<u8>>> {
        if self.bytes.is_empty() {
            Ok(None)
        } else {
            Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "session daemon closed with a partial output frame",
            ))
        }
    }

    fn parse_resize_payload(payload: &[u8]) -> io::Result<TerminalSize> {
        if payload.len() != 8 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "session resize-applied frame has an invalid length",
            ));
        }
        let value = |offset| u16::from_be_bytes([payload[offset], payload[offset + 1]]);
        TerminalSize::with_pixels(value(0), value(2), value(4), value(6)).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("session resize-applied frame is invalid: {error}"),
            )
        })
    }
}

fn partial_marker_suffix_len(data: &[u8]) -> usize {
    [STOLEN_NOTICE_BYTES, EXITED_NOTICE_BYTES]
        .into_iter()
        .map(|marker| {
            let maximum = data.len().min(marker.len().saturating_sub(1));
            (1..=maximum)
                .rev()
                .find(|&length| data.ends_with(&marker[..length]))
                .unwrap_or(0)
        })
        .max()
        .unwrap_or(0)
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod recovery_wire_tests {
    use super::*;

    struct WireMeasurement;

    impl WireMeasurement {
        fn start() -> Self {
            RECOVERY_WIRE_MEASUREMENTS.with(|slot| {
                assert!(slot
                    .replace(Some(RecoveryWireMeasurements::default()))
                    .is_none());
            });
            Self
        }

        fn read(&self) -> RecoveryWireMeasurements {
            RECOVERY_WIRE_MEASUREMENTS.with(|slot| slot.get().unwrap())
        }
    }

    impl Drop for WireMeasurement {
        fn drop(&mut self) {
            RECOVERY_WIRE_MEASUREMENTS.with(|slot| {
                let measurement = slot.take().unwrap();
                assert_eq!(measurement.current, 0);
            });
        }
    }

    #[test]
    fn host_recovery_reader_caps_header_before_allocation_and_declared_history_before_restore() {
        let maximum = 8 * 1024 * 1024;
        let measurement = WireMeasurement::start();
        let mut header = RECOVERY_MAGIC.to_vec();
        header.extend_from_slice(&((maximum + 1) as u64).to_be_bytes());
        let error = read_recovery_terminal_with_abort(
            &mut io::Cursor::new(header),
            PROTOCOL_VERSION,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            maximum,
            || None,
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(measurement.read().peak, 0);
        for declaration in [64 * 1024 * 1024, 64 * 1024 * 1024 + 1] {
            let terminal = Terminal::with_scrollback_limit(
                festerm_core::Dimensions::new(119, 16).unwrap(),
                declaration,
            )
            .unwrap();
            let wire = encode_recovery_snapshot(&terminal).unwrap();
            let read = read_recovery_terminal_with_abort(
                &mut io::Cursor::new(wire.clone()),
                PROTOCOL_VERSION,
                RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                maximum,
                || None,
            );
            assert_eq!(read.is_ok(), declaration == 64 * 1024 * 1024);
            assert!(read_snapshot(&mut io::Cursor::new(wire)).is_ok()); // legacy policy unchanged
        }
    }

    fn large_recovery_terminal() -> Terminal {
        let mut terminal = Terminal::with_scrollback_limit(
            festerm_core::Dimensions::new(80, 24).unwrap(),
            8 * 1024 * 1024,
        )
        .unwrap();
        let line = format!("{}\r\n", "0123456789".repeat(8));
        for _ in 0..2048 {
            terminal.ingest(line.as_bytes());
        }
        terminal.ingest(
            "\x1b[?1049halternate e\u{301}\x1b[?1049l\
             \x1b]8;;https://example.invalid/recovery\x1b\\link\x1b]8;;\x1b\\\
             e\u{301}\u{1f642}\x1b[6n"
                .as_bytes(),
        );
        terminal.queue_input(b"not replayed");
        terminal.ingest(b"\x1b[38;2;123;");
        terminal
    }

    fn read_snapshot(reader: &mut impl Read) -> io::Result<Option<Terminal>> {
        read_attach_recovery_terminal(
            reader,
            PROTOCOL_VERSION,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            Instant::now() + Duration::from_secs(10),
        )
    }

    fn schema2_fixture_terminal(alternate: bool) -> Terminal {
        let mut terminal =
            Terminal::with_scrollback_limit(festerm_core::Dimensions::new(8, 3).unwrap(), 4096)
                .unwrap();
        terminal.ingest(b"old0\r\nold1\r\nold2\r\nold3\r\nold4\r\n");
        terminal.ingest(b"\x1b]2;schema2 fixture\x07\x1b[?2004h");
        terminal.ingest("\x1b]8;;https://example.invalid/\x07e\u{301}\x1b]8;;\x07".as_bytes());
        if alternate {
            terminal.ingest(b"\x1b[?1049h\x1b[2;3H\x1b[1;32mALT \xe2\x98");
        } else {
            terminal.ingest(b"\x1b[38;2;12;");
        }
        terminal
    }

    fn assert_migrated_terminal_matches(actual: &Terminal, expected: &Terminal) {
        let actual = serde_json::to_value(actual.recovery_clone()).unwrap();
        let mut expected = serde_json::to_value(expected.recovery_clone()).unwrap();
        expected["screen_generation"] = actual["screen_generation"].clone();
        assert_eq!(actual, expected);
    }

    #[test]
    fn schema2_recovery_migrates_released_snapshots_and_preserves_live_state() {
        for (wire, alternate, continuation) in [
            (
                include_bytes!("../tests/fixtures/schema2-primary.bin").as_slice(),
                false,
                b"34;56mX".as_slice(),
            ),
            (
                include_bytes!("../tests/fixtures/schema2-alternate.bin").as_slice(),
                true,
                b"\x83".as_slice(),
            ),
        ] {
            let measurement = WireMeasurement::start();
            let mut recovered = read_attach_recovery_terminal(
                &mut io::Cursor::new(wire),
                PROTOCOL_VERSION,
                2,
                Instant::now() + Duration::from_secs(1),
            )
            .unwrap()
            .unwrap();
            let mut expected = schema2_fixture_terminal(alternate);
            assert_eq!(recovered.screen_generation(), 1);
            assert_eq!(measurement.read().before_restore, Some(0));
            assert_migrated_terminal_matches(&recovered, &expected);

            for terminal in [&mut recovered, &mut expected] {
                terminal.ingest(continuation);
                terminal.ingest(b"\x1b[?1049l\x1b[?1049h\x1b[?1049l");
                terminal
                    .resize(festerm_core::Dimensions::new(6, 4).unwrap())
                    .unwrap();
                terminal.set_scrollback_limit(2048);
                terminal.ingest("future-e\u{301}-\u{1f642}\r\n".repeat(100).as_bytes());
            }
            assert!(recovered.screen_generation() > 1);
            assert_migrated_terminal_matches(&recovered, &expected);
            let wire = encode_recovery_snapshot(&recovered).unwrap();
            let current = read_snapshot(&mut io::Cursor::new(wire)).unwrap().unwrap();
            assert_eq!(current.recovery_clone(), recovered.recovery_clone());
        }
    }

    #[test]
    fn schema3_recovery_preserves_legacy_cell_wire_and_history_charges() {
        let mut expected =
            Terminal::with_scrollback_limit(festerm_core::Dimensions::new(8, 3).unwrap(), 4096)
                .unwrap();
        expected.ingest(b"old0\r\nold1\r\nold2\r\nold3\r\nold4\r\n");
        expected.ingest(b"\x1b]2;schema3 fixture\x07\x1b[?2004h");
        expected.ingest("\x1b]8;;https://example.invalid/\x07e".as_bytes());
        for _ in 0..15 {
            expected.ingest("\u{301}".as_bytes());
        }
        expected.ingest(b"\x1b]8;;\x07\x1b[?1049h\x1b[2;3H\x1b[1;32mALT \xe2\x98");

        // Produced by the pre-compaction schema-3 encoder.
        let wire = include_bytes!("../tests/fixtures/schema3-legacy-cell.bin");
        let current_wire = encode_recovery_snapshot(&expected).unwrap();
        assert_eq!(
            &current_wire[RECOVERY_HEADER_BYTES + 1..],
            &wire[RECOVERY_HEADER_BYTES..]
        );
        let mut recovered = read_attach_recovery_terminal(
            &mut io::Cursor::new(wire),
            PROTOCOL_VERSION,
            3,
            Instant::now() + Duration::from_secs(1),
        )
        .unwrap()
        .unwrap();
        expected.set_semantics(festerm_core::TerminalSemantics::Legacy);
        assert_eq!(recovered.recovery_clone(), expected.recovery_clone());

        for terminal in [&mut recovered, &mut expected] {
            terminal.ingest(b"\x83\x1b[?1049l");
            terminal
                .resize(festerm_core::Dimensions::new(6, 4).unwrap())
                .unwrap();
            terminal.set_scrollback_limit(2048);
            terminal.ingest("future-e\u{301}-\u{1f642}\r\n".repeat(100).as_bytes());
        }
        assert_eq!(recovered.recovery_clone(), expected.recovery_clone());
    }

    #[test]
    fn schema3_cell_capacity_overflow_is_rejected_without_truncation() {
        let legacy_cell = (
            " ",
            usize::from(u16::MAX) + 1,
            festerm_core::CellWidth::Single,
            festerm_core::Color::Default,
            festerm_core::Color::Default,
            festerm_core::Attributes::NONE,
            Option::<&str>::None,
        );
        let wire = bincode_options().serialize(&legacy_cell).unwrap();
        assert!(bincode_options()
            .deserialize::<festerm_core::Cell>(&wire)
            .is_err());
    }

    #[test]
    fn schema2_recovery_keeps_validation_bounds_and_rejects_mislabelled_payloads() {
        let valid = include_bytes!("../tests/fixtures/schema2-primary.bin");
        let invalid = include_bytes!("../tests/fixtures/schema2-queued-reply.bin");
        let measurement = WireMeasurement::start();
        let error = read_attach_recovery_terminal(
            &mut io::Cursor::new(invalid),
            PROTOCOL_VERSION,
            2,
            Instant::now() + Duration::from_secs(1),
        )
        .unwrap_err();
        assert!(error.to_string().contains("queued replies or input"));
        assert_eq!(measurement.read().before_restore, None);
        assert_eq!(measurement.read().current, 0);

        let mut trailing = valid.to_vec();
        trailing.push(0);
        let length = (trailing.len() - RECOVERY_HEADER_BYTES) as u64;
        trailing[RECOVERY_MAGIC.len()..RECOVERY_HEADER_BYTES]
            .copy_from_slice(&length.to_be_bytes());
        let mut oversized = Vec::from(RECOVERY_MAGIC);
        oversized.extend_from_slice(&((MAX_RECOVERY_SNAPSHOT_BYTES + 1) as u64).to_be_bytes());
        for (wire, schema) in [
            (trailing.as_slice(), 2),
            (&valid[..valid.len() - 1], 2),
            (oversized.as_slice(), 2),
            (valid.as_slice(), RECOVERY_SNAPSHOT_SCHEMA_VERSION),
        ] {
            assert!(read_attach_recovery_terminal(
                &mut io::Cursor::new(wire),
                PROTOCOL_VERSION,
                schema,
                Instant::now() + Duration::from_secs(1),
            )
            .is_err());
            assert_eq!(measurement.read().before_restore, None);
            assert_eq!(measurement.read().current, 0);
        }
    }

    #[test]
    fn admission_headers_stay_compatible_with_protocol_three_clients_and_daemons() {
        // An existing client's request (FSA3) is still admitted, as Local.
        let legacy = encode_admission(7, 9, true, 1024);
        assert_eq!(
            decode_admission_header(&legacy),
            Some((true, AttachKind::Local))
        );
        assert_eq!(
            decode_admission_header(&encode_admission(7, 9, false, 1024)),
            Some((false, AttachKind::Local))
        );
        for (takeover, kind) in [
            (false, AttachKind::Local),
            (true, AttachKind::Local),
            (false, AttachKind::Remote),
            (true, AttachKind::Remote),
        ] {
            let request = encode_admission_for(7, 9, takeover, kind, 1024);
            assert_eq!(&request[..4], b"FSA4");
            assert_eq!(decode_admission_header(&request), Some((takeover, kind)));
        }
        // FSA3 cannot claim a kind, and unknown codes are refused.
        let mut forged = encode_admission(7, 9, false, 1024);
        forged[4] = 2;
        assert_eq!(decode_admission_header(&forged), None);
        let mut unknown = encode_admission_for(7, 9, false, AttachKind::Local, 1024);
        unknown[4] = 4;
        assert_eq!(decode_admission_header(&unknown), None);
    }

    #[test]
    fn registry_records_from_before_attach_kinds_still_load_and_report_local() {
        let record: SessionRecord = serde_json::from_str(
            r#"{"name":"old","pid":1,"socket":"s","attached":true,"protocol_version":3}"#,
        )
        .unwrap();
        assert!(!record.attach_kinds);
        assert_eq!(record.attached_by, None);
    }

    #[test]
    fn recovery_encoding_uses_one_wire_buffer_and_preserves_bincode_payload() {
        let terminal = large_recovery_terminal();
        let snapshot = terminal.recovery_clone();
        let payload = bincode_options().serialize(&snapshot).unwrap();
        assert!(payload.len() > 1024 * 1024);
        let mut expected = Vec::from(RECOVERY_MAGIC);
        expected.extend_from_slice(&((payload.len() + 1) as u64).to_be_bytes());
        expected.push(2);
        expected.extend_from_slice(&payload);
        drop(payload);
        drop(snapshot);

        let measurement = WireMeasurement::start();
        let encoded = encode_recovery_snapshot(&terminal).unwrap();
        assert_eq!(encoded, expected);
        assert_eq!(
            measurement.read().peak,
            encoded.capacity(),
            "encoding must not overlap complete payload and prefixed-wire allocations"
        );
        assert_eq!(measurement.read().current, 0);
    }

    #[test]
    fn recovery_decoding_retires_wire_before_restoring_capacities() {
        let terminal = large_recovery_terminal();
        let encoded = encode_recovery_snapshot(&terminal).unwrap();
        let measurement = WireMeasurement::start();
        let recovered = read_snapshot(&mut io::Cursor::new(&encoded))
            .unwrap()
            .unwrap();
        assert_eq!(recovered.recovery_clone(), terminal.recovery_clone());
        assert!(measurement.read().peak > 1024 * 1024);
        assert_eq!(
            measurement.read().before_restore,
            Some(0),
            "decoded wire bytes must retire before terminal-capacity restoration"
        );
        assert_eq!(measurement.read().current, 0);
    }

    #[test]
    fn recovery_reader_does_not_allocate_the_announced_size_before_payload_arrives() {
        let mut wire = Vec::from(RECOVERY_MAGIC);
        wire.extend_from_slice(&(MAX_RECOVERY_SNAPSHOT_BYTES as u64).to_be_bytes());
        let measurement = WireMeasurement::start();

        let error = read_snapshot(&mut io::Cursor::new(wire)).unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
        assert!(measurement.read().peak <= RECOVERY_READ_CHUNK_BYTES);
        assert_eq!(measurement.read().current, 0);
    }

    #[test]
    fn recovery_encoding_failure_categories_preserve_causes() {
        use lifecycle::RecoveryFailureCategory as Category;
        let terminal = Terminal::new(festerm_core::Dimensions::new(8, 2).unwrap()).unwrap();
        let mut value = serde_json::to_value(terminal.recovery_clone()).unwrap();
        value["tab_stops"] = serde_json::Value::Array(Vec::new());
        let invalid: Terminal = serde_json::from_value(value).unwrap();
        let cause = invalid
            .validate_recovery_snapshot()
            .unwrap_err()
            .to_string();
        let failure = encode_recovery_snapshot(&invalid).unwrap_err();
        assert_eq!(failure.recovery_failure_category(), Category::Validation);
        assert_eq!(failure.to_string(), cause);

        let failure = encode_recovery_snapshot_with_limit(&terminal, 1).unwrap_err();
        assert_eq!(failure.recovery_failure_category(), Category::Budget);
        assert_eq!(
            failure.to_string(),
            "could not size terminal recovery snapshot: the size limit has been reached"
        );
        let reserve_error = RecoveryWireBuffer::zeroed(usize::MAX).err().unwrap();
        let cause = format!("could not allocate terminal recovery snapshot: {reserve_error}");
        let failure = recovery_allocation_error(reserve_error);
        assert_eq!(failure.recovery_failure_category(), Category::Allocation);
        assert_eq!(failure.to_string(), cause);
        assert_eq!(
            recovery_sizing_category(&bincode::ErrorKind::SizeLimit),
            Category::Budget
        );
        assert_eq!(
            recovery_sizing_category(&bincode::ErrorKind::Custom("synthetic".into())),
            Category::Serialization
        );
        for category in [
            Category::Serialization,
            Category::Length,
            Category::Unclassified,
        ] {
            let failure =
                PersistentSessionError::new("unchanged cause").at_recovery_boundary(category);
            assert_eq!(failure.recovery_failure_category(), category);
            assert_eq!(failure.to_string(), "unchanged cause");
        }
        assert_eq!(
            PersistentSessionError::new("unclassified cause").recovery_failure_category(),
            Category::Unclassified
        );
    }

    #[test]
    fn recovery_encoding_refuses_before_owning_an_over_limit_wire_buffer() {
        let terminal = Terminal::new(festerm_core::Dimensions::new(8, 2).unwrap()).unwrap();
        let measurement = WireMeasurement::start();
        assert!(encode_recovery_snapshot_with_limit(&terminal, 1).is_err());
        assert_eq!(measurement.read().peak, 0);
        assert_eq!(measurement.read().current, 0);
    }

    #[test]
    fn recovery_encoding_enforces_the_exact_payload_limit() {
        let mut terminal = Terminal::new(festerm_core::Dimensions::new(8, 2).unwrap()).unwrap();
        terminal.ingest("e\u{301}\u{1f642}\r\nbounded".as_bytes());
        let expected = encode_recovery_snapshot(&terminal).unwrap();
        let payload_len = expected.len() - RECOVERY_HEADER_BYTES;
        assert_eq!(
            encode_recovery_snapshot_with_limit(&terminal, payload_len).unwrap(),
            expected
        );
        let measurement = WireMeasurement::start();
        assert!(encode_recovery_snapshot_with_limit(&terminal, payload_len - 1).is_err());
        assert_eq!(measurement.read().peak, 0);
    }

    #[test]
    fn recovery_wire_refuses_invalid_state_before_capacity_restoration() {
        let terminal = Terminal::new(festerm_core::Dimensions::new(8, 2).unwrap()).unwrap();
        let mut value = serde_json::to_value(terminal.recovery_clone()).unwrap();
        value["tab_stops"] = serde_json::Value::Array(Vec::new());
        let invalid: Terminal = serde_json::from_value(value).unwrap();
        let payload = bincode_options().serialize(&invalid).unwrap();
        let mut encoded = Vec::from(RECOVERY_MAGIC);
        encoded.extend_from_slice(&((payload.len() + 1) as u64).to_be_bytes());
        encoded.push(1);
        encoded.extend_from_slice(&payload);
        let measurement = WireMeasurement::start();
        let error = read_snapshot(&mut io::Cursor::new(encoded)).unwrap_err();
        assert!(error.to_string().contains("tab stops"));
        assert_eq!(measurement.read().before_restore, None);
        assert_eq!(measurement.read().current, 0);
    }

    #[test]
    fn tagged_recovery_snapshots_preserve_old_and_new_reset_semantics() {
        use festerm_core::TerminalSemantics;

        for (id, semantics, expected) in [
            (0, TerminalSemantics::Legacy, "ABCXYZ"),
            (1, TerminalSemantics::Current, "XYZ"),
            (2, TerminalSemantics::SafeFraming, "XYZ"),
        ] {
            let mut terminal = Terminal::new(festerm_core::Dimensions::new(8, 2).unwrap()).unwrap();
            terminal.set_semantics(semantics);
            terminal.ingest(b"ABC");
            let mut encoded = encode_recovery_snapshot(&terminal).unwrap();
            assert_eq!(encoded[RECOVERY_HEADER_BYTES], id);
            let schema4 = read_attach_recovery_terminal(
                &mut io::Cursor::new(&encoded),
                PROTOCOL_VERSION,
                4,
                Instant::now() + Duration::from_secs(10),
            );
            if semantics == TerminalSemantics::SafeFraming {
                assert!(schema4.is_err());
            } else {
                assert_eq!(schema4.unwrap().unwrap().semantics(), semantics);
            }
            let mut recovered = read_snapshot(&mut io::Cursor::new(&encoded))
                .unwrap()
                .unwrap();
            assert_eq!(recovered.semantics(), semantics);
            recovered.ingest(b"\x1bcXYZ");
            assert_eq!(recovered.semantics(), semantics);
            assert!(recovered.row_text(0).unwrap().starts_with(expected));
            encoded[RECOVERY_HEADER_BYTES] = 3;
            assert!(read_snapshot(&mut io::Cursor::new(encoded)).is_err());
        }
    }

    #[test]
    fn safe_recovery_snapshot_resumes_graphics_discard_across_split_st() {
        let payload = vec![b'X'; festerm_core::MAX_STRING_BYTES * 2];
        let mut terminal = Terminal::new(festerm_core::Dimensions::new(12, 2).unwrap()).unwrap();
        terminal.ingest(b"before\x1bP0;1q");
        terminal.ingest(&payload);

        let encoded = encode_recovery_snapshot(&terminal).unwrap();
        let mut terminal = read_snapshot(&mut io::Cursor::new(encoded))
            .unwrap()
            .unwrap();
        terminal.ingest(&payload);
        terminal.ingest(b"\r\n\x1b");

        let mut encoded = encode_recovery_snapshot(&terminal).unwrap();
        let mut recovered = read_snapshot(&mut io::Cursor::new(&encoded))
            .unwrap()
            .unwrap();
        recovered.ingest(b"\\after");
        assert_eq!(recovered.row_text(0).unwrap().trim(), "beforeafter");
        assert_eq!(recovered.scrollback_lines().len(), 0);
        assert!(recovered.drain_replies().is_empty());

        encoded[RECOVERY_HEADER_BYTES] = festerm_core::TerminalSemantics::Current.wire_id();
        assert!(read_snapshot(&mut io::Cursor::new(encoded)).is_err());
    }

    #[test]
    fn recovery_wire_refuses_trailing_truncated_and_oversized_payloads() {
        let mut terminal = Terminal::new(festerm_core::Dimensions::new(8, 2).unwrap()).unwrap();
        terminal.ingest("e\u{301}\u{1f642}\r\nbounded".as_bytes());
        let encoded = encode_recovery_snapshot(&terminal).unwrap();
        let mut trailing = encoded.clone();
        trailing.push(0);
        let length = (trailing.len() - RECOVERY_HEADER_BYTES) as u64;
        trailing[RECOVERY_MAGIC.len()..RECOVERY_HEADER_BYTES]
            .copy_from_slice(&length.to_be_bytes());
        let measurement = WireMeasurement::start();
        assert_eq!(
            read_snapshot(&mut io::Cursor::new(trailing))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(measurement.read().before_restore, None);
        assert_eq!(measurement.read().current, 0);
        assert_eq!(
            read_snapshot(&mut io::Cursor::new(&encoded[..encoded.len() - 1]))
                .unwrap_err()
                .kind(),
            io::ErrorKind::UnexpectedEof
        );
        assert_eq!(measurement.read().current, 0);
        let mut oversized = Vec::from(RECOVERY_MAGIC);
        oversized.extend_from_slice(&((MAX_RECOVERY_SNAPSHOT_BYTES + 1) as u64).to_be_bytes());
        assert!(read_snapshot(&mut io::Cursor::new(oversized))
            .unwrap_err()
            .to_string()
            .contains("protocol limit"));
        assert_eq!(measurement.read().before_restore, None);
        assert_eq!(measurement.read().current, 0);
    }
}

/// Client-worker regression tests that need no real transport, so they cover
/// the Windows named-pipe build as well as the Unix socket one.
#[cfg(test)]
mod client_worker_tests {
    use super::*;

    struct RecoveryCharge(Arc<AtomicBool>);
    impl Drop for RecoveryCharge {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    #[test]
    fn recovery_work_is_released_on_transfer_before_live_session_ends() {
        let stream = ScriptedStream::default();
        let terminal = Terminal::new(festerm_core::Dimensions::new(119, 16).unwrap()).unwrap();
        stream.queue_readable(encode_recovery_snapshot(&terminal).unwrap());
        let released = Arc::new(AtomicBool::new(false));
        let session = PersistentSession::from_stream_with_protocol_identity_and_recovery(
            Box::new(stream),
            noop_session_event_notifier(),
            None,
            PROTOCOL_VERSION,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            None,
            None,
            8 * 1024 * 1024,
            Some(Arc::new(RecoveryCharge(released.clone()))),
        )
        .unwrap();
        assert!(wait_for(|| session
            .shared
            .recovered_terminal
            .lock()
            .unwrap()
            .is_some()));
        assert!(!released.load(Ordering::Acquire));
        let recovered = session.take_recovered_terminal_deferred().unwrap();
        assert_eq!(recovered.dimensions(), terminal.dimensions());
        assert!(released.load(Ordering::Acquire));
        assert!(wait_for(|| matches!(
            session.lifecycle(),
            SessionLifecycle::Running
        )));
        session.shutdown(Duration::from_secs(2)).unwrap();
    }

    #[test]
    fn recovery_work_survives_frontend_drop_until_actual_blocked_reader_exits() {
        struct BlockedReader {
            entered: mpsc::SyncSender<()>,
            release: mpsc::Receiver<()>,
        }
        impl Read for BlockedReader {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                self.entered.send(()).unwrap();
                self.release.recv_timeout(Duration::from_secs(5)).unwrap();
                Ok(0)
            }
        }
        impl Write for BlockedReader {
            fn write(&mut self, b: &[u8]) -> io::Result<usize> {
                Ok(b.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let (entered_tx, entered_rx) = mpsc::sync_channel(1);
        let (release_tx, release_rx) = mpsc::sync_channel(1);
        let released = Arc::new(AtomicBool::new(false));
        let session = PersistentSession::from_stream_with_protocol_identity_and_recovery(
            Box::new(BlockedReader {
                entered: entered_tx,
                release: release_rx,
            }),
            noop_session_event_notifier(),
            None,
            PROTOCOL_VERSION,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            None,
            None,
            8 * 1024 * 1024,
            Some(Arc::new(RecoveryCharge(released.clone()))),
        )
        .unwrap();
        entered_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        drop(session);
        assert!(!released.load(Ordering::Acquire));
        release_tx.send(()).unwrap();
        assert!(wait_for(|| released.load(Ordering::Acquire)));
    }

    #[test]
    fn initial_recovery_eof_reports_retryable_disconnect_without_adoption() {
        let session = PersistentSession::from_stream_with_protocol(
            Box::new(io::Cursor::new(Vec::<u8>::new())),
            noop_session_event_notifier(),
            None,
            PROTOCOL_VERSION,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let lifecycle = session.lifecycle();
            if let SessionLifecycle::Disconnected(error) = lifecycle {
                assert_eq!(error.message(), RECOVERY_RETRY_MESSAGE);
                break;
            }
            assert!(!matches!(lifecycle, SessionLifecycle::Running));
            assert!(
                Instant::now() < deadline,
                "early recovery EOF was not reported"
            );
            thread::sleep(Duration::from_millis(1));
        }
        assert!(session.take_recovered_terminal().is_none());
    }

    #[test]
    fn concurrent_frontend_adoption_keeps_resize_and_input_after_wire_adoption() {
        let stream = ScriptedStream::default();
        let session = PersistentSession::from_stream_with_protocol(
            Box::new(stream.clone()),
            noop_session_event_notifier(),
            None,
            PROTOCOL_VERSION,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
        )
        .unwrap();
        let (sampled_tx, sampled_rx) = mpsc::sync_channel(1);
        let (resume_tx, resume_rx) = mpsc::sync_channel(1);
        *session.shared.before_command_drain.lock().unwrap() = Some(Box::new(move || {
            sampled_tx.send(()).unwrap();
            resume_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        }));
        let terminal = Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap()).unwrap();
        stream.queue_readable(encode_recovery_snapshot(&terminal).unwrap());
        sampled_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        // The worker has already sampled blocked adoption for this iteration.
        // The frontend now installs the snapshot and immediately queues effects.
        assert!(session.take_recovered_terminal().is_some());
        let size = TerminalSize::new(117, 39).unwrap();
        session.try_resize(size).unwrap();
        session.try_send_input(b"first input").unwrap();
        assert!(stream.written().is_empty());
        resume_tx.send(()).unwrap();

        let mut expected = b"FSD1".to_vec();
        expected.push(FRAME_RECOVERY_ADOPTED);
        expected.extend_from_slice(&0u32.to_be_bytes());
        expected.extend_from_slice(b"FSD1");
        expected.push(FRAME_RESIZE);
        let resize = encode_resize(size);
        expected.extend_from_slice(&(resize.len() as u32).to_be_bytes());
        expected.extend_from_slice(&resize);
        expected.extend_from_slice(&input_frame(b"first input"));
        assert!(
            wait_for(|| stream.written().len() >= expected.len()),
            "worker never completed the queued frames"
        );
        assert_eq!(stream.written(), expected);
    }

    fn connected_test(stream: Box<dyn SessionStream>) -> ConnectedSession {
        ConnectedSession {
            stream,
            protocol_version: 1,
            snapshot_schema_version: LEGACY_RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            identity: None,
            local_root: None,
        }
    }

    fn from_stream_with_reconnector_test(
        stream: Box<dyn SessionStream>,
        notifier: Arc<dyn SessionEventNotifier>,
        reconnector: Option<Arc<Reconnector>>,
    ) -> Result<PersistentSession, PersistentSessionError> {
        PersistentSession::from_stream_with_reconnector(
            connected_test(stream),
            notifier,
            reconnector,
        )
    }

    /// A transport whose writes can be made to stall or dribble, recording
    /// everything the worker actually put on the wire.
    #[derive(Clone, Default)]
    struct ScriptedStream {
        state: Arc<Mutex<ScriptedState>>,
    }

    #[derive(Default)]
    struct ScriptedState {
        /// Write outcomes consumed in order. `Err` fails the attempt, `Ok(n)`
        /// caps how many bytes that attempt accepts. Once empty, writes take
        /// everything offered.
        write_script: VecDeque<Result<usize, io::ErrorKind>>,
        written: Vec<u8>,
        readable: VecDeque<Vec<u8>>,
        writes_blocked: bool,
        write_attempts: usize,
        eof: bool,
    }

    impl ScriptedStream {
        fn script_writes(&self, script: impl IntoIterator<Item = Result<usize, io::ErrorKind>>) {
            self.lock().write_script = script.into_iter().collect();
        }

        fn queue_readable(&self, chunk: Vec<u8>) {
            self.lock().readable.push_back(chunk);
        }

        fn written(&self) -> Vec<u8> {
            self.lock().written.clone()
        }

        fn lock(&self) -> std::sync::MutexGuard<'_, ScriptedState> {
            self.state.lock().expect("scripted stream lock is healthy")
        }
    }

    impl Read for ScriptedStream {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let mut state = self.lock();
            let Some(chunk) = state.readable.pop_front() else {
                if state.eof {
                    return Ok(0);
                }
                // The real transports carry a read timeout, so an idle
                // transport reports `TimedOut` rather than blocking.
                return Err(io::Error::from(io::ErrorKind::TimedOut));
            };
            let count = chunk.len().min(buffer.len());
            buffer[..count].copy_from_slice(&chunk[..count]);
            if count < chunk.len() {
                state.readable.push_front(chunk[count..].to_vec());
            }
            Ok(count)
        }
    }

    impl Write for ScriptedStream {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let mut state = self.lock();
            state.write_attempts += 1;
            if state.writes_blocked {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let allowed = match state.write_script.pop_front() {
                Some(Err(kind)) => return Err(io::Error::from(kind)),
                Some(Ok(limit)) => limit.min(bytes.len()),
                None => bytes.len(),
            };
            state.written.extend_from_slice(&bytes[..allowed]);
            Ok(allowed)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Spelled out here rather than borrowed from the encoder under test, so
    /// these tests describe the wire and not the implementation.
    fn input_frame(payload: &[u8]) -> Vec<u8> {
        let mut frame = b"FSD1".to_vec();
        frame.push(1);
        frame.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        frame.extend_from_slice(payload);
        frame
    }

    fn wait_for(mut ready: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if ready() {
                return true;
            }
            thread::sleep(POLL_INTERVAL);
        }
        ready()
    }

    #[test]
    fn reconnect_rejects_a_change_between_raw_and_snapshot_protocols() {
        for (initial_protocol, next_protocol) in [(1, 3), (3, 1)] {
            let initial = ScriptedStream::default();
            if initial_protocol >= 2 {
                let terminal = Terminal::new(festerm_core::Dimensions::new(8, 2).unwrap()).unwrap();
                initial.queue_readable(encode_recovery_snapshot(&terminal).unwrap());
            }
            initial.lock().eof = true;
            let next = ScriptedStream::default();
            let reconnect_stream = next.clone();
            let session = PersistentSession::from_stream_with_protocol(
                Box::new(initial),
                noop_session_event_notifier(),
                Some(Arc::new(move |_| {
                    Ok(ConnectedSession {
                        stream: Box::new(reconnect_stream.clone()),
                        protocol_version: next_protocol,
                        snapshot_schema_version: RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                        identity: None,
                        local_root: None,
                    })
                })),
                initial_protocol,
                RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            )
            .unwrap();
            assert!(wait_for(|| {
                let _ = session.take_recovered_terminal();
                matches!(session.lifecycle(), SessionLifecycle::Disconnected(_))
            }));
            session.try_reconnect().unwrap();
            assert!(wait_for(|| matches!(
                session.lifecycle(),
                SessionLifecycle::Disconnected(ref error)
                    if error.message() == RECONNECT_PROTOCOL_CHANGED
            )));
            assert!(next.written().is_empty());
        }
    }

    #[test]
    fn reconnect_protocol_change_is_rejected_before_opening_the_daemon() {
        for (protocol, expected_snapshot_protocol) in [(1, true), (3, false)] {
            let registry: SessionRegistry = serde_json::from_value(serde_json::json!({
                "sessions": {
                    "same": {
                        "name": "same",
                        "pid": 42,
                        "socket": "must-not-be-opened",
                        "protocol_version": protocol,
                        "snapshot_schema_version": 3
                    }
                }
            }))
            .unwrap();
            let error = connect_existing_in_registry_with_cancel(
                &registry,
                "same",
                &AtomicBool::new(false),
                Some(expected_snapshot_protocol),
            )
            .err()
            .expect("a changed recovery protocol must be refused");
            assert_eq!(error.to_string(), RECONNECT_PROTOCOL_CHANGED);
        }
    }

    #[test]
    fn native_session_identity_copies_existing_registry_facts_without_changing_provider_record() {
        let record = SessionRecord {
            name: "same-name".into(),
            spawn_fingerprint: None,
            launch_request: None,
            correlation_id: None,
            pid: 42,
            socket: "owned-native-42-100".into(),
            shell: "owned-shell".into(),
            arguments: Vec::new(),
            working_directory: None,
            created_at_unix_ms: 100,
            attached: false,
            attached_by: None,
            attach_kinds: false,
            protocol_version: PROTOCOL_VERSION,
            snapshot_schema_version: RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            scrollback_limit_bytes: festerm_core::DEFAULT_SCROLLBACK_LIMIT_BYTES,
            helper_identity: None,
        };
        let original = record.clone();
        assert_eq!(
            NativeSessionIdentity::from_record(&record),
            NativeSessionIdentity {
                name: "same-name".into(),
                pid: 42,
                created_at_unix_ms: 100,
                endpoint: "owned-native-42-100".into(),
            }
        );
        assert_eq!(record.name, original.name);
        assert_eq!(record.socket, original.socket);
        assert_eq!(record.pid, original.pid);
        assert_eq!(record.created_at_unix_ms, original.created_at_unix_ms);
        assert_eq!(record.attached, original.attached);
    }

    #[test]
    fn native_session_identity_reports_actual_registry_facts_across_reconnect() {
        let original = NativeSessionIdentity {
            name: "same-name".into(),
            pid: 42,
            created_at_unix_ms: 100,
            endpoint: "owned-native-42-100".into(),
        };
        let replacement = NativeSessionIdentity {
            created_at_unix_ms: 101,
            endpoint: "owned-native-42-101".into(),
            ..original.clone()
        };
        let expected = replacement.clone();
        let stream = ScriptedStream::default();
        let mut connected = connected_test(Box::new(stream.clone()));
        connected.identity = Some(original.clone());
        let session = PersistentSession::from_stream_with_reconnector(
            connected,
            noop_session_event_notifier(),
            Some(Arc::new(move |_| {
                let mut connected = connected_test(Box::new(ScriptedStream::default()));
                connected.identity = Some(replacement.clone());
                Ok(connected)
            })),
        )
        .unwrap();
        assert_eq!(session.native_identity(), Some(original));
        assert!(wait_for(|| session.lifecycle() == SessionLifecycle::Running));
        stream.lock().eof = true;
        assert!(wait_for(|| matches!(
            session.lifecycle(),
            SessionLifecycle::Disconnected(_)
        )));
        session.try_reconnect().unwrap();
        assert!(wait_for(
            || session.native_identity().as_ref() == Some(&expected)
        ));
        assert_eq!(session.native_identity(), Some(expected));
        assert_eq!(
            session.shutdown(Duration::from_secs(5)).unwrap(),
            ShutdownResult::Stopped
        );
    }

    #[test]
    fn reconnect_discards_old_pending_input_and_preserves_notifier_and_identity() {
        struct Notifier(std::sync::atomic::AtomicUsize);
        impl SessionEventNotifier for Notifier {
            fn notify(&self) {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
        }
        let old = ScriptedStream::default();
        old.lock().writes_blocked = true;
        let replacement = ScriptedStream::default();
        let connector_stream = replacement.clone();
        let notifier = Arc::new(Notifier(std::sync::atomic::AtomicUsize::new(0)));
        let session = from_stream_with_reconnector_test(
            Box::new(old.clone()),
            notifier.clone(),
            Some(Arc::new(move |_| {
                Ok(connected_test(Box::new(connector_stream.clone())))
            })),
        )
        .unwrap();
        let id = session.id();
        assert!(wait_for(|| matches!(
            session.lifecycle(),
            SessionLifecycle::Running
        )));
        assert!(!session.reconnect_available());
        assert!(session.try_reconnect().is_err());
        session.try_send_input(b"must not replay").unwrap();
        assert!(wait_for(|| old.lock().write_attempts > 0));
        let mut admitted = 1;
        assert!(wait_for(|| {
            while session.try_send_input(b"also stale").is_ok() {
                admitted += 1;
                assert!(admitted <= 2 * DEFAULT_COMMAND_QUEUE_CAPACITY);
            }
            admitted == 2 * DEFAULT_COMMAND_QUEUE_CAPACITY
        }));
        old.lock().eof = true;
        assert!(wait_for(|| session.reconnect_available()));
        assert!(session.try_send_input(b"while disconnected").is_err());
        let notifications = notifier.0.load(Ordering::Relaxed);
        session.try_reconnect().unwrap();
        assert!(wait_for(|| matches!(
            session.lifecycle(),
            SessionLifecycle::Running
        )));
        assert_eq!(session.id(), id);
        assert!(notifier.0.load(Ordering::Relaxed) > notifications);
        session.try_send_input(b"fresh").unwrap();
        assert!(wait_for(|| replacement.written() == input_frame(b"fresh")));
        assert!(old.written().is_empty());
        assert_eq!(
            session.shutdown(Duration::from_secs(2)).unwrap(),
            ShutdownResult::Stopped
        );
    }

    #[test]
    fn automation_epoch_invalidates_across_persistent_reconnect_and_shutdown() {
        let old = ScriptedStream::default();
        let replacement = ScriptedStream::default();
        let (entered, connecting) = mpsc::sync_channel(1);
        let (release, released) = mpsc::sync_channel(1);
        let released = Mutex::new(released);
        let session = from_stream_with_reconnector_test(
            Box::new(old.clone()),
            noop_session_event_notifier(),
            Some(Arc::new(move |_| {
                entered.send(()).unwrap();
                released
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(2))
                    .unwrap();
                Ok(connected_test(Box::new(replacement.clone())))
            })),
        )
        .unwrap();
        assert!(wait_for(|| session.lifecycle() == SessionLifecycle::Running));
        let epoch = session.automation_epoch().unwrap();
        let original = epoch.capture().unwrap();

        old.lock().eof = true;
        assert!(wait_for(|| session.reconnect_available()));
        assert_eq!(epoch.capture(), None);
        session.try_reconnect().unwrap();
        connecting.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(session.lifecycle(), SessionLifecycle::Starting);
        assert_eq!(epoch.capture(), None);

        release.send(()).unwrap();
        assert!(wait_for(|| {
            session.lifecycle() == SessionLifecycle::Running && epoch.capture().is_some()
        }));
        let current = epoch.capture().unwrap();
        assert!(current > original);
        {
            let _guard = festerm_session::automation_admission_lock().unwrap();
            assert!(!epoch.is_current(original));
            assert!(epoch.is_current(current));
        }

        // The worker may observe the out-of-band stop before the command is sent.
        assert!(matches!(
            session.try_shutdown(),
            Ok(())
                | Err(SessionSendError::Closed {
                    operation: SessionOperation::Shutdown
                })
        ));
        assert_eq!(epoch.capture(), None);
        {
            let _guard = festerm_session::automation_admission_lock().unwrap();
            assert!(!epoch.is_current(current));
        }
        assert_eq!(
            session.shutdown(Duration::from_secs(2)).unwrap(),
            ShutdownResult::Stopped
        );
    }

    #[test]
    fn validated_tunnel_transport_automation_epoch_closes_on_shutdown() {
        let stream = ScriptedStream::default();
        let terminal = Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap()).unwrap();
        stream.queue_readable(encode_recovery_snapshot(&terminal).unwrap());
        let session =
            PersistentSession::from_validated_transport(stream, noop_session_event_notifier())
                .unwrap();
        assert!(wait_for(|| session.lifecycle() == SessionLifecycle::Running));
        let epoch = session.automation_epoch().unwrap();
        let generation = epoch.capture().unwrap();

        assert!(matches!(
            session.try_shutdown(),
            Ok(())
                | Err(SessionSendError::Closed {
                    operation: SessionOperation::Shutdown
                })
        ));
        assert_eq!(epoch.capture(), None);
        {
            let _guard = festerm_session::automation_admission_lock().unwrap();
            assert!(!epoch.is_current(generation));
        }
        assert_eq!(
            session.shutdown(Duration::from_secs(2)).unwrap(),
            ShutdownResult::Stopped
        );
    }

    #[test]
    fn displaced_tunnel_invalidates_epoch_before_a_full_queue_can_delay_lifecycle() {
        let stream = ScriptedStream::default();
        let terminal = Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap()).unwrap();
        stream.queue_readable(encode_recovery_snapshot(&terminal).unwrap());
        let session = PersistentSession::from_validated_transport(
            stream.clone(),
            noop_session_event_notifier(),
        )
        .unwrap();
        assert!(wait_for(|| {
            while let Ok(event) = session.try_recv_event() {
                if matches!(event, SessionEvent::Lifecycle(SessionLifecycle::Running)) {
                    return true;
                }
            }
            false
        }));
        assert!(session.take_recovered_terminal().is_some());
        let epoch = session.automation_epoch().unwrap();
        let generation = epoch.capture().unwrap();

        for _ in 0..DEFAULT_EVENT_QUEUE_CAPACITY {
            assert!(session
                .shared
                .try_send_event(SessionEvent::Output(vec![b'x']))
                .is_ok());
        }
        let mut frames = encode_server_output_frame(b"pending");
        frames.extend(encode_server_stolen_frame());
        stream.queue_readable(frames);
        assert!(wait_for(|| epoch.capture().is_none()));
        assert_eq!(session.lifecycle(), SessionLifecycle::Running);
        {
            let _guard = festerm_session::automation_admission_lock().unwrap();
            assert!(!epoch.is_current(generation));
        }

        while session.try_recv_event().is_ok() {}
        assert!(wait_for(|| matches!(
            session.lifecycle(),
            SessionLifecycle::Disconnected(_)
        )));
        assert_eq!(
            session.shutdown(Duration::from_secs(2)).unwrap(),
            ShutdownResult::AlreadyStopped
        );
    }

    #[test]
    fn reconnect_is_nonblocking_rejects_duplicates_and_honors_shutdown() {
        let old = ScriptedStream::default();
        old.lock().eof = true;
        let (entered, connecting) = mpsc::sync_channel(1);
        let caller = thread::current().id();
        let session = from_stream_with_reconnector_test(
            Box::new(old),
            noop_session_event_notifier(),
            Some(Arc::new(move |cancelled| {
                assert_ne!(thread::current().id(), caller);
                entered.send(()).unwrap();
                while !cancelled.load(Ordering::Acquire) {
                    thread::sleep(POLL_INTERVAL);
                }
                Err(PersistentSessionError::new("cancelled while connecting"))
            })),
        )
        .unwrap();
        assert!(wait_for(|| session.reconnect_available()));
        session.try_reconnect().unwrap();
        connecting.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(matches!(session.lifecycle(), SessionLifecycle::Starting));
        assert!(!session.reconnect_available());
        assert!(session.try_reconnect().is_err());
        assert!(session.try_send_input(b"while connecting").is_err());
        assert_eq!(
            session.shutdown(Duration::from_secs(2)).unwrap(),
            ShutdownResult::Stopped
        );
        assert!(matches!(session.lifecycle(), SessionLifecycle::Stopped));
        assert!(!session.reconnect_available());
    }

    #[cfg(windows)]
    #[test]
    fn windows_reconnect_shutdown_cancels_a_busy_native_pipe_without_releasing_its_client() {
        use festerm_windows_security::named_pipe::{Pipe, PipeListener};
        let name = format!(
            r"\\.\pipe\festerm-reconnect-cancel-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let listener = PipeListener::bind(&name, true).unwrap();
        let _existing_client =
            Pipe::connect(&name, Duration::from_secs(1), &AtomicBool::new(false)).unwrap();
        let _occupied_server = listener.accept(&AtomicBool::new(false)).unwrap();
        let record: SessionRecord = serde_json::from_value(serde_json::json!({
            "pid": std::process::id(), "socket": name
        }))
        .unwrap();
        let old = ScriptedStream::default();
        old.lock().eof = true;
        let (entered, connecting) = mpsc::sync_channel(1);
        let session = from_stream_with_reconnector_test(
            Box::new(old),
            noop_session_event_notifier(),
            Some(Arc::new(move |cancelled| {
                entered.send(()).unwrap();
                connect_record_with_cancel(&record, cancelled)
            })),
        )
        .unwrap();
        assert!(wait_for(|| session.reconnect_available()));
        session.try_reconnect().unwrap();
        connecting.recv_timeout(Duration::from_secs(1)).unwrap();
        thread::sleep(2 * POLL_INTERVAL);
        assert!(matches!(session.lifecycle(), SessionLifecycle::Starting));
        assert_eq!(
            session.shutdown(Duration::from_secs(1)).unwrap(),
            ShutdownResult::Stopped
        );
        assert!(matches!(session.lifecycle(), SessionLifecycle::Stopped));
    }

    #[test]
    fn reconnect_request_does_not_wait_for_the_old_full_event_queue() {
        let old = ScriptedStream::default();
        for _ in 0..DEFAULT_EVENT_QUEUE_CAPACITY - 2 {
            old.queue_readable(b"old output".to_vec());
        }
        old.lock().eof = true;
        let session = from_stream_with_reconnector_test(
            Box::new(old),
            noop_session_event_notifier(),
            Some(Arc::new(|_| {
                Ok(connected_test(Box::new(ScriptedStream::default())))
            })),
        )
        .unwrap();
        assert!(wait_for(|| session.reconnect_available()));
        assert_eq!(
            session.metrics().event_queue_depth,
            DEFAULT_EVENT_QUEUE_CAPACITY
        );
        session.try_reconnect().unwrap();
        assert!(matches!(session.lifecycle(), SessionLifecycle::Starting));
        let mut output = Vec::new();
        let mut lifecycles = Vec::new();
        assert!(wait_for(|| {
            while let Ok(event) = session.try_recv_event() {
                match event {
                    SessionEvent::Output(bytes) => output.extend(bytes),
                    SessionEvent::Lifecycle(state) => lifecycles.push(state),
                    _ => {}
                }
            }
            lifecycles.len() == 5
        }));
        assert_eq!(
            output,
            b"old output".repeat(DEFAULT_EVENT_QUEUE_CAPACITY - 2)
        );
        assert!(matches!(
            lifecycles.as_slice(),
            [
                SessionLifecycle::Starting,
                SessionLifecycle::Running,
                SessionLifecycle::Disconnected(_),
                SessionLifecycle::Starting,
                SessionLifecycle::Running
            ]
        ));
        session.shutdown(Duration::from_secs(2)).unwrap();
    }

    #[test]
    fn reconnect_missing_daemon_reports_failure_without_starting_a_shell() {
        let old = ScriptedStream::default();
        old.lock().eof = true;
        let session = from_stream_with_reconnector_test(
            Box::new(old),
            noop_session_event_notifier(),
            Some(Arc::new(|_| {
                connect_existing_in_registry(&SessionRegistry::default(), "missing")
            })),
        )
        .unwrap();
        assert!(wait_for(|| session.reconnect_available()));
        session.try_reconnect().unwrap();
        assert!(wait_for(|| session.reconnect_available()));
        assert!(matches!(
            session.lifecycle(),
            SessionLifecycle::Disconnected(error) if error.message().contains("no locally running session named 'missing'")
        ));
        let events: Vec<_> = std::iter::from_fn(|| session.try_recv_event().ok()).collect();
        assert!(events.iter().any(|event| matches!(
            event,
            SessionEvent::Error(error) if error.message().contains("missing")
        )));
        assert_eq!(session.metrics().error_count, 1);
        session
            .shared
            .set_lifecycle(SessionLifecycle::Failed(SessionError::new(
                SessionErrorKind::Output,
                "failed attached transport",
            )));
        assert!(session.reconnect_available());
        session.try_reconnect().unwrap();
        assert!(wait_for(|| session.reconnect_available()));
        assert_eq!(session.metrics().error_count, 2);
    }

    #[test]
    fn unnamed_and_exited_sessions_do_not_offer_reconnect() {
        let old = ScriptedStream::default();
        old.lock().eof = true;
        let session =
            PersistentSession::from_stream(Box::new(old), noop_session_event_notifier()).unwrap();
        assert!(wait_for(|| matches!(
            session.lifecycle(),
            SessionLifecycle::Disconnected(_)
        )));
        assert!(!session.reconnect_available());
        assert!(session.try_reconnect().is_err());

        let old = ScriptedStream::default();
        old.queue_readable(EXITED_NOTICE_BYTES.to_vec());
        let session = from_stream_with_reconnector_test(
            Box::new(old),
            noop_session_event_notifier(),
            Some(Arc::new(|_| panic!("an exited shell must not reconnect"))),
        )
        .unwrap();
        assert!(wait_for(|| matches!(
            session.lifecycle(),
            SessionLifecycle::Exited(_)
        )));
        assert!(!session.reconnect_available());
        assert!(session.try_reconnect().is_err());
    }

    #[test]
    fn stalled_writes_keep_outbound_commands_bounded_and_ordered() {
        let stream = ScriptedStream::default();
        stream.lock().writes_blocked = true;
        let session =
            PersistentSession::from_stream(Box::new(stream.clone()), noop_session_event_notifier())
                .unwrap();
        let mut expected = Vec::new();
        let mut admitted = 0;
        for _ in 0..8 {
            while let Ok(()) = session.try_send_input(&[admitted as u8]) {
                expected.extend(input_frame(&[admitted as u8]));
                admitted += 1;
                assert!(
                    admitted <= 2 * DEFAULT_COMMAND_QUEUE_CAPACITY,
                    "the worker is hiding an unbounded backlog behind the bounded command channel"
                );
            }
            let attempts = stream.lock().write_attempts;
            assert!(wait_for(|| stream.lock().write_attempts > attempts));
        }
        stream.lock().writes_blocked = false;
        assert!(wait_for(|| stream.written() == expected));
        assert!(matches!(session.lifecycle(), SessionLifecycle::Running));
        session.shutdown(Duration::from_secs(2)).unwrap();
    }

    #[test]
    fn pending_resize_events_are_bounded_without_blocking_prior_input() {
        let stream = ScriptedStream::default();
        let session =
            PersistentSession::from_stream(Box::new(stream), noop_session_event_notifier())
                .unwrap();
        let size = TerminalSize::new(80, 24).unwrap();
        let mut pending: VecDeque<_> = (0..DEFAULT_EVENT_QUEUE_CAPACITY)
            .map(|_| SessionEvent::ResizeApplied(size))
            .collect();
        let mut outbound = OutboundFrames::new(1);
        outbound.push_input(b"before");
        outbound.push_resize(size);
        outbound.push_input(b"after");
        let mut wire = Vec::new();
        outbound
            .pump(&mut wire, &session.shared, &mut pending)
            .unwrap();
        assert_eq!(wire, input_frame(b"before"));
        assert_eq!(pending.len(), DEFAULT_EVENT_QUEUE_CAPACITY);
        assert_eq!(outbound.frames.len(), 2);

        pending.pop_front();
        outbound
            .pump(&mut wire, &session.shared, &mut pending)
            .unwrap();
        assert_eq!(pending.len(), DEFAULT_EVENT_QUEUE_CAPACITY);
        assert!(outbound.is_empty());
        assert_eq!(
            wire,
            [
                input_frame(b"before"),
                encode_frame(FRAME_RESIZE, &encode_resize(size)),
                input_frame(b"after"),
            ]
            .concat()
        );
        session.shutdown(Duration::from_secs(2)).unwrap();
    }

    #[test]
    fn maximum_output_frame_can_share_a_read_with_the_following_frame() {
        let mut wire = encode_server_output_frame(&vec![b'x'; MAX_FRAME_BYTES]);
        wire.extend(encode_server_output_frame(b"tail"));
        wire.extend(encode_server_exited_frame());
        let mut parser = ServerFrameParser::default();
        let mut output = Vec::new();
        let mut exited = false;
        for chunk in wire.chunks(4096) {
            parser.push(chunk).unwrap();
            while let Some(event) = parser.next_event().unwrap() {
                match event {
                    ServerFrameEvent::Output(bytes) => output.extend(bytes),
                    ServerFrameEvent::Exited => exited = true,
                    _ => panic!("unexpected frame"),
                }
            }
        }
        assert_eq!(output.len(), MAX_FRAME_BYTES + 4);
        assert!(output[..MAX_FRAME_BYTES].iter().all(|byte| *byte == b'x'));
        assert_eq!(&output[MAX_FRAME_BYTES..], b"tail");
        assert!(exited);
        assert!(parser.close().unwrap().is_none());
    }

    #[test]
    fn shutdown_and_drop_remain_responsive_when_outbound_and_commands_are_full() {
        for drop_session in [false, true] {
            let stream = ScriptedStream::default();
            stream.lock().writes_blocked = true;
            let session = PersistentSession::from_stream(
                Box::new(stream.clone()),
                noop_session_event_notifier(),
            )
            .unwrap();
            let mut admitted = 0;
            assert!(wait_for(|| {
                while session.try_send_input(b"x").is_ok() {
                    admitted += 1;
                    assert!(admitted <= 2 * DEFAULT_COMMAND_QUEUE_CAPACITY);
                }
                admitted == 2 * DEFAULT_COMMAND_QUEUE_CAPACITY
            }));
            if drop_session {
                let shared = Arc::clone(&session.shared);
                drop(session);
                assert!(wait_for(|| matches!(
                    shared.lifecycle(),
                    SessionLifecycle::Stopped
                )));
            } else {
                assert_eq!(
                    session.shutdown(Duration::from_secs(2)).unwrap(),
                    ShutdownResult::Stopped
                );
            }
        }
    }

    #[test]
    fn large_outbound_frames_yield_between_bounded_write_batches() {
        let session = PersistentSession::from_stream(
            Box::new(ScriptedStream::default()),
            noop_session_event_notifier(),
        )
        .unwrap();
        let mut outbound = OutboundFrames::default();
        outbound.push_input(&vec![b'x'; MAX_IO_CHUNK_BYTES]);
        outbound.push_input(b"later");
        let mut wire = Vec::new();
        let mut events = VecDeque::new();
        outbound
            .pump(&mut wire, &session.shared, &mut events)
            .unwrap();
        assert_eq!(wire.len(), MAX_IO_CHUNK_BYTES);
        assert_eq!(outbound.frames.len(), 2);
        outbound
            .pump(&mut wire, &session.shared, &mut events)
            .unwrap();
        assert!(outbound.is_empty());
        assert_eq!(
            wire,
            [
                input_frame(&vec![b'x'; MAX_IO_CHUNK_BYTES]),
                input_frame(b"later")
            ]
            .concat()
        );
        session.shutdown(Duration::from_secs(2)).unwrap();
    }

    /// The transport carries a write timeout so a wedged daemon cannot pin the
    /// worker forever, but a timeout means the daemon is busy - usually
    /// because it is trying to hand us output we have not read yet. Treating
    /// it as a transport failure ended the worker, dropped the command
    /// channel, and left the session unable to accept another keystroke: the
    /// interrupt appeared to land and then the terminal went deaf.
    #[test]
    fn a_write_timeout_is_backpressure_rather_than_a_dead_session() {
        let stream = ScriptedStream::default();
        stream.script_writes([
            Err(io::ErrorKind::TimedOut),
            Err(io::ErrorKind::TimedOut),
            Err(io::ErrorKind::WouldBlock),
        ]);
        let session =
            PersistentSession::from_stream(Box::new(stream.clone()), noop_session_event_notifier())
                .expect("the worker should start");

        session.try_send_input(b"\x03").expect("input is accepted");
        assert!(
            wait_for(|| stream.written() == input_frame(b"\x03")),
            "the interrupt never reached the daemon; the wire carries {:?}",
            stream.written()
        );

        // The session has to still be usable afterwards, which is the half the
        // user actually notices.
        session
            .try_send_input(b"later")
            .expect("the session still accepts input");
        let expected = [input_frame(b"\x03"), input_frame(b"later")].concat();
        assert!(
            wait_for(|| stream.written() == expected),
            "input sent after the timeout was lost; the wire carries {:?}",
            stream.written()
        );
        assert!(
            matches!(session.lifecycle(), SessionLifecycle::Running),
            "a write timeout disconnected the session: {:?}",
            session.lifecycle()
        );
    }

    /// A frame used to be written field by field with `write_all`, which
    /// cannot report how much it wrote. A write that stopped part way through
    /// therefore left a partial frame on the wire with no way to resume it, so
    /// a retry would either repeat bytes the daemon already had or drop the
    /// rest of the frame.
    #[test]
    fn a_partially_written_frame_resumes_without_repeating_bytes() {
        let stream = ScriptedStream::default();
        stream.script_writes([
            Ok(3),
            Err(io::ErrorKind::TimedOut),
            Ok(2),
            Err(io::ErrorKind::WouldBlock),
            Ok(1),
        ]);
        let session =
            PersistentSession::from_stream(Box::new(stream.clone()), noop_session_event_notifier())
                .expect("the worker should start");

        session
            .try_send_input(b"interrupt")
            .expect("input accepted");
        let expected = input_frame(b"interrupt");
        assert!(
            wait_for(|| stream.written() == expected),
            "the resumed frame is not byte-for-byte the original; the wire carries {:?}",
            stream.written()
        );
    }

    /// The worker is the only thread that can write input, so parking it until
    /// the GUI drains output means the interrupt the user is trying to send is
    /// queued behind the very flood they are trying to stop. `dir /s` on a
    /// large tree fills the event queue for seconds at a time.
    #[test]
    fn input_reaches_the_daemon_while_the_application_is_behind_on_output() {
        let stream = ScriptedStream::default();
        // Far more output than the application's event queue can hold, and
        // nothing in this test ever drains it.
        for _ in 0..(DEFAULT_EVENT_QUEUE_CAPACITY * 4) {
            stream.queue_readable(vec![b'x'; 512]);
        }
        let session =
            PersistentSession::from_stream(Box::new(stream.clone()), noop_session_event_notifier())
                .expect("the worker should start");

        assert!(
            wait_for(|| session.metrics().event_queue_depth >= DEFAULT_EVENT_QUEUE_CAPACITY),
            "the event queue never filled, so this is not testing a backed-up application"
        );

        session.try_send_input(b"\x03").expect("input is accepted");
        assert!(
            wait_for(|| stream.written() == input_frame(b"\x03")),
            "the interrupt never reached the daemon while output was backed up; \
             the wire carries {:?}",
            stream.written()
        );
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn constrained_recovery_preflights_history_without_truncating_local_state() {
        let mut terminal = Terminal::with_scrollback_limit(
            festerm_core::Dimensions::new(8, 2).unwrap(),
            1024 * 1024,
        )
        .unwrap();
        terminal.ingest("owned line\r\n".repeat(200).as_bytes());
        let charged = terminal.scrollback_stats().charged_bytes();
        assert!(charged > 1024);
        let error = encode_recovery_snapshot_with_limit(&terminal, 1024).unwrap_err();
        assert!(error.to_string().contains("retained history exceeds"));
        assert_eq!(terminal.scrollback_stats().charged_bytes(), charged);
        assert!(encode_recovery_snapshot(&terminal).is_ok());
    }
    use std::os::unix::net::UnixStream;

    fn connected_test(stream: Box<dyn SessionStream>) -> ConnectedSession {
        ConnectedSession {
            stream,
            protocol_version: 1,
            snapshot_schema_version: LEGACY_RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            identity: None,
            local_root: None,
        }
    }

    fn from_stream_with_reconnector_test(
        stream: Box<dyn SessionStream>,
        notifier: Arc<dyn SessionEventNotifier>,
        reconnector: Option<Arc<Reconnector>>,
    ) -> Result<PersistentSession, PersistentSessionError> {
        PersistentSession::from_stream_with_reconnector(
            connected_test(stream),
            notifier,
            reconnector,
        )
    }

    #[test]
    fn failed_initial_wire_adoption_does_not_drain_stolen_notice() {
        struct PausedAdoptionWrite {
            stream: UnixStream,
            barrier: Option<(mpsc::SyncSender<()>, mpsc::Receiver<()>)>,
        }
        impl Read for PausedAdoptionWrite {
            fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
                self.stream.read(bytes)
            }
        }
        impl Write for PausedAdoptionWrite {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                if let Some((paused, resume)) = self.barrier.take() {
                    assert_eq!(bytes, encode_frame(FRAME_RECOVERY_ADOPTED, &[]));
                    paused.send(()).unwrap();
                    resume.recv_timeout(Duration::from_secs(5)).unwrap();
                }
                self.stream.write(bytes)
            }
            fn flush(&mut self) -> io::Result<()> {
                self.stream.flush()
            }
        }
        let (client, mut server) = UnixStream::pair().unwrap();
        client.set_read_timeout(Some(POLL_INTERVAL)).unwrap();
        client.set_write_timeout(Some(WRITE_TIMEOUT)).unwrap();
        let (paused_tx, paused_rx) = mpsc::sync_channel(1);
        let (resume_tx, resume_rx) = mpsc::sync_channel(1);
        let terminal = Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap()).unwrap();
        server
            .set_write_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let server_thread = thread::spawn(move || {
            server
                .write_all(&encode_recovery_snapshot(&terminal).unwrap())
                .unwrap();
            paused_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            server.write_all(&encode_server_stolen_frame()).unwrap();
            server.flush().unwrap();
            drop(server);
            resume_tx.send(()).unwrap();
        });
        let session = PersistentSession::from_stream_with_protocol(
            Box::new(PausedAdoptionWrite {
                stream: client,
                barrier: Some((paused_tx, resume_rx)),
            }),
            noop_session_event_notifier(),
            None,
            PROTOCOL_VERSION,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
        )
        .unwrap();
        wait_for_lifecycle(&session, |state| matches!(state, SessionLifecycle::Running));
        assert!(session.take_recovered_terminal().is_some());
        server_thread.join().unwrap();
        let lifecycle = wait_for_lifecycle(&session, |state| {
            matches!(state, SessionLifecycle::Disconnected(_))
        });
        let SessionLifecycle::Disconnected(error) = lifecycle else {
            unreachable!()
        };
        assert_eq!(error.kind(), SessionErrorKind::Input);
        assert!(error
            .message()
            .starts_with("persistent-session transport failed:"));
        assert_ne!(error.message(), DISPLACED_REASON);
    }

    #[test]
    fn queued_input_observes_stolen_notice_before_peer_close_write_failure() {
        let (error, output) = queued_input_after_peer_close(encode_server_stolen_frame());
        assert_eq!(error.message(), DISPLACED_REASON);
        assert!(output.is_empty());
    }

    #[test]
    fn queued_input_preserves_output_before_stolen_peer_close() {
        let (error, output) = queued_input_after_peer_close(
            [
                encode_server_output_frame(b"before displacement"),
                encode_server_stolen_frame(),
            ]
            .concat(),
        );
        assert_eq!(error.message(), DISPLACED_REASON);
        assert_eq!(output, b"before displacement");
    }

    #[test]
    fn queued_input_peer_close_without_valid_stolen_preserves_write_error() {
        let mut invalid_payload = encode_server_stolen_frame();
        invalid_payload[8] = 1;
        invalid_payload.push(0);
        for wire in [
            Vec::new(),
            encode_server_stolen_frame()[..8].to_vec(),
            invalid_payload,
            b"invalid frame".to_vec(),
            encode_server_output_frame(b"not a displacement"),
            encode_server_exited_frame(),
        ] {
            let (error, _) = queued_input_after_peer_close(wire);
            assert_eq!(error.kind(), SessionErrorKind::Input);
            assert!(error
                .message()
                .starts_with("persistent-session transport failed:"));
            assert_ne!(error.message(), DISPLACED_REASON);
        }
    }

    #[test]
    fn failed_write_notice_drain_respects_bytes_events_cancel_and_deadline() {
        let (client, _peer) = UnixStream::pair().unwrap();
        client.set_read_timeout(Some(POLL_INTERVAL)).unwrap();
        client.set_write_timeout(Some(WRITE_TIMEOUT)).unwrap();
        let session =
            PersistentSession::from_stream(Box::new(client), noop_session_event_notifier())
                .unwrap();
        let mut events = VecDeque::new();
        let mut parser = ServerFrameParser::default();
        let mut oversized = [
            encode_server_output_frame(&vec![b'x'; MAX_FRAME_BYTES]),
            encode_server_output_frame(&vec![b'y'; MAX_FRAME_BYTES]),
            encode_server_stolen_frame(),
        ]
        .concat();
        let mut stream = io::Cursor::new(std::mem::take(&mut oversized));
        assert!(!read_stolen_after_write_failure(
            &mut stream,
            &mut parser,
            &mut events,
            &session.shared
        ));
        assert!(stream.position() as usize <= 2 * (MAX_FRAME_BYTES + SERVER_FRAME_HEADER_BYTES));

        let mut events: VecDeque<_> = (0..DEFAULT_EVENT_QUEUE_CAPACITY)
            .map(|_| SessionEvent::Output(b"retained".to_vec()))
            .collect();
        let mut parser = ServerFrameParser::default();
        parser
            .push(
                &[
                    encode_server_output_frame(b"cannot skip"),
                    encode_server_stolen_frame(),
                ]
                .concat(),
            )
            .unwrap();
        let mut stream = io::Cursor::new(Vec::new());
        assert!(!read_stolen_after_write_failure(
            &mut stream,
            &mut parser,
            &mut events,
            &session.shared
        ));
        assert_eq!(events.len(), DEFAULT_EVENT_QUEUE_CAPACITY);
        assert!(events
            .iter()
            .all(|event| matches!(event, SessionEvent::Output(bytes) if bytes == b"retained")));

        struct SlowRead {
            calls: usize,
        }
        impl Read for SlowRead {
            fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
                self.calls += 1;
                thread::sleep(POLL_INTERVAL * 2);
                let frame = encode_server_stolen_frame();
                bytes[..frame.len()].copy_from_slice(&frame);
                Ok(frame.len())
            }
        }
        impl Write for SlowRead {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                unreachable!()
            }
            fn flush(&mut self) -> io::Result<()> {
                unreachable!()
            }
        }
        let mut slow = SlowRead { calls: 0 };
        assert!(!read_stolen_after_write_failure(
            &mut slow,
            &mut ServerFrameParser::default(),
            &mut VecDeque::new(),
            &session.shared
        ));
        assert_eq!(slow.calls, 1, "an expired drain never starts another read");

        session.shared.cancelled.store(true, Ordering::Release);
        let mut stream = io::Cursor::new(encode_server_stolen_frame());
        assert!(!read_stolen_after_write_failure(
            &mut stream,
            &mut ServerFrameParser::default(),
            &mut VecDeque::new(),
            &session.shared
        ));
        assert_eq!(stream.position(), 0, "cancellation reads no more bytes");
    }

    fn queued_input_after_peer_close(wire: Vec<u8>) -> (SessionError, Vec<u8>) {
        let (client, mut server) = UnixStream::pair().unwrap();
        client.set_read_timeout(Some(POLL_INTERVAL)).unwrap();
        client.set_write_timeout(Some(WRITE_TIMEOUT)).unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let terminal = Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap()).unwrap();
        let (adopted_tx, adopted_rx) = mpsc::sync_channel(1);
        let (close_tx, close_rx) = mpsc::sync_channel(1);
        let (closed_tx, closed_rx) = mpsc::sync_channel(1);
        let server_thread = thread::spawn(move || {
            server
                .write_all(&encode_recovery_snapshot(&terminal).unwrap())
                .unwrap();
            assert_eq!(read_frame(&mut server).0, FRAME_RECOVERY_ADOPTED);
            adopted_tx.send(()).unwrap();
            close_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            server.write_all(&wire).unwrap();
            server.flush().unwrap();
            drop(server);
            closed_tx.send(()).unwrap();
        });
        let session = PersistentSession::from_stream_with_protocol(
            Box::new(client),
            noop_session_event_notifier(),
            None,
            PROTOCOL_VERSION,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
        )
        .unwrap();
        wait_for_lifecycle(&session, |state| matches!(state, SessionLifecycle::Running));
        assert!(session.take_recovered_terminal().is_some());
        adopted_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let (paused_tx, paused_rx) = mpsc::sync_channel(1);
        let (resume_tx, resume_rx) = mpsc::sync_channel(1);
        *session.shared.before_command_drain.lock().unwrap() = Some(Box::new(move || {
            paused_tx.send(()).unwrap();
            resume_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        }));
        paused_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        session
            .try_send_input(b"queued before displacement")
            .unwrap();
        close_tx.send(()).unwrap();
        closed_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        resume_tx.send(()).unwrap();
        server_thread.join().unwrap();
        let mut output = Vec::new();
        let lifecycle = wait_for_lifecycle_with_output(&session, &mut output, |state| {
            matches!(state, SessionLifecycle::Disconnected(_))
        });
        let SessionLifecycle::Disconnected(error) = lifecycle else {
            unreachable!()
        };
        assert_eq!(
            session.metrics().input_bytes,
            0,
            "failed input is never replayed"
        );
        (error, output)
    }

    #[test]
    fn protocol_v2_delivers_a_recovered_terminal_before_live_output() {
        let (client, mut server) = UnixStream::pair().unwrap();
        client.set_read_timeout(Some(POLL_INTERVAL)).unwrap();
        client.set_write_timeout(Some(WRITE_TIMEOUT)).unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut expected = Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap()).unwrap();
        expected.ingest(b"\x1b[?1049hRECOVERED");
        let expected = expected.recovery_clone();
        let snapshot = encode_recovery_snapshot(&expected).unwrap();
        let server_thread = thread::spawn(move || {
            server.write_all(&snapshot).unwrap();
            let adopted = read_frame(&mut server);
            assert_eq!(adopted.0, FRAME_RECOVERY_ADOPTED);
            server
                .write_all(&encode_server_output_frame(b"live output"))
                .unwrap();
            server.write_all(&encode_server_exited_frame()).unwrap();
        });

        let session = PersistentSession::from_stream_with_protocol(
            Box::new(client),
            noop_session_event_notifier(),
            None,
            2,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
        )
        .unwrap();
        wait_for_lifecycle(&session, |state| matches!(state, SessionLifecycle::Running));
        assert_eq!(session.take_recovered_terminal(), Some(expected.clone()));
        assert!(session.take_recovered_terminal().is_none());

        let mut output = Vec::new();
        wait_for_lifecycle_with_output(&session, &mut output, |state| {
            matches!(state, SessionLifecycle::Exited(_))
        });
        assert_eq!(output, b"live output");
        server_thread.join().unwrap();
    }

    #[test]
    fn protocol_v2_withholds_live_output_until_recovery_is_adopted() {
        let (client, mut server) = UnixStream::pair().unwrap();
        client.set_read_timeout(Some(POLL_INTERVAL)).unwrap();
        client.set_write_timeout(Some(WRITE_TIMEOUT)).unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let expected = Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap()).unwrap();
        let snapshot = encode_recovery_snapshot(&expected).unwrap();
        let server_thread = thread::spawn(move || {
            server.write_all(&snapshot).unwrap();
            server
                .write_all(&encode_server_output_frame(b"pending"))
                .unwrap();
            let adopted = read_frame(&mut server);
            assert_eq!(adopted.0, FRAME_RECOVERY_ADOPTED);
            server.write_all(&encode_server_exited_frame()).unwrap();
        });

        let session = PersistentSession::from_stream_with_protocol(
            Box::new(client),
            noop_session_event_notifier(),
            None,
            2,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
        )
        .unwrap();
        wait_for_lifecycle(&session, |state| matches!(state, SessionLifecycle::Running));
        thread::sleep(POLL_INTERVAL * 2);
        assert!(matches!(
            session.try_recv_event(),
            Err(SessionTryReceiveError::Empty)
        ));
        assert!(session.take_recovered_terminal().is_some());
        let mut output = Vec::new();
        wait_for_lifecycle_with_output(&session, &mut output, |state| {
            matches!(state, SessionLifecycle::Exited(_))
        });
        assert_eq!(output, b"pending");
        server_thread.join().unwrap();
    }

    #[test]
    fn protocol_v2_blocks_resize_until_recovered_terminal_is_adopted() {
        let (client, mut server) = UnixStream::pair().unwrap();
        client.set_read_timeout(Some(POLL_INTERVAL)).unwrap();
        client.set_write_timeout(Some(WRITE_TIMEOUT)).unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut expected = Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap()).unwrap();
        expected.ingest(b"recovered");
        let expected = expected.recovery_clone();
        let snapshot = encode_recovery_snapshot(&expected).unwrap();
        let size = TerminalSize::new(90, 30).unwrap();
        let server_thread = thread::spawn(move || {
            server.write_all(&snapshot).unwrap();
            let adopted = read_frame(&mut server);
            assert_eq!(adopted.0, FRAME_RECOVERY_ADOPTED);
            let resize = read_frame(&mut server);
            assert_eq!(resize.0, FRAME_RESIZE);
            assert_eq!(resize.1, encode_resize(size));
        });

        let session = PersistentSession::from_stream_with_protocol(
            Box::new(client),
            noop_session_event_notifier(),
            None,
            2,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
        )
        .unwrap();
        wait_for_lifecycle(&session, |state| matches!(state, SessionLifecycle::Running));
        assert!(matches!(
            session.try_resize(size),
            Err(SessionSendError::Full {
                operation: SessionOperation::Resize,
                ..
            })
        ));
        assert_eq!(session.take_recovered_terminal(), Some(expected));
        session.try_resize(size).unwrap();
        server_thread.join().unwrap();
    }

    #[test]
    fn native_socket_eof_allows_manual_resume_on_the_same_session() {
        let (old_client, old_server) = UnixStream::pair().unwrap();
        let (new_client, mut new_server) = UnixStream::pair().unwrap();
        for socket in [&old_client, &new_client, &new_server] {
            socket.set_read_timeout(Some(POLL_INTERVAL)).unwrap();
            socket.set_write_timeout(Some(WRITE_TIMEOUT)).unwrap();
        }
        new_server
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let replacement = Mutex::new(Some(new_client));
        let session = from_stream_with_reconnector_test(
            Box::new(old_client),
            noop_session_event_notifier(),
            Some(Arc::new(move |_| {
                Ok(connected_test(Box::new(
                    replacement.lock().unwrap().take().unwrap(),
                )))
            })),
        )
        .unwrap();
        let id = session.id();
        wait_for_lifecycle(&session, |state| matches!(state, SessionLifecycle::Running));
        drop(old_server);
        wait_for_lifecycle(&session, |state| {
            matches!(state, SessionLifecycle::Disconnected(_))
        });
        assert!(session.reconnect_available());
        session.try_reconnect().unwrap();
        wait_for_lifecycle(&session, |state| {
            matches!(state, SessionLifecycle::Starting)
        });
        wait_for_lifecycle(&session, |state| matches!(state, SessionLifecycle::Running));
        assert_eq!(session.id(), id);
        session.try_send_input(b"fresh native input").unwrap();
        assert_eq!(
            read_frame(&mut new_server),
            (FRAME_INPUT, b"fresh native input".to_vec())
        );
        new_server.write_all(b"resumed output").unwrap();
        new_server.write_all(EXITED_NOTICE_BYTES).unwrap();
        let mut output = Vec::new();
        wait_for_lifecycle_with_output(&session, &mut output, |state| {
            matches!(state, SessionLifecycle::Exited(_))
        });
        assert_eq!(output, b"resumed output");
        assert!(!session.reconnect_available());
    }

    #[test]
    fn session_backend_forwards_input_resize_output_and_takeover() {
        let (client, mut server) = UnixStream::pair().unwrap();
        client.set_read_timeout(Some(POLL_INTERVAL)).unwrap();
        client.set_write_timeout(Some(WRITE_TIMEOUT)).unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let server_thread = thread::spawn(move || {
            let input = read_frame(&mut server);
            assert_eq!(input.0, FRAME_INPUT);
            assert_eq!(input.1, b"typed");

            let resize = read_frame(&mut server);
            assert_eq!(resize.0, FRAME_RESIZE);
            assert_eq!(
                resize.1,
                [120u16, 40, 1200, 800]
                    .into_iter()
                    .flat_map(u16::to_be_bytes)
                    .collect::<Vec<_>>()
            );

            server.write_all(b"shell output").unwrap();
            server.write_all(&STOLEN_NOTICE_BYTES[..17]).unwrap();
            thread::sleep(POLL_INTERVAL);
            server.write_all(&STOLEN_NOTICE_BYTES[17..]).unwrap();
            server.flush().unwrap();
        });

        let session =
            PersistentSession::from_stream(Box::new(client), noop_session_event_notifier())
                .unwrap();
        wait_for_lifecycle(&session, |lifecycle| {
            matches!(lifecycle, SessionLifecycle::Running)
        });
        session.try_send_input(b"typed").unwrap();
        session
            .try_resize(TerminalSize::with_pixels(120, 40, 1200, 800).unwrap())
            .unwrap();

        let mut output = Vec::new();
        let lifecycle = wait_for_lifecycle_with_output(&session, &mut output, |lifecycle| {
            matches!(lifecycle, SessionLifecycle::Disconnected(_))
        });
        assert_eq!(output, b"shell output");
        let SessionLifecycle::Disconnected(error) = lifecycle else {
            unreachable!()
        };
        assert!(error.message().contains("another client"));
        server_thread.join().unwrap();
    }

    #[test]
    fn session_backend_forwards_recovery_sync_commands() {
        let (client, mut server) = UnixStream::pair().unwrap();
        client.set_read_timeout(Some(POLL_INTERVAL)).unwrap();
        client.set_write_timeout(Some(WRITE_TIMEOUT)).unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let scheme = festerm_core::ColorScheme::new(
            festerm_core::Rgb::new(1, 2, 3),
            festerm_core::Rgb::new(4, 5, 6),
            festerm_core::Rgb::new(7, 8, 9),
            [festerm_core::Rgb::new(10, 11, 12); 16],
        );
        let snapshot = encode_recovery_snapshot(
            &Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap()).unwrap(),
        )
        .unwrap();
        let server_thread = thread::spawn(move || {
            server.write_all(&snapshot).unwrap();
            let adopted = read_frame(&mut server);
            assert_eq!(adopted.0, FRAME_RECOVERY_ADOPTED);
            let scrollback = read_frame(&mut server);
            assert_eq!(scrollback.0, FRAME_RECOVERY_SYNC);
            assert_eq!(
                bincode::deserialize::<RecoverySyncCommand>(&scrollback.1).unwrap(),
                RecoverySyncCommand::SetScrollbackLimit { limit_bytes: 1024 }
            );

            let colors = read_frame(&mut server);
            assert_eq!(colors.0, FRAME_RECOVERY_SYNC);
            assert_eq!(
                bincode::deserialize::<RecoverySyncCommand>(&colors.1).unwrap(),
                RecoverySyncCommand::SetColorScheme(scheme)
            );

            let clear = read_frame(&mut server);
            assert_eq!(clear.0, FRAME_RECOVERY_SYNC);
            assert_eq!(
                bincode::deserialize::<RecoverySyncCommand>(&clear.1).unwrap(),
                RecoverySyncCommand::MirrorBytes(b"\x1b[2J\x1b[3J\x1b[H".to_vec())
            );

            let reset = read_frame(&mut server);
            assert_eq!(reset.0, FRAME_RECOVERY_SYNC);
            assert_eq!(
                bincode::deserialize::<RecoverySyncCommand>(&reset.1).unwrap(),
                RecoverySyncCommand::ResetToInitialState
            );
        });

        let session = PersistentSession::from_stream_with_protocol(
            Box::new(client),
            noop_session_event_notifier(),
            None,
            2,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
        )
        .unwrap();
        wait_for_lifecycle(&session, |lifecycle| {
            matches!(lifecycle, SessionLifecycle::Running)
        });
        assert!(session.take_recovered_terminal().is_some());
        session.sync_recovery_scrollback_limit(1024).unwrap();
        session.sync_recovery_color_scheme(scheme).unwrap();
        session
            .sync_recovery_bytes(b"\x1b[2J\x1b[3J\x1b[H")
            .unwrap();
        session.sync_recovery_reset().unwrap();
        assert!(matches!(
            wait_for_lifecycle(&session, |lifecycle| {
                matches!(lifecycle, SessionLifecycle::Disconnected(_))
            }),
            SessionLifecycle::Disconnected(_)
        ));
        server_thread.join().unwrap();
    }

    #[test]
    fn session_backend_distinguishes_shell_exit_from_transport_loss() {
        let (client, mut server) = UnixStream::pair().unwrap();
        client.set_read_timeout(Some(POLL_INTERVAL)).unwrap();
        client.set_write_timeout(Some(WRITE_TIMEOUT)).unwrap();
        let session =
            PersistentSession::from_stream(Box::new(client), noop_session_event_notifier())
                .unwrap();
        wait_for_lifecycle(&session, |lifecycle| {
            matches!(lifecycle, SessionLifecycle::Running)
        });
        server.write_all(EXITED_NOTICE_BYTES).unwrap();
        server.flush().unwrap();
        assert!(matches!(
            wait_for_lifecycle(&session, SessionLifecycle::is_terminal),
            SessionLifecycle::Exited(exit) if exit.success()
        ));
    }

    #[test]
    fn recovered_terminal_keeps_bounded_history_snapshot_semantics() {
        let mut terminal = Terminal::new(festerm_core::Dimensions::new(4, 2).unwrap()).unwrap();
        terminal.ingest("\r\nalpha\r\n\r\nbeta\r\ne\u{301}nd".as_bytes());
        let expected = terminal.bounded_text_snapshot(100, 10, 20).unwrap();
        let wire = encode_recovery_snapshot(&terminal).unwrap();
        let recovered = read_attach_recovery_terminal(
            &mut io::Cursor::new(wire),
            2,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            Instant::now() + Duration::from_secs(1),
        )
        .unwrap()
        .unwrap();
        let snapshot = recovered.bounded_text_snapshot(100, 10, 20).unwrap();
        assert_eq!(snapshot, expected);
        assert_eq!(snapshot.text(), "\nalpha\n\nbeta\ne\u{301}nd");
        assert!(recovered.bounded_text_snapshot(4, 10, 20).is_err());
        terminal.ingest(b"new output");
        assert_eq!(
            snapshot,
            recovered.bounded_text_snapshot(100, 10, 20).unwrap()
        );
    }

    fn read_recovery_snapshot_for_test(terminal: &Terminal) -> Terminal {
        let wire = encode_recovery_snapshot(terminal).unwrap();
        read_attach_recovery_terminal(
            &mut io::Cursor::new(wire),
            2,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            Instant::now() + Duration::from_secs(1),
        )
        .unwrap()
        .unwrap()
    }

    fn assert_recovery_equivalent(left: &Terminal, right: &Terminal) {
        assert_eq!(left.scrollback_stats(), right.scrollback_stats());
        assert_eq!(
            left.bounded_text_snapshot(64 * 1024, 256, 4096).unwrap(),
            right.bounded_text_snapshot(64 * 1024, 256, 4096).unwrap()
        );
        for row in 0..left.dimensions().rows() {
            assert_eq!(left.row_text(row), right.row_text(row));
        }
    }

    #[test]
    fn recovered_terminal_preserves_history_accounting_after_future_growth() {
        let dimensions = festerm_core::Dimensions::new(6, 3).unwrap();
        let mut continuous = Terminal::with_scrollback_limit(dimensions, 16 * 1024).unwrap();
        let long_grapheme = format!("e{}", "\u{301}".repeat(80));
        continuous.ingest(
            format!(
                "alpha\r\n\
                 \x1b]8;;https://example.invalid/recovery/accounting/long-target\x1b\\LINK\x1b]8;;\x1b\\\r\n\
                 {long_grapheme}\r\n\
                 {}",
                "softwrapped-open-line-".repeat(12)
            )
            .as_bytes(),
        );

        let mut recovered = read_recovery_snapshot_for_test(&continuous);
        assert_recovery_equivalent(&continuous, &recovered);

        for terminal in [&mut continuous, &mut recovered] {
            terminal.ingest(b"-continued\r\npost-recovery\r\n");
            terminal
                .resize(festerm_core::Dimensions::new(4, 4).unwrap())
                .unwrap();
            terminal.set_scrollback_limit(3 * 1024);
            terminal.ingest("evict-\u{1f642}-".repeat(300).as_bytes());
        }

        assert_recovery_equivalent(&continuous, &recovered);
        assert!(
            continuous.scrollback_stats().evicted_lines() > 0
                || continuous.scrollback_stats().oversize_lines() > 0,
            "the follow-up writes should exercise bounded-history eviction"
        );
        assert_recovery_equivalent(&continuous, &read_recovery_snapshot_for_test(&continuous));
    }

    #[test]
    fn recovered_terminal_preserves_recycled_hard_line_evictions() {
        let dimensions = festerm_core::Dimensions::new(80, 3).unwrap();
        let mut continuous = Terminal::with_scrollback_limit(dimensions, 2048).unwrap();
        for index in 0..100 {
            continuous.ingest(format!("row-{index}\r\n").as_bytes());
        }
        assert!(continuous.scrollback_stats().evicted_lines() > 0);
        let mut recovered = read_recovery_snapshot_for_test(&continuous);
        assert_recovery_equivalent(&continuous, &recovered);

        for index in 100..200 {
            let row = format!("row-{index}\r\n");
            continuous.ingest(row.as_bytes());
            recovered.ingest(row.as_bytes());
        }

        assert_recovery_equivalent(&continuous, &recovered);
        assert_eq!(continuous.recovery_clone(), recovered.recovery_clone());
        assert_recovery_equivalent(&continuous, &read_recovery_snapshot_for_test(&continuous));
    }

    #[test]
    fn recovered_terminal_reuses_evicted_cell_storage() {
        let dimensions = festerm_core::Dimensions::new(80, 3).unwrap();
        let mut continuous = Terminal::with_scrollback_limit(dimensions, 4096).unwrap();
        for _ in 0..100 {
            continuous.ingest(b"row\r\n");
        }
        assert!(continuous.scrollback_stats().evicted_lines() > 0);
        let mut recovered = read_recovery_snapshot_for_test(&continuous);
        assert_recovery_equivalent(&continuous, &recovered);

        for terminal in [&mut continuous, &mut recovered] {
            let old_cells = terminal.scrollback_lines().next().unwrap().cells().as_ptr();
            let before = terminal.scrollback_stats();
            terminal.ingest(b"row\r\n");
            assert_eq!(
                terminal.scrollback_lines().last().unwrap().cells().as_ptr(),
                old_cells
            );
            assert_eq!(
                terminal.scrollback_stats().evicted_lines(),
                before.evicted_lines() + 1
            );
        }

        assert_recovery_equivalent(&continuous, &recovered);
        assert_eq!(continuous.recovery_clone(), recovered.recovery_clone());
        assert_recovery_equivalent(&continuous, &read_recovery_snapshot_for_test(&continuous));
    }

    #[test]
    fn repeated_recovery_preserves_history_during_bounded_terminal_churn() {
        let mut continuous =
            Terminal::with_scrollback_limit(festerm_core::Dimensions::new(7, 3).unwrap(), 2048)
                .unwrap();
        let mut recovered = read_recovery_snapshot_for_test(&continuous);
        for step in 0..128 {
            for terminal in [&mut continuous, &mut recovered] {
                match step % 8 {
                    0 => {
                        terminal.ingest("line-\u{1f642}-e\u{301}\r\n".repeat(7).as_bytes());
                    }
                    1 => {
                        terminal.ingest(b"\x1b[?1049hmenu");
                    }
                    2 => {
                        terminal
                            .resize(
                                festerm_core::Dimensions::new(2 + step % 13, 2 + step % 5).unwrap(),
                            )
                            .unwrap();
                    }
                    3 => {
                        terminal.ingest(b"\x1b[?1049l");
                    }
                    4 => {
                        terminal.ingest(b"\x1b]8;;https://example.invalid/");
                    }
                    5 => {
                        terminal.ingest(b"path\x1b\\link\x1b]8;;\x1b\\");
                    }
                    6 => {
                        terminal.set_scrollback_limit(1024 * (1 + step % 4));
                    }
                    _ => {
                        terminal.ingest("longwrap".repeat(50).as_bytes());
                    }
                }
            }
            recovered = read_recovery_snapshot_for_test(&recovered);
            assert_eq!(
                continuous.recovery_clone(),
                recovered.recovery_clone(),
                "step {step}"
            );
        }
    }

    #[test]
    fn attach_recovery_reader_retries_timeouts_and_enforces_payload_bounds() {
        struct TimeoutThenCursor {
            timeouts_remaining: usize,
            inner: std::io::Cursor<Vec<u8>>,
        }

        impl Read for TimeoutThenCursor {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                if self.timeouts_remaining > 0 {
                    self.timeouts_remaining -= 1;
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "retry"));
                }
                self.inner.read(buffer)
            }
        }

        let mut terminal = Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap()).unwrap();
        terminal.ingest(b"recovered");
        let snapshot = encode_recovery_snapshot(&terminal).unwrap();
        let mut reader = TimeoutThenCursor {
            timeouts_remaining: 2,
            inner: std::io::Cursor::new(snapshot),
        };
        let recovered = read_attach_recovery_terminal(
            &mut reader,
            2,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            Instant::now() + Duration::from_secs(1),
        )
        .unwrap()
        .unwrap();
        assert_eq!(recovered.recovery_clone(), terminal.recovery_clone());

        let mut oversized = Vec::new();
        oversized.extend_from_slice(RECOVERY_MAGIC);
        oversized.extend_from_slice(&((MAX_RECOVERY_SNAPSHOT_BYTES + 1) as u64).to_be_bytes());
        let error = read_attach_recovery_terminal(
            &mut std::io::Cursor::new(oversized),
            2,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            Instant::now() + Duration::from_secs(1),
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("protocol limit"));
    }

    #[test]
    fn attach_recovery_reader_rejects_malformed_terminal_state() {
        let mut terminal = Terminal::new(festerm_core::Dimensions::new(8, 2).unwrap()).unwrap();
        terminal.ingest(b"history\r\nvisible\r\n");
        let mut snapshot = terminal.recovery_clone();
        let mut value = serde_json::to_value(&snapshot).unwrap();
        value["tab_stops"] = serde_json::Value::Array(Vec::new());
        snapshot = serde_json::from_value(value).unwrap();
        let payload = bincode_options().serialize(&snapshot).unwrap();
        let mut encoded = Vec::new();
        encoded.extend_from_slice(RECOVERY_MAGIC);
        encoded.extend_from_slice(&((payload.len() + 1) as u64).to_be_bytes());
        encoded.push(1);
        encoded.extend_from_slice(&payload);
        let error = read_attach_recovery_terminal(
            &mut std::io::Cursor::new(encoded),
            2,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            Instant::now() + Duration::from_secs(1),
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("tab stops"));

        let mut snapshot = terminal.recovery_clone();
        let mut value = serde_json::to_value(&snapshot).unwrap();
        value["scrollback"]["lines"][0]["cells"][0]["text_capacity_bytes"] =
            serde_json::Value::from(0);
        snapshot = serde_json::from_value(value).unwrap();
        let payload = bincode_options().serialize(&snapshot).unwrap();
        let mut encoded = Vec::new();
        encoded.extend_from_slice(RECOVERY_MAGIC);
        encoded.extend_from_slice(&((payload.len() + 1) as u64).to_be_bytes());
        encoded.push(1);
        encoded.extend_from_slice(&payload);
        let error = read_attach_recovery_terminal(
            &mut std::io::Cursor::new(encoded),
            2,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            Instant::now() + Duration::from_secs(1),
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("text capacity"));

        let mut value = serde_json::to_value(terminal.recovery_clone()).unwrap();
        value["scrollback"]["lines"][0]["cell_capacity"] = serde_json::Value::from(usize::MAX);
        value["scrollback"]["lines"][0]["charged_bytes"] = serde_json::Value::from(usize::MAX);
        value["scrollback"]["charged_bytes"] = serde_json::Value::from(usize::MAX);
        value["scrollback"]["limit_bytes"] = serde_json::Value::from(usize::MAX);
        let snapshot: Terminal = serde_json::from_value(value).unwrap();
        let payload = bincode_options().serialize(&snapshot).unwrap();
        let mut encoded = Vec::from(RECOVERY_MAGIC);
        encoded.extend_from_slice(&((payload.len() + 1) as u64).to_be_bytes());
        encoded.push(1);
        encoded.extend_from_slice(&payload);
        let error = read_attach_recovery_terminal(
            &mut io::Cursor::new(encoded),
            2,
            RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            Instant::now() + Duration::from_secs(1),
        )
        .unwrap_err();
        assert!(error
            .to_string()
            .contains("allocation exceeds the protocol limit"));
    }

    #[test]
    fn local_startup_allowlist_accepts_path_locale_and_native_home_only() {
        for allowed in ["PATH", "path", "LANG", "LC_ALL", "LC_CTYPE"] {
            assert!(
                is_local_startup_variable(std::ffi::OsStr::new(allowed)),
                "{allowed} should be forwardable to a persistent session"
            );
        }
        assert!(is_local_startup_variable(std::ffi::OsStr::new(
            if cfg!(windows) { "USERPROFILE" } else { "HOME" }
        )));
        for rejected in ["SHELL", "MY_SECRET", "LC_TIME", "LD_PRELOAD"] {
            assert!(
                !is_local_startup_variable(std::ffi::OsStr::new(rejected)),
                "{rejected} should not be forwardable to a persistent session"
            );
        }
    }

    fn read_frame(reader: &mut impl Read) -> (u8, Vec<u8>) {
        let mut header = [0u8; 9];
        reader.read_exact(&mut header).unwrap();
        assert_eq!(&header[..4], FRAME_MAGIC);
        let length = u32::from_be_bytes(header[5..9].try_into().unwrap()) as usize;
        let mut payload = vec![0u8; length];
        reader.read_exact(&mut payload).unwrap();
        (header[4], payload)
    }

    pub(super) fn wait_for_lifecycle(
        session: &PersistentSession,
        predicate: impl Fn(&SessionLifecycle) -> bool,
    ) -> SessionLifecycle {
        wait_for_lifecycle_with_output(session, &mut Vec::new(), predicate)
    }

    fn wait_for_lifecycle_with_output(
        session: &PersistentSession,
        output: &mut Vec<u8>,
        predicate: impl Fn(&SessionLifecycle) -> bool,
    ) -> SessionLifecycle {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match session.try_recv_event() {
                Ok(SessionEvent::Output(bytes)) => output.extend_from_slice(&bytes),
                Ok(SessionEvent::Lifecycle(lifecycle)) if predicate(&lifecycle) => {
                    return lifecycle
                }
                Ok(_) | Err(SessionTryReceiveError::Empty) => {}
                Err(SessionTryReceiveError::Closed) => panic!("session event channel closed"),
            }
            assert!(Instant::now() < deadline, "timed out waiting for lifecycle");
            thread::sleep(Duration::from_millis(5));
        }
    }
}

#[cfg(test)]
mod registry_filtering_tests {
    use super::*;

    struct RegistryFixture(PathBuf);
    impl RegistryFixture {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let path = std::env::current_dir().unwrap().join(format!(
                ".registry-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for RegistryFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write_registry_document(fixture: &RegistryFixture, document: &serde_json::Value) {
        std::fs::write(
            fixture.0.join("registry.json"),
            serde_json::to_vec(document).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn strict_migration_inventory_refuses_unreadable_generations() {
        let fixture = RegistryFixture::new();
        write_registry_document(
            &fixture,
            &serde_json::json!({
                "sessions": { "future": { "socket": 42, "protocol_version": 9 } }
            }),
        );
        assert!(list_running_sessions_in(&fixture.0).unwrap().is_empty());
        assert!(list_running_sessions_strict_in(&fixture.0).is_err());
    }

    fn live_endpoint(fixture: &RegistryFixture, pid: u32, generation: u128) -> String {
        let endpoint = fixture.0.join(format!("{pid}-{generation}.sock"));
        std::fs::write(&endpoint, b"").unwrap();
        endpoint.to_string_lossy().into_owned()
    }

    fn live_lease(fixture: &RegistryFixture, pid: u32, generation: u128) -> std::fs::File {
        let lease = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(fixture.0.join(format!("lease-{pid}-{generation}")))
            .unwrap();
        lease.lock_exclusive().unwrap();
        lease
    }

    #[test]
    fn capabilities_are_explicit_and_advertise_remote_bridge_attachment() {
        let capabilities = capabilities();
        assert_eq!(capabilities.schema_version, MACHINE_READABLE_SCHEMA_VERSION);
        assert_eq!(capabilities.package_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(capabilities.platform, std::env::consts::OS);
        assert_eq!(capabilities.arch, std::env::consts::ARCH);
        assert_eq!(
            capabilities.daemon_protocol,
            SupportedVersionRange {
                minimum: MIN_SUPPORTED_PROTOCOL_VERSION,
                maximum: PROTOCOL_VERSION,
            }
        );
        assert_eq!(
            capabilities.recovery_snapshot_schema,
            SupportedVersions {
                supported_versions: vec![2, 3, 4, RECOVERY_SNAPSHOT_SCHEMA_VERSION],
            }
        );
        assert!(capabilities.remote_attachment);
    }

    #[test]
    fn discovery_of_a_missing_registry_is_empty_and_read_only() {
        let fixture = RegistryFixture::new();

        let discovery = discover_current_user_sessions_in(&fixture.0).unwrap();

        assert_eq!(
            discovery,
            SessionDiscovery {
                schema_version: MACHINE_READABLE_SCHEMA_VERSION,
                package_version: env!("CARGO_PKG_VERSION"),
                inventory: DiscoveryInventory {
                    record_count: 0,
                    serialized_bytes: 0,
                    status_counts: BTreeMap::new(),
                },
                sessions: Vec::new(),
            }
        );
        assert!(!fixture.0.join("registry.json").exists());
        assert!(!fixture.0.join("registry.lock").exists());
    }

    #[test]
    fn session_correlation_checks_exact_lease_and_preserves_registry_without_admission() {
        let fixture = RegistryFixture::new();
        let pid = std::process::id();
        let generation = 123456u128;
        #[cfg(unix)]
        let endpoint = {
            let path = fixture.0.join(format!("{pid}-{generation}.sock"));
            std::fs::write(&path, b"metadata-fixture-not-an-attachment").unwrap();
            path.to_str().unwrap().to_owned()
        };
        #[cfg(windows)]
        let endpoint = format!(r"\\.\pipe\festerm-sessiond-{pid}-{generation}");
        let lease = OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .open(fixture.0.join(format!("lease-{pid}-{generation}")))
            .unwrap();
        lease.lock_exclusive().unwrap();
        let expected = format!("fesTerm:{pid}:{generation}");
        let mut registry = serde_json::json!({"sessions": {"observe-test": {
            "name": "observe-test", "pid": pid,
            "socket": endpoint,
            "created_at_unix_ms": generation,
            "attached": true, "attached_by": "remote",
            "correlation_id": expected
        }}});
        let write = |registry: &serde_json::Value| {
            std::fs::write(
                fixture.0.join("registry.json"),
                serde_json::to_vec(registry).unwrap(),
            )
            .unwrap();
        };
        write(&registry);
        let selected = NativeSessionIdentity {
            name: "observe-test".into(),
            pid,
            created_at_unix_ms: generation,
            endpoint,
        };
        let before = std::fs::read(fixture.0.join("registry.json")).unwrap();
        assert_eq!(
            session_correlation_in(&fixture.0, &selected).unwrap(),
            Some(expected)
        );
        assert_eq!(
            std::fs::read(fixture.0.join("registry.json")).unwrap(),
            before
        );
        let mut stale = selected.clone();
        stale.created_at_unix_ms += 1;
        assert!(session_correlation_in(&fixture.0, &stale).is_err());
        stale = selected.clone();
        stale.name = "same-label-different-session".into();
        assert!(session_correlation_in(&fixture.0, &stale).is_err());
        registry["sessions"]["observe-test"]["correlation_id"] = "wrong-generation".into();
        write(&registry);
        assert!(session_correlation_in(&fixture.0, &selected).is_err());
        registry["sessions"]["observe-test"]
            .as_object_mut()
            .unwrap()
            .remove("correlation_id");
        write(&registry);
        assert_eq!(session_correlation_in(&fixture.0, &selected).unwrap(), None);
        FileExt::unlock(&lease).unwrap();
        assert!(session_correlation_in(&fixture.0, &selected).is_err());
    }

    #[test]
    fn registry_absence_corruption_and_lock_contention_have_distinct_bounded_results() {
        let fixture = RegistryFixture::new();
        assert!(list_unattached_sessions_in(&fixture.0).unwrap().is_empty());
        std::fs::write(fixture.0.join("registry.json"), b"broken").unwrap();
        assert!(list_unattached_sessions_in(&fixture.0)
            .unwrap_err()
            .to_string()
            .contains("parse"));
        let lock = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(fixture.0.join("registry.lock"))
            .unwrap();
        lock.lock_exclusive().unwrap();
        let started = Instant::now();
        assert!(list_unattached_sessions_in(&fixture.0)
            .unwrap_err()
            .to_string()
            .contains("lock deadline"));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[cfg(unix)]
    #[test]
    fn discovered_resume_requests_non_takeover_admission_and_rejects_unverifiable_daemons() {
        use std::os::unix::net::UnixListener;

        let fixture = RegistryFixture::new();
        let pid = std::process::id();
        let generation = 123;
        let endpoint =
            PathBuf::from(fixture.0.file_name().unwrap()).join(format!("{pid}-{generation}.sock"));
        let listener = UnixListener::bind(&endpoint).unwrap();
        let _lease = live_lease(&fixture, pid, generation);
        let mut record = serde_json::json!({
            "name": "demo", "pid": pid, "socket": endpoint,
            "created_at_unix_ms": generation, "attached": false,
            "protocol_version": 3, "snapshot_schema_version": 2
        });
        let write = |record: &serde_json::Value| {
            std::fs::write(
                fixture.0.join("registry.json"),
                serde_json::to_vec(&serde_json::json!({"sessions": {"demo": record}})).unwrap(),
            )
            .unwrap();
        };
        write(&record);
        let selected = list_unattached_sessions_in(&fixture.0).unwrap().remove(0);
        let server = std::thread::spawn(move || {
            for takeover in [false, true, false] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0; ADMISSION_BYTES];
                stream.read_exact(&mut request).unwrap();
                assert_eq!(
                    decode_admission_header(&request),
                    Some((takeover, AttachKind::Local))
                );
                stream.write_all(&[u8::from(takeover)]).unwrap();
            }
        });
        let cancelled = AtomicBool::new(false);
        assert!(
            connect_discovered_with_cancel(&selected, &fixture.0, true, &cancelled, None)
                .err()
                .unwrap()
                .to_string()
                .contains("refused")
        );
        assert!(
            connect_discovered_with_cancel(&selected, &fixture.0, false, &cancelled, None).is_ok()
        );
        let entry = load_registry_in(&fixture.0)
            .unwrap()
            .sessions
            .remove("demo")
            .unwrap();
        assert!(connect_unattached_record(&entry).is_err());
        server.join().unwrap();
        record["protocol_version"] = 2.into();
        write(&record);
        assert!(
            connect_discovered_with_cancel(&selected, &fixture.0, true, &cancelled, None)
                .err()
                .unwrap()
                .to_string()
                .contains("cannot verify the selected generation")
        );
        assert!(
            connect_discovered_with_cancel(&selected, &fixture.0, false, &cancelled, None)
                .err()
                .unwrap()
                .to_string()
                .contains("cannot verify the selected generation")
        );
    }

    #[test]
    fn local_take_back_rejects_changed_or_unoccupied_generation_before_admission() {
        let fixture = RegistryFixture::new();
        let original = serde_json::json!({
            "name":"reviewed", "pid":std::process::id(), "socket":"reviewed-endpoint",
            "created_at_unix_ms":123, "attached":true, "protocol_version":3,
            "snapshot_schema_version":RECOVERY_SNAPSHOT_SCHEMA_VERSION
        });
        let target = LocalSessionTarget {
            root: fixture.0.clone(),
            identity: NativeSessionIdentity {
                name: "reviewed".into(),
                pid: std::process::id(),
                endpoint: "reviewed-endpoint".into(),
                created_at_unix_ms: 123,
            },
        };
        for (field, value) in [
            ("name", serde_json::json!("other")),
            ("pid", serde_json::json!(std::process::id() + 1)),
            ("socket", serde_json::json!("different-endpoint")),
            ("created_at_unix_ms", serde_json::json!(124)),
            ("attached", serde_json::json!(false)),
        ] {
            let mut changed = original.clone();
            changed[field] = value;
            write_registry_document(
                &fixture,
                &serde_json::json!({"sessions":{"reviewed":changed}}),
            );
            let error = connect_local_take_back(&target, &AtomicBool::new(false), true)
                .err()
                .unwrap();
            assert!(
                error.to_string().contains("reviewed session changed"),
                "{field}: {error}"
            );
        }
        write_registry_document(&fixture, &serde_json::json!({"sessions":{}}));
        assert!(connect_local_take_back(&target, &AtomicBool::new(false), true).is_err());
        assert!(connect_local_take_back(&target, &AtomicBool::new(true), true).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn discovered_reconnect_after_eof_keeps_root_and_rejects_each_changed_identity() {
        use super::tests::wait_for_lifecycle;
        use std::os::unix::net::UnixListener;

        let fixture = RegistryFixture::new();
        let pid = std::process::id();
        // A relative endpoint stays within Unix socket path limits while
        // the explicitly selected registry remains an absolute path.
        let endpoint =
            PathBuf::from(fixture.0.file_name().unwrap()).join(format!("{pid}-123.sock"));
        let listener = UnixListener::bind(&endpoint).unwrap();
        listener.set_nonblocking(true).unwrap();
        let lease = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(fixture.0.join(format!("lease-{pid}-123")))
            .unwrap();
        lease.lock_exclusive().unwrap();
        let original = serde_json::json!({
            "name":"demo", "pid":pid, "socket":endpoint,
            "created_at_unix_ms":123, "attached":false,
            "protocol_version":3, "snapshot_schema_version":RECOVERY_SNAPSHOT_SCHEMA_VERSION
        });
        let write = |record: &serde_json::Value| {
            std::fs::write(
                fixture.0.join("registry.json"),
                serde_json::to_vec(&serde_json::json!({"sessions":{"demo":record}})).unwrap(),
            )
            .unwrap();
        };
        write(&original);
        let selected = list_unattached_sessions_in(&fixture.0).unwrap().remove(0);
        let acceptor = listener.try_clone().unwrap();
        let (accepted, connections) = std::sync::mpsc::channel();
        let server_thread = thread::spawn(move || {
            let terminal = Terminal::new(festerm_core::Dimensions::new(8, 2).unwrap()).unwrap();
            let snapshot = encode_recovery_snapshot(&terminal).unwrap();
            for takeover in [true, false] {
                let deadline = Instant::now() + Duration::from_secs(5);
                let mut stream = loop {
                    match acceptor.accept() {
                        Ok((stream, _)) => break stream,
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                            assert!(Instant::now() < deadline, "admission stalled");
                            thread::sleep(Duration::from_millis(1));
                        }
                        Err(error) => panic!("admission failed: {error}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                let mut request = [0; ADMISSION_BYTES];
                stream.read_exact(&mut request).unwrap();
                assert_eq!(
                    decode_admission_header(&request),
                    Some((takeover, AttachKind::Local))
                );
                stream.write_all(&[1]).unwrap();
                stream.write_all(&snapshot).unwrap();
                accepted.send(stream).unwrap();
            }
        });
        let session = PersistentSession::take_over_once_in(
            &selected,
            &fixture.0,
            noop_session_event_notifier(),
        )
        .unwrap();
        let id = session.id();
        let mut server = connections.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_for_lifecycle(&session, |state| matches!(state, SessionLifecycle::Running));
        session.take_recovered_terminal().unwrap();
        let mut adopted = [0; 9];
        server
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        server.read_exact(&mut adopted).unwrap();
        assert_eq!(adopted[4], FRAME_RECOVERY_ADOPTED);
        drop(server);
        wait_for_lifecycle(&session, |state| {
            matches!(state, SessionLifecycle::Disconnected(_))
        });
        let mut attached = original.clone();
        attached["attached"] = true.into();
        write(&attached);
        session.try_reconnect().unwrap();
        wait_for_lifecycle(
            &session,
            |state| matches!(state, SessionLifecycle::Disconnected(error) if error.message().contains("attached elsewhere")),
        );
        write(&original);
        session.try_reconnect().unwrap();
        wait_for_lifecycle(&session, |state| matches!(state, SessionLifecycle::Running));
        let mut server = connections.recv_timeout(Duration::from_secs(5)).unwrap();
        server_thread.join().unwrap();
        assert_eq!(session.id(), id);
        session.take_recovered_terminal().unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        server.read_exact(&mut adopted).unwrap();
        assert_eq!(adopted[4], FRAME_RECOVERY_ADOPTED);
        drop(server);
        wait_for_lifecycle(&session, |state| {
            matches!(state, SessionLifecycle::Disconnected(_))
        });

        for (field, replacement) in [
            ("pid", serde_json::json!(pid + 1)),
            ("created_at_unix_ms", serde_json::json!(124)),
            ("socket", serde_json::json!("replacement.sock")),
        ] {
            let mut replaced = original.clone();
            replaced[field] = replacement;
            write(&replaced);
            session.try_reconnect().unwrap();
            wait_for_lifecycle(
                &session,
                |state| matches!(state, SessionLifecycle::Disconnected(error) if error.message().contains("changed")),
            );
            assert!(format!("{:?}", session.lifecycle()).contains("changed"));
            assert_eq!(
                listener.accept().unwrap_err().kind(),
                io::ErrorKind::WouldBlock
            );
        }
        write(&original);
        FileExt::unlock(&lease).unwrap();
        session.try_reconnect().unwrap();
        wait_for_lifecycle(
            &session,
            |state| matches!(state, SessionLifecycle::Disconnected(error) if error.message().contains("no longer running")),
        );
        assert!(format!("{:?}", session.lifecycle()).contains("no longer running"));
        assert_eq!(
            listener.accept().unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn selected_registry_load_honors_cancellation_before_reading_or_waiting() {
        let fixture = RegistryFixture::new();
        std::fs::write(fixture.0.join("registry.json"), b"broken").unwrap();
        let cancelled = AtomicBool::new(true);
        assert!(load_registry_in_with_cancel(&fixture.0, &cancelled)
            .err()
            .unwrap()
            .to_string()
            .contains("cancelled"));
        let lock = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(fixture.0.join("registry.lock"))
            .unwrap();
        lock.lock_exclusive().unwrap();
        assert!(load_registry_in_with_cancel(&fixture.0, &cancelled)
            .err()
            .unwrap()
            .to_string()
            .contains("cancelled"));
    }

    #[test]
    fn discovery_classifies_live_stale_attached_and_incompatible_records() {
        let fixture = RegistryFixture::new();
        let pid = std::process::id();
        let _available_lease = live_lease(&fixture, pid, 100);
        let available_endpoint = live_endpoint(&fixture, pid, 100);
        let _attached_lease = live_lease(&fixture, pid, 101);
        let attached_endpoint = live_endpoint(&fixture, pid, 101);
        let _incompatible_lease = live_lease(&fixture, pid, 102);
        let incompatible_endpoint = live_endpoint(&fixture, pid, 102);
        let stale_endpoint = live_endpoint(&fixture, pid, 103);
        std::fs::remove_file(&stale_endpoint).unwrap();
        write_registry_document(
            &fixture,
            &serde_json::json!({
                "sessions": {
                    "available": {
                        "name": "available",
                        "pid": pid,
                        "socket": available_endpoint,
                        "created_at_unix_ms": 100_u128,
                        "attached": false,
                        "protocol_version": PROTOCOL_VERSION,
                        "snapshot_schema_version": RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                    },
                    "attached": {
                        "name": "attached",
                        "pid": pid,
                        "socket": attached_endpoint,
                        "created_at_unix_ms": 101_u128,
                        "attached": true,
                        "protocol_version": PROTOCOL_VERSION,
                        "snapshot_schema_version": RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                    },
                    "stale": {
                        "name": "stale",
                        "pid": pid,
                        "socket": stale_endpoint,
                        "created_at_unix_ms": 103_u128,
                        "attached": false,
                        "protocol_version": PROTOCOL_VERSION,
                        "snapshot_schema_version": RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                    },
                    "protocol-future": {
                        "name": "protocol-future",
                        "pid": pid,
                        "socket": incompatible_endpoint,
                        "created_at_unix_ms": 102_u128,
                        "attached": false,
                        "protocol_version": PROTOCOL_VERSION + 1,
                        "snapshot_schema_version": RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                    }
                }
            }),
        );

        let discovery = discover_current_user_sessions_in(&fixture.0).unwrap();

        assert_eq!(discovery.inventory.record_count, 4);
        assert_eq!(discovery.inventory.status_counts["available"], 1);
        assert_eq!(discovery.inventory.status_counts["attached"], 1);
        assert_eq!(discovery.inventory.status_counts["stale"], 1);
        assert_eq!(
            discovery.inventory.status_counts["incompatible_protocol"],
            1
        );
        assert_eq!(
            discovery.sessions,
            vec![
                DiscoveredSession {
                    name: "attached".into(),
                    validated_name: true,
                    pid: Some(pid),
                    created_at_unix_ms: Some(101),
                    attached: Some(true),
                    status: DiscoveryStatus::Attached,
                    daemon_protocol: DiscoveredVersion {
                        version: Some(PROTOCOL_VERSION),
                        supported: true,
                    },
                    recovery_snapshot_schema: DiscoveredVersion {
                        version: Some(RECOVERY_SNAPSHOT_SCHEMA_VERSION),
                        supported: true,
                    },
                },
                DiscoveredSession {
                    name: "available".into(),
                    validated_name: true,
                    pid: Some(pid),
                    created_at_unix_ms: Some(100),
                    attached: Some(false),
                    status: DiscoveryStatus::Available,
                    daemon_protocol: DiscoveredVersion {
                        version: Some(PROTOCOL_VERSION),
                        supported: true,
                    },
                    recovery_snapshot_schema: DiscoveredVersion {
                        version: Some(RECOVERY_SNAPSHOT_SCHEMA_VERSION),
                        supported: true,
                    },
                },
                DiscoveredSession {
                    name: "protocol-future".into(),
                    validated_name: true,
                    pid: Some(pid),
                    created_at_unix_ms: Some(102),
                    attached: Some(false),
                    status: DiscoveryStatus::IncompatibleProtocol,
                    daemon_protocol: DiscoveredVersion {
                        version: Some(PROTOCOL_VERSION + 1),
                        supported: false,
                    },
                    recovery_snapshot_schema: DiscoveredVersion {
                        version: Some(RECOVERY_SNAPSHOT_SCHEMA_VERSION),
                        supported: true,
                    },
                },
                DiscoveredSession {
                    name: "stale".into(),
                    validated_name: true,
                    pid: Some(pid),
                    created_at_unix_ms: Some(103),
                    attached: Some(false),
                    status: DiscoveryStatus::Stale,
                    daemon_protocol: DiscoveredVersion {
                        version: Some(PROTOCOL_VERSION),
                        supported: true,
                    },
                    recovery_snapshot_schema: DiscoveredVersion {
                        version: Some(RECOVERY_SNAPSHOT_SCHEMA_VERSION),
                        supported: true,
                    },
                },
            ]
        );
    }

    #[test]
    fn discovery_surfaces_unreadable_and_invalid_identity_records_without_blobs() {
        let fixture = RegistryFixture::new();
        let pid = std::process::id();
        let _invalid_identity_lease = live_lease(&fixture, pid, 200);
        let invalid_identity_endpoint = live_endpoint(&fixture, pid, 200);
        write_registry_document(
            &fixture,
            &serde_json::json!({
                "sessions": {
                    "bad/name": {
                        "name": "bad/name",
                        "pid": pid,
                        "socket": invalid_identity_endpoint,
                        "created_at_unix_ms": 200_u128,
                        "attached": false,
                        "protocol_version": PROTOCOL_VERSION,
                        "snapshot_schema_version": RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                        "arguments": ["secret-token", "--password=hunter2"],
                    },
                    "future": {
                        "protocol_version": PROTOCOL_VERSION + 7,
                        "snapshot_schema_version": RECOVERY_SNAPSHOT_SCHEMA_VERSION + 1,
                        "pid": pid,
                        "created_at_unix_ms": 201_u128,
                        "attached": true,
                        "secret": "do-not-leak"
                    },
                    "malformed": "not-an-object"
                }
            }),
        );

        let discovery = discover_current_user_sessions_in(&fixture.0).unwrap();
        let serialized = serde_json::to_value(&discovery).unwrap();

        assert_eq!(discovery.inventory.record_count, 3);
        assert_eq!(discovery.inventory.status_counts["invalid_identity"], 1);
        assert_eq!(discovery.inventory.status_counts["unreadable"], 2);
        assert_eq!(
            discovery.sessions[0],
            DiscoveredSession {
                name: "bad/name".into(),
                validated_name: false,
                pid: Some(pid),
                created_at_unix_ms: Some(200),
                attached: Some(false),
                status: DiscoveryStatus::InvalidIdentity,
                daemon_protocol: DiscoveredVersion {
                    version: Some(PROTOCOL_VERSION),
                    supported: true,
                },
                recovery_snapshot_schema: DiscoveredVersion {
                    version: Some(RECOVERY_SNAPSHOT_SCHEMA_VERSION),
                    supported: true,
                },
            }
        );
        assert_eq!(
            discovery.sessions[1],
            DiscoveredSession {
                name: "future".into(),
                validated_name: true,
                pid: Some(pid),
                created_at_unix_ms: Some(201),
                attached: Some(true),
                status: DiscoveryStatus::Unreadable,
                daemon_protocol: DiscoveredVersion {
                    version: Some(PROTOCOL_VERSION + 7),
                    supported: false,
                },
                recovery_snapshot_schema: DiscoveredVersion {
                    version: Some(RECOVERY_SNAPSHOT_SCHEMA_VERSION + 1),
                    supported: false,
                },
            }
        );
        assert_eq!(
            discovery.sessions[2],
            DiscoveredSession {
                name: "malformed".into(),
                validated_name: true,
                pid: None,
                created_at_unix_ms: None,
                attached: None,
                status: DiscoveryStatus::Unreadable,
                daemon_protocol: DiscoveredVersion {
                    version: None,
                    supported: false,
                },
                recovery_snapshot_schema: DiscoveredVersion {
                    version: None,
                    supported: false,
                },
            }
        );
        let document = serialized.to_string();
        assert!(!document.contains("secret-token"));
        assert!(!document.contains("hunter2"));
        assert!(!document.contains("do-not-leak"));
        assert!(!document.contains("socket"));
        assert!(!document.contains("arguments"));
    }

    #[test]
    fn discovery_reports_legacy_schema_as_unsupported_but_keeps_protocol_v1_session_available() {
        let fixture = RegistryFixture::new();
        let pid = std::process::id();
        let _lease = live_lease(&fixture, pid, 300);
        let endpoint = live_endpoint(&fixture, pid, 300);
        write_registry_document(
            &fixture,
            &serde_json::json!({
                "sessions": {
                    "legacy": {
                        "name": "legacy",
                        "pid": pid,
                        "socket": endpoint,
                        "created_at_unix_ms": 300_u128,
                        "attached": false,
                        "protocol_version": 1,
                        "snapshot_schema_version": 0
                    }
                }
            }),
        );

        let discovery = discover_current_user_sessions_in(&fixture.0).unwrap();

        assert_eq!(discovery.inventory.status_counts["available"], 1);
        assert_eq!(
            discovery.sessions,
            vec![DiscoveredSession {
                name: "legacy".into(),
                validated_name: true,
                pid: Some(pid),
                created_at_unix_ms: Some(300),
                attached: Some(false),
                status: DiscoveryStatus::Available,
                daemon_protocol: DiscoveredVersion {
                    version: Some(1),
                    supported: true,
                },
                recovery_snapshot_schema: DiscoveredVersion {
                    version: Some(0),
                    supported: false,
                },
            }]
        );
    }

    #[test]
    fn discovery_parse_errors_are_content_free() {
        let fixture = RegistryFixture::new();
        let sentinel = r#"{"sessions":"secret-token"}"#;
        std::fs::write(fixture.0.join("registry.json"), sentinel).unwrap();

        let error = discover_current_user_sessions_in(&fixture.0)
            .unwrap_err()
            .to_string();

        assert!(error.contains("could not parse session registry at line"));
        assert!(!error.contains("secret-token"));
        assert!(!error.contains(sentinel));
    }

    #[test]
    fn discovery_enforces_record_count_and_registry_size_bounds() {
        let fixture = RegistryFixture::new();
        write_registry_document(
            &fixture,
            &serde_json::json!({
                "sessions": {
                    "first": {"pid": 1_u32, "socket": "one.sock"},
                    "second": {"pid": 2_u32, "socket": "two.sock"}
                }
            }),
        );

        let count_error = discover_current_user_sessions_in_with_limits(&fixture.0, 1, 1024)
            .unwrap_err()
            .to_string();
        assert!(count_error.contains("contains 2 records"));
        assert!(count_error.contains("limit is 1"));

        let size_error = discover_current_user_sessions_in_with_limits(&fixture.0, 8, 8)
            .unwrap_err()
            .to_string();
        assert!(size_error.contains("exceeds 8 bytes"));
    }

    #[test]
    fn generation_lease_excludes_stale_pid_records_and_attached_native_sessions() {
        let fixture = RegistryFixture::new();
        let pid = std::process::id();
        let endpoint = fixture.0.join(format!("{pid}-123.sock"));
        std::fs::write(&endpoint, b"").unwrap();
        let lease = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(fixture.0.join(format!("lease-{pid}-123")))
            .unwrap();
        let write = |attached| {
            let registry = serde_json::json!({"sessions":{"demo":{"name":"demo","pid":pid,"socket":endpoint,"shell":"test-shell","created_at_unix_ms":123,"attached":attached}}});
            std::fs::write(
                fixture.0.join("registry.json"),
                serde_json::to_vec(&registry).unwrap(),
            )
            .unwrap();
        };
        write(false);
        assert!(
            list_unattached_sessions_in(&fixture.0).unwrap().is_empty(),
            "a reused live PID is not a live daemon lease"
        );
        lease.lock_exclusive().unwrap();
        let sessions = list_unattached_sessions_in(&fixture.0).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].pid, pid);
        assert_eq!(sessions[0].shell, "test-shell");
        write(true);
        assert!(list_unattached_sessions_in(&fixture.0).unwrap().is_empty());
        write(false);
        FileExt::unlock(&lease).unwrap();
        assert!(list_unattached_sessions_in(&fixture.0).unwrap().is_empty());
        assert!(PersistentSession::resume_discovered_in(
            &sessions[0],
            &fixture.0,
            noop_session_event_notifier()
        )
        .is_err());
    }

    #[test]
    fn registry_round_trip_ignores_unknown_fields_and_defaults_new_ones() {
        let json = r#"{"sessions":{"demo":{"pid":42,"socket":"demo.sock"}}}"#;
        let registry: SessionRegistry = serde_json::from_str(json).unwrap();
        let record = registry.sessions.get("demo").unwrap();
        assert_eq!(record.pid, 42);
        assert_eq!(record.socket, "demo.sock");
        assert_eq!(record.name, "");
        assert!(!record.attached);
        assert_eq!(record.protocol_version, 1);
        assert_eq!(
            record.snapshot_schema_version,
            LEGACY_RECOVERY_SNAPSHOT_SCHEMA_VERSION
        );
        assert!(record.helper_identity.is_none());
    }

    #[test]
    fn unattached_session_carries_expected_metadata() {
        let record = SessionRecord {
            name: "demo".to_owned(),
            spawn_fingerprint: None,
            launch_request: None,
            correlation_id: None,
            pid: 1,
            socket: "demo.sock".to_owned(),
            shell: "/bin/bash".to_owned(),
            arguments: vec!["-l".to_owned()],
            working_directory: Some("/tmp".to_owned()),
            scrollback_limit_bytes: 1024,
            created_at_unix_ms: 123,
            attached: false,
            attached_by: None,
            attach_kinds: false,
            protocol_version: PROTOCOL_VERSION,
            snapshot_schema_version: RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            helper_identity: Some("festerm-sessiond-0.2.2.exe".to_owned()),
        };
        let mut registry = SessionRegistry::default();
        registry.sessions.insert(record.name.clone(), record);

        let unattached: Vec<_> = registry
            .sessions
            .into_values()
            .filter(|record| !record.attached)
            .map(|record| UnattachedSession {
                pid: record.pid,
                endpoint: record.socket,
                name: record.name,
                shell: record.shell,
                arguments: record.arguments,
                working_directory: record.working_directory,
                created_at_unix_ms: record.created_at_unix_ms,
            })
            .collect();

        assert_eq!(unattached.len(), 1);
        assert_eq!(unattached[0].name, "demo");
        assert_eq!(unattached[0].shell, "/bin/bash");
        assert_eq!(unattached[0].working_directory.as_deref(), Some("/tmp"));
    }

    #[test]
    fn attached_sessions_are_excluded_from_the_unattached_view() {
        let mut registry = SessionRegistry::default();
        registry.sessions.insert(
            "attached-demo".to_owned(),
            SessionRecord {
                name: "attached-demo".to_owned(),
                spawn_fingerprint: None,
                launch_request: None,
                correlation_id: None,
                pid: 1,
                socket: "demo.sock".to_owned(),
                shell: "/bin/bash".to_owned(),
                arguments: Vec::new(),
                working_directory: None,
                scrollback_limit_bytes: 1024,
                created_at_unix_ms: 0,
                attached: true,
                attached_by: None,
                attach_kinds: false,
                protocol_version: PROTOCOL_VERSION,
                snapshot_schema_version: RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                helper_identity: None,
            },
        );

        let unattached: Vec<_> = registry
            .sessions
            .into_values()
            .filter(|record| !record.attached)
            .collect();
        assert!(unattached.is_empty());
    }

    #[test]
    fn incompatible_registry_record_is_rejected_before_connecting() {
        let record = SessionRecord {
            name: "future".to_owned(),
            spawn_fingerprint: None,
            launch_request: None,
            correlation_id: None,
            pid: 1,
            socket: "future.sock".to_owned(),
            shell: String::new(),
            arguments: Vec::new(),
            working_directory: None,
            scrollback_limit_bytes: 1024,
            created_at_unix_ms: 0,
            attached: false,
            attached_by: None,
            attach_kinds: false,
            protocol_version: PROTOCOL_VERSION + 1,
            snapshot_schema_version: RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            helper_identity: None,
        };
        let registry = SessionRegistry {
            sessions: BTreeMap::from([(record.name.clone(), record)]),
            ..Default::default()
        };
        let error = connect_existing_in_registry(&registry, "future")
            .err()
            .expect("incompatible protocol must fail before connecting")
            .to_string();
        assert!(error.contains(&format!("protocol {PROTOCOL_VERSION}")));
        assert!(error.contains(&format!("supports protocol {PROTOCOL_VERSION}")));
        assert!(error.contains("compatible fesTerm version"));
    }

    #[test]
    fn unsupported_snapshot_schema_is_rejected_before_connecting() {
        let record = SessionRecord {
            name: "schema-future".to_owned(),
            spawn_fingerprint: None,
            launch_request: None,
            correlation_id: None,
            pid: 1,
            socket: "future.sock".to_owned(),
            shell: String::new(),
            arguments: Vec::new(),
            working_directory: None,
            scrollback_limit_bytes: 1024,
            created_at_unix_ms: 0,
            attached: false,
            attached_by: None,
            attach_kinds: false,
            protocol_version: PROTOCOL_VERSION,
            snapshot_schema_version: RECOVERY_SNAPSHOT_SCHEMA_VERSION + 1,
            helper_identity: None,
        };
        let registry = SessionRegistry {
            sessions: BTreeMap::from([(record.name.clone(), record)]),
            ..Default::default()
        };
        let error = connect_existing_in_registry(&registry, "schema-future")
            .err()
            .expect("unsupported schema must fail before connecting")
            .to_string();
        assert!(error.contains("snapshot schema"));
        assert!(error.contains(&RECOVERY_SNAPSHOT_SCHEMA_VERSION.to_string()));
    }

    #[test]
    fn schema2_registry_record_remains_attachable_without_relabelling() {
        let registry: SessionRegistry = serde_json::from_str(
            r#"{"sessions":{"saved":{"name":"saved","pid":42,"socket":"saved.sock",
            "protocol_version":2,"snapshot_schema_version":2}}}"#,
        )
        .unwrap();
        let record = registry.sessions.get("saved").unwrap();
        ensure_protocol_compatible(record).unwrap();
        assert_eq!(record.snapshot_schema_version, 2);
        for schema in [0, 1, RECOVERY_SNAPSHOT_SCHEMA_VERSION + 1] {
            let mut unsupported = record.clone();
            unsupported.snapshot_schema_version = schema;
            assert!(ensure_protocol_compatible(&unsupported).is_err());
        }
    }

    fn staging_fixture() -> RegistryFixture {
        #[cfg(windows)]
        {
            RegistryFixture(private_storage::test_directory())
        }
        #[cfg(not(windows))]
        {
            RegistryFixture::new()
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_staging_initializes_private_runtime_before_native_capability() {
        let fixture = private_storage::private_test_directory();
        let package = fixture.path().join("package.exe");
        fs::write(&package, b"fixture helper, never executed").unwrap();
        let root = fixture.path().join("runtime/sessiond");
        assert!(!root.exists());
        let staged = stage_windows_daemon(&package, &root).unwrap();
        assert_eq!(
            fs::read(&staged).unwrap(),
            b"fixture helper, never executed"
        );
        let directory = private_storage::runtime_directory(&root, false).unwrap();
        let before = festerm_windows_security::security_metadata(&directory).unwrap();
        let identity = festerm_windows_security::file_identity(&directory).unwrap();
        let (_binding, owner) = native_binding::DaemonBinding::create(
            &root,
            NativeSessionIdentity {
                name: "private-stage".into(),
                pid: std::process::id(),
                created_at_unix_ms: 123,
                endpoint: "fixture-only-endpoint".into(),
            },
            format!("v1:{}", "0".repeat(64)),
        )
        .unwrap();
        drop(owner);
        assert_eq!(stage_windows_daemon(&package, &root).unwrap(), staged);
        assert_eq!(
            festerm_windows_security::file_identity(&directory).unwrap(),
            identity
        );
        assert!(festerm_windows_security::security_metadata_matches(&directory, &before).unwrap());
    }

    #[cfg(windows)]
    #[test]
    fn windows_staging_refuses_inherited_runtime_without_repair_or_copy() {
        let fixture = private_storage::private_test_directory();
        let package = fixture.path().join("package.exe");
        fs::write(&package, b"fixture helper, never executed").unwrap();
        let root = fixture.path().join("unsafe-runtime");
        fs::create_dir(&root).unwrap();
        let directory = private_storage::trusted_directory(&root, false).unwrap();
        assert!(!festerm_windows_security::is_current_user_only(&directory).unwrap());
        let before = festerm_windows_security::security_metadata(&directory).unwrap();
        let identity = festerm_windows_security::file_identity(&directory).unwrap();
        fs::write(root.join("sentinel"), b"retained").unwrap();
        assert!(stage_windows_daemon(&package, &root).is_err());
        assert!(!root.join("helpers").exists());
        assert_eq!(fs::read(root.join("sentinel")).unwrap(), b"retained");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert_eq!(
            festerm_windows_security::file_identity(&directory).unwrap(),
            identity
        );
        assert!(festerm_windows_security::security_metadata_matches(&directory, &before).unwrap());
    }

    #[cfg(windows)]
    #[test]
    fn windows_staging_refuses_file_and_reparse_runtime_without_target_changes() {
        let fixture = private_storage::private_test_directory();
        let package = fixture.path().join("package.exe");
        fs::write(&package, b"fixture helper, never executed").unwrap();
        let file = fixture.path().join("file-root");
        fs::write(&file, b"retained file").unwrap();
        assert!(stage_windows_daemon(&package, &file).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"retained file");
        let target = fixture.path().join("target");
        let directory = private_storage::runtime_directory(&target, true).unwrap();
        let before = festerm_windows_security::security_metadata(&directory).unwrap();
        fs::write(target.join("sentinel"), b"retained target").unwrap();
        let link = fixture.path().join("linked-runtime");
        std::os::windows::fs::symlink_dir(&target, &link)
            .expect("Windows workspace requires its existing symlink fixture privilege");
        let result = stage_windows_daemon(&package, &link);
        // Remove only this test's link, never its target recursively.
        fs::remove_dir(&link).unwrap();
        assert!(result.is_err());
        assert_eq!(
            fs::read(target.join("sentinel")).unwrap(),
            b"retained target"
        );
        assert_eq!(fs::read_dir(&target).unwrap().count(), 1);
        assert!(festerm_windows_security::security_metadata_matches(&directory, &before).unwrap());
    }

    #[test]
    fn windows_helper_staging_is_versioned_and_prunes_only_unreferenced_builds() {
        let fixture = staging_fixture();
        let packaged = fixture.0.join("festerm-sessiond.exe");
        std::fs::write(&packaged, b"signed helper bytes").unwrap();
        let helpers = fixture.0.join("helpers");
        std::fs::create_dir(&helpers).unwrap();
        let retained = helpers.join("festerm-sessiond-retained.exe");
        let stale = helpers.join("festerm-sessiond-stale.exe");
        std::fs::write(&retained, b"retained").unwrap();
        std::fs::write(&stale, b"stale").unwrap();
        let endpoint = fixture.0.join("legacy-endpoint");
        std::fs::write(&endpoint, b"live endpoint").unwrap();
        let registry = serde_json::json!({
            "sessions": {
                "legacy-live": {
                    "name": "legacy-live",
                    "pid": std::process::id(),
                    "socket": endpoint.to_string_lossy(),
                    "helper_identity": "festerm-sessiond-retained.exe"
                }
            }
        });
        std::fs::write(
            fixture.0.join("registry.json"),
            serde_json::to_vec(&registry).unwrap(),
        )
        .unwrap();

        let staged = stage_windows_daemon(&packaged, &fixture.0).unwrap();
        let identity = windows_helper_identity();
        assert_eq!(staged.file_name().unwrap().to_string_lossy(), identity);
        // The helper lives in its own generation directory so that the ConPTY
        // sidecar it loads cannot be shared with, or replaced by, another
        // generation's.
        assert_eq!(
            staged.parent().unwrap().file_name().unwrap(),
            helper_generation_directory(&identity)
        );
        assert_eq!(std::fs::read(staged).unwrap(), b"signed helper bytes");
        assert!(retained.is_file());
        assert!(!stale.exists());
    }

    #[test]
    fn the_conpty_sidecar_is_staged_beside_the_helper_that_loads_it() {
        let fixture = staging_fixture();
        let packaged = fixture.0.join("festerm-sessiond.exe");
        std::fs::write(&packaged, b"signed helper bytes").unwrap();
        let sidecar = festerm_windows_runtime::bundled_runtime_relative_paths();
        assert!(
            !sidecar.is_empty(),
            "ADR-0011 pins at least one sidecar file"
        );
        for (index, relative) in sidecar.iter().enumerate() {
            let source = fixture.0.join(relative);
            std::fs::create_dir_all(source.parent().unwrap()).unwrap();
            std::fs::write(&source, format!("sidecar {index}")).unwrap();
        }

        let staged = stage_windows_daemon(&packaged, &fixture.0).unwrap();

        // ADR-0011 resolves the sidecar relative to the running executable, so
        // these paths are exactly what the staged helper will load.
        let generation = staged.parent().unwrap();
        for (index, relative) in sidecar.iter().enumerate() {
            assert_eq!(
                std::fs::read(generation.join(relative)).unwrap(),
                format!("sidecar {index}").into_bytes(),
                "{} must be staged with the helper",
                relative.display()
            );
        }
    }

    #[test]
    fn an_installation_without_a_sidecar_stages_the_helper_anyway() {
        // Development builds and installations that predate the sidecar have
        // none; the helper then uses the inbox ConPTY exactly as fesTerm does,
        // which ADR-0011 defines as a safe fallback.
        let fixture = staging_fixture();
        let packaged = fixture.0.join("festerm-sessiond.exe");
        std::fs::write(&packaged, b"signed helper bytes").unwrap();

        let staged = stage_windows_daemon(&packaged, &fixture.0).unwrap();

        assert!(staged.is_file());
        let generation = staged.parent().unwrap();
        for relative in festerm_windows_runtime::bundled_runtime_relative_paths() {
            assert!(!generation.join(relative).exists());
        }
    }

    #[test]
    fn re_staging_an_already_staged_helper_is_a_no_op() {
        // The daemon re-stages from its own `current_exe` on startup, so the
        // source and destination directories are the same file set.
        let fixture = staging_fixture();
        let packaged = fixture.0.join("festerm-sessiond.exe");
        std::fs::write(&packaged, b"signed helper bytes").unwrap();
        for relative in festerm_windows_runtime::bundled_runtime_relative_paths() {
            let source = fixture.0.join(&relative);
            std::fs::create_dir_all(source.parent().unwrap()).unwrap();
            std::fs::write(&source, b"sidecar").unwrap();
        }
        let staged = stage_windows_daemon(&packaged, &fixture.0).unwrap();

        let restaged = stage_windows_daemon(&staged, &fixture.0).unwrap();

        assert_eq!(restaged, staged);
        for relative in festerm_windows_runtime::bundled_runtime_relative_paths() {
            assert_eq!(
                std::fs::read(staged.parent().unwrap().join(relative)).unwrap(),
                b"sidecar"
            );
        }
    }

    #[test]
    fn a_stale_generation_directory_is_pruned_while_a_live_one_is_kept() {
        let fixture = staging_fixture();
        let packaged = fixture.0.join("festerm-sessiond.exe");
        std::fs::write(&packaged, b"signed helper bytes").unwrap();
        let helpers = fixture.0.join("helpers");
        let live = helpers.join("festerm-sessiond-0.2.0-x86_64");
        let stale = helpers.join("festerm-sessiond-0.1.0-x86_64");
        for generation in [&live, &stale] {
            std::fs::create_dir_all(generation.join("runtime/conpty")).unwrap();
            std::fs::write(generation.join("runtime/conpty/conpty.dll"), b"dll").unwrap();
        }
        let endpoint = fixture.0.join("live-endpoint");
        std::fs::write(&endpoint, b"live endpoint").unwrap();
        let registry = serde_json::json!({
            "sessions": {
                "live": {
                    "name": "live",
                    "pid": std::process::id(),
                    "socket": endpoint.to_string_lossy(),
                    // Recorded identities keep the executable name, so an
                    // older daemon stays recognisable to a newer pruner.
                    "helper_identity": "festerm-sessiond-0.2.0-x86_64.exe"
                }
            }
        });
        std::fs::write(
            fixture.0.join("registry.json"),
            serde_json::to_vec(&registry).unwrap(),
        )
        .unwrap();

        stage_windows_daemon(&packaged, &fixture.0).unwrap();

        assert!(live.is_dir(), "a live generation keeps its whole directory");
        assert!(!stale.exists(), "an unreferenced generation is removed");
    }

    #[test]
    fn windows_packaged_helper_prefers_the_immutable_release_name() {
        let fixture = RegistryFixture::new();
        let legacy = fixture.0.join("festerm-sessiond.exe");
        let versioned = fixture.0.join(windows_packaged_daemon_name());
        std::fs::write(&legacy, b"legacy").unwrap();
        assert_eq!(resolve_windows_packaged_daemon(&fixture.0), legacy);

        std::fs::write(&versioned, b"current").unwrap();
        assert_eq!(resolve_windows_packaged_daemon(&fixture.0), versioned);
    }

    #[cfg(windows)]
    #[test]
    fn windows_packaged_helper_cleanup_waits_for_legacy_daemon_exit() {
        let fixture = RegistryFixture::new();
        let package_directory = fixture.0.join("package");
        std::fs::create_dir(&package_directory).unwrap();
        let current = package_directory.join(windows_packaged_daemon_name());
        let superseded = package_directory.join("festerm-sessiond-0.2.0.exe");
        let legacy = package_directory.join("festerm-sessiond.exe");
        std::fs::write(&current, b"current").unwrap();
        std::fs::write(&superseded, b"superseded").unwrap();
        std::fs::write(&legacy, b"legacy").unwrap();
        let live_registry = serde_json::json!({
            "sessions": {
                "legacy-live": {
                    "name": "legacy-live",
                    "pid": std::process::id(),
                    "socket": "legacy-endpoint"
                }
            }
        });
        std::fs::write(
            fixture.0.join("registry.json"),
            serde_json::to_vec(&live_registry).unwrap(),
        )
        .unwrap();

        prune_packaged_windows_daemons(&package_directory, &current, &fixture.0).unwrap();
        assert!(current.is_file());
        assert!(legacy.is_file());
        assert!(!superseded.exists());

        std::fs::write(fixture.0.join("registry.json"), br#"{"sessions":{}}"#).unwrap();
        prune_packaged_windows_daemons(&package_directory, &current, &fixture.0).unwrap();
        assert!(current.is_file());
        assert!(!legacy.exists());
    }

    #[test]
    fn a_rebuilt_helper_replaces_an_unreferenced_staged_copy() {
        let fixture = staging_fixture();
        let packaged = fixture.0.join("festerm-sessiond.exe");
        std::fs::write(&packaged, b"second build").unwrap();
        let helpers = fixture.0.join("helpers");
        let identity = windows_helper_identity();
        let generation = helpers.join(helper_generation_directory(&identity));
        std::fs::create_dir_all(&generation).unwrap();
        std::fs::write(generation.join(&identity), b"first build").unwrap();

        let staged = stage_windows_daemon(&packaged, &fixture.0).unwrap();
        assert_eq!(std::fs::read(staged).unwrap(), b"second build");
    }

    #[test]
    fn a_rebuilt_helper_is_refused_while_a_live_session_still_runs_the_staged_copy() {
        let fixture = staging_fixture();
        let packaged = fixture.0.join("festerm-sessiond.exe");
        std::fs::write(&packaged, b"second build").unwrap();
        let helpers = fixture.0.join("helpers");
        let identity = windows_helper_identity();
        let generation = helpers.join(helper_generation_directory(&identity));
        std::fs::create_dir_all(&generation).unwrap();
        std::fs::write(generation.join(&identity), b"first build").unwrap();
        let endpoint = fixture.0.join("live-endpoint");
        std::fs::write(&endpoint, b"live endpoint").unwrap();
        let registry = serde_json::json!({
            "sessions": {
                "live": {
                    "name": "live",
                    "pid": std::process::id(),
                    "socket": endpoint.to_string_lossy(),
                    "helper_identity": identity
                }
            }
        });
        std::fs::write(
            fixture.0.join("registry.json"),
            serde_json::to_vec(&registry).unwrap(),
        )
        .unwrap();

        let error = stage_windows_daemon(&packaged, &fixture.0)
            .expect_err("a live generation must keep its own helper image")
            .to_string();
        assert!(error.contains("a live session is still running it"));
        assert_eq!(
            std::fs::read(generation.join(&identity)).unwrap(),
            b"first build"
        );
    }

    #[test]
    fn byte_identical_helpers_match_across_read_chunk_boundaries() {
        let fixture = RegistryFixture::new();
        let left = fixture.0.join("left.bin");
        let right = fixture.0.join("right.bin");
        let bytes: Vec<u8> = (0..(192 * 1024 + 7)).map(|index| index as u8).collect();
        std::fs::write(&left, &bytes).unwrap();
        std::fs::write(&right, &bytes).unwrap();
        assert!(files_match(&left, &right).unwrap());

        let mut divergent = bytes.clone();
        *divergent.last_mut().unwrap() ^= 0xff;
        std::fs::write(&right, &divergent).unwrap();
        assert!(!files_match(&left, &right).unwrap());
    }

    #[test]
    fn an_unreadable_record_costs_only_its_own_session() {
        let registry: SessionRegistry = serde_json::from_value(serde_json::json!({
            "sessions": {
                "readable": {
                    "name": "readable",
                    "pid": 1,
                    "socket": "readable.sock"
                },
                "future": {
                    "name": "future",
                    "socket": { "transport": "quic" },
                    "protocol_version": 9
                }
            }
        }))
        .expect("one unreadable record must not fail the whole registry");
        assert!(registry.sessions.contains_key("readable"));
        assert_eq!(registry.unreadable.get("future"), Some(&Some(9)));

        let error = connect_existing_in_registry(&registry, "future")
            .err()
            .expect("an unreadable record must not look like a missing session")
            .to_string();
        assert!(error.contains("protocol 9"));
        assert!(error.contains(&format!("supports protocol {PROTOCOL_VERSION}")));
    }

    #[test]
    fn an_unreadable_record_without_an_epoch_still_explains_itself() {
        let registry: SessionRegistry = serde_json::from_value(serde_json::json!({
            "sessions": { "future": { "socket": 42 } }
        }))
        .unwrap();
        assert_eq!(registry.unreadable.get("future"), Some(&None));
        let error = connect_existing_in_registry(&registry, "future")
            .err()
            .expect("an unreadable record must fail before connecting")
            .to_string();
        assert!(error.contains("cannot read"));
    }
}
