//! Sequential rooted-file client for an already verified, separate legacy or
//! HOST file stream (ADR 0067). This does not authenticate HOST roles or attach a
//! terminal. Callers own local staging/publication and explicit replacement consent.
use crate::{
    file_protocol::{self as rpc, Operation, Result as Reply},
    protocol::{Target, DESCRIPTION, DISCOVER},
    wire::{write_frame, DEADLINE},
};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fmt, future::Future, io, pin::Pin, sync::Arc};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

/// Ephemeral foreground navigation intent for a newly authenticated Files
/// opening. This is neither a persisted destination nor filesystem authority.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum NavigationPreference {
    #[default]
    DefaultStart,
    ChooseLocation,
}

/// Fixed receiving boundary only; no host, path, account or response payload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpeningPhase {
    HostDescription,
    Ready,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UploadCheckpointEvent {
    BeforeBegin,
    BeginAcknowledged,
    BeginRefused { code: rpc::ErrorCode },
    BeginUncertain,
    BeforeFinish,
    FinishAcknowledged { size: u64 },
    FinishRefused { code: rpc::ErrorCode },
    FinishUncertain,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UploadCheckpointError;
impl fmt::Display for UploadCheckpointError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("upload recovery could not be recorded")
    }
}
impl std::error::Error for UploadCheckpointError {}

pub type UploadCheckpointFuture<'a> =
    Pin<Box<dyn Future<Output = std::result::Result<(), UploadCheckpointError>> + Send + 'a>>;

pub type UploadProgress<'a> = &'a mut (dyn FnMut(u64) -> io::Result<()> + Send);

/// An optional operation journal. Returning success for either `Before` event
/// certifies that the intent is durable before the client can send the request.
/// A dropped future may leave the latest durable intent without settlement.
pub trait UploadCheckpoint: Send {
    fn record(&mut self, event: UploadCheckpointEvent) -> UploadCheckpointFuture<'_>;
}

#[derive(Clone, Copy)]
pub(crate) enum UploadInterruption {
    NoRequest,
    StageMayExist,
    PublicationMayHaveOccurred,
}

pub(crate) struct UploadObservation<'checkpoint, 'interruption, 'progress> {
    pub checkpoint: &'checkpoint mut dyn UploadCheckpoint,
    pub interruption: &'interruption mut UploadInterruption,
    pub progress: Option<UploadProgress<'progress>>,
}

impl UploadObservation<'_, '_, '_> {
    fn report(&mut self, bytes: u64) -> io::Result<()> {
        self.progress
            .as_mut()
            .map_or(Ok(()), |progress| progress(bytes))
    }
}

#[derive(Debug)]
pub enum Error {
    Closed,
    Cancelled,
    Deadline,
    Invalid,
    Protocol,
    Transport(io::ErrorKind),
    OpeningTransport {
        phase: OpeningPhase,
        kind: io::ErrorKind,
    },
    LocalIo(io::ErrorKind),
    UploadCheckpoint(UploadCheckpointError),
    /// Local I/O ended, but closing its connection-local transfer handle was
    /// not confirmed. Preserve both failures; never retry the transfer.
    CleanupFailed {
        operation: Box<Error>,
        cleanup: Box<Error>,
    },
    Remote {
        code: rpc::ErrorCode,
        recovery_path: Option<String>,
    },
    /// The finish may have published. Never reconnect and replay it.
    UncertainFinish(Box<Error>),
    /// The reviewed deletion may have completed. Never replay it.
    UncertainDelete(Box<Error>),
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => f.write_str("rooted file stream is closed"),
            Self::Cancelled => f.write_str("rooted file operation cancelled"),
            Self::Deadline => f.write_str("rooted file operation deadline exceeded"),
            Self::Invalid => f.write_str("invalid rooted file operation"),
            Self::Protocol => f.write_str("rooted file protocol refused"),
            Self::Transport(kind) => write!(f, "rooted file transport failed ({kind:?})"),
            Self::OpeningTransport { phase, kind } => {
                let frame = match phase {
                    OpeningPhase::HostDescription => "receiving host details",
                    OpeningPhase::Ready => "awaiting host confirmation",
                };
                write!(f, "rooted file transport failed {frame} ({kind:?})")
            }
            Self::LocalIo(kind) => write!(f, "local transfer I/O failed ({kind:?})"),
            Self::UploadCheckpoint(error) => fmt::Display::fmt(error, f),
            Self::CleanupFailed { operation, cleanup } => write!(
                f,
                "{operation}; transfer handle cleanup could not be confirmed: {cleanup}"
            ),
            Self::Remote { code, .. } => write!(f, "rooted file operation refused ({code:?})"),
            Self::UncertainDelete(cause) => {
                write!(f, "delete result is uncertain; do not replay: {cause}")
            }
            Self::UncertainFinish(cause) => write!(
                f,
                "upload publication is uncertain; do not replay finish: {cause}"
            ),
        }
    }
}
impl std::error::Error for Error {}
impl Error {
    fn during_opening(self, phase: OpeningPhase) -> Self {
        match self {
            Self::Transport(kind) => Self::OpeningTransport { phase, kind },
            other => other,
        }
    }
}
type Result<T> = std::result::Result<T, Error>;

/// Fixed negative probes for the opt-in provider/native-files lab only.
/// Normal shipping builds do not enable the existing `testing` feature.
#[cfg(feature = "testing")]
#[derive(Clone, Copy, Debug)]
pub enum BoundaryProbe {
    ParentTraversal,
    Backslash,
    DrivePath,
    ReservedName,
    ReadOnlyMkdir,
    ReadOnlyUpload,
}

#[cfg(feature = "testing")]
fn validate_boundary_leaf(leaf: &str) -> Result<()> {
    if !leaf.starts_with("festerm-boundary-")
        || !(32..=64).contains(&leaf.len())
        || !leaf
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(Error::Invalid);
    }
    Ok(())
}

#[cfg(feature = "testing")]
fn boundary_operation(probe: BoundaryProbe, leaf: &str) -> Result<Operation> {
    validate_boundary_leaf(leaf)?;
    Ok(match probe {
        BoundaryProbe::ParentTraversal => Operation::OpenRead {
            path: format!("/../{leaf}/outside.txt"),
        },
        BoundaryProbe::Backslash => Operation::OpenRead {
            path: format!("/{leaf}\\outside.txt"),
        },
        BoundaryProbe::DrivePath => Operation::OpenRead {
            path: format!("C:/{leaf}/outside.txt"),
        },
        BoundaryProbe::ReservedName => Operation::OpenRead {
            path: format!("/{leaf}/.festerm-transfer-probe"),
        },
        BoundaryProbe::ReadOnlyMkdir => Operation::Mkdir {
            path: format!("/{leaf}/denied-mkdir"),
        },
        BoundaryProbe::ReadOnlyUpload => Operation::BeginUpload {
            path: format!("/{leaf}/denied-upload"),
            size: "0".into(),
            expected: None,
        },
    })
}

/// A connection-local handle; it cannot authorize a coincidentally equal handle
/// on another stream. EOF does not close it: call `close` explicitly.
pub struct Handle {
    id: u32,
    connection: Arc<()>,
    issued: u32,
}
enum State {
    EntryReview,
    Directory {
        metadata: Option<ReadablePathMetadata>,
    },
    Read {
        path: String,
        size: u64,
        modified_ms: Option<String>,
        strict: bool,
    },
    Upload {
        size: u64,
        written: u64,
    },
}
#[derive(Clone, Debug)]
pub struct ReadablePathMetadata {
    pub metadata: rpc::Metadata,
    pub read_only: bool,
}
pub struct Page {
    pub entries: Vec<rpc::ReadableEntry>,
    pub done: bool,
    pub skipped: u16,
}
pub struct Chunk {
    pub bytes: Vec<u8>,
    pub eof: bool,
}

/// Current guarded transfers understand the new namespace while retaining the
/// historical Open2 bytes against a historical description.
#[derive(Clone, Copy)]
enum HostOpening {
    Legacy,
    Reviewed,
    #[cfg(feature = "host-routing")]
    Current,
}

pub struct Client<S> {
    stream: Option<S>,
    capabilities: rpc::Capabilities,
    operations: Option<rpc::OperationCapabilities>,
    locations: Option<Vec<rpc::FileLocation>>,
    locations_scope: bool,
    next_id: u32,
    handles: HashMap<u32, (u32, State)>,
    connection: Arc<()>,
    cancel: CancellationToken,
    #[cfg(feature = "host-routing")]
    host_guard: Option<crate::host_client::ordinary::OrdinaryAccountGuard>,
}

async fn bounded<T>(
    cancel: &CancellationToken,
    work: impl std::future::Future<Output = Result<T>>,
) -> Result<T> {
    bounded_until(cancel, tokio::time::Instant::now() + DEADLINE, work).await
}
async fn bounded_until<T>(
    cancel: &CancellationToken,
    deadline: tokio::time::Instant,
    work: impl std::future::Future<Output = Result<T>>,
) -> Result<T> {
    tokio::select! { biased;
        _ = cancel.cancelled() => Err(Error::Cancelled),
        result = tokio::time::timeout_at(deadline, work) => result.map_err(|_| Error::Deadline)?,
    }
}

async fn range_step<T>(
    cancel: &CancellationToken,
    deadline: tokio::time::Instant,
    work: impl std::future::Future<Output = Result<T>>,
) -> Result<T> {
    use std::task::Poll;

    let check = || {
        if cancel.is_cancelled() {
            Err(Error::Cancelled)
        } else if tokio::time::Instant::now() >= deadline {
            Err(Error::Deadline)
        } else {
            Ok(())
        }
    };
    tokio::pin!(work);
    // Tokio's timer rounds to a millisecond tick. Check the exact deadline
    // on each poll, and fence a result that became late during the poll.
    let guarded = std::future::poll_fn(|context| {
        if let Err(error) = check() {
            return Poll::Ready(Err(error));
        }
        let result = work.as_mut().poll(context);
        if let Err(error) = check() {
            return Poll::Ready(Err(error));
        }
        result
    });
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(Error::Cancelled),
        _ = tokio::time::sleep_until(deadline) => Err(Error::Deadline),
        result = guarded => result,
    }
}
fn transport(error: io::Error) -> Error {
    Error::Transport(error.kind())
}
fn json<T: serde::Serialize>(value: &T) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|_| Error::Invalid)
}
// Check the expected kind and this operation's bound BEFORE allocating, rather
// than accepting another bridge frame's larger allocation allowance.
async fn frame(stream: &mut (impl AsyncRead + Unpin), kind: u8, maximum: usize) -> Result<Vec<u8>> {
    let mut header = [0; 5];
    stream.read_exact(&mut header).await.map_err(transport)?;
    let length = u32::from_be_bytes(header[1..].try_into().map_err(|_| Error::Protocol)?) as usize;
    if header[0] != kind || length > maximum {
        return Err(Error::Protocol);
    }
    let mut bytes = vec![0; length];
    stream.read_exact(&mut bytes).await.map_err(transport)?;
    Ok(bytes)
}
fn capabilities(value: &rpc::Capabilities) -> Result<()> {
    if value.version != rpc::VERSION
        || value.chunk_limit == 0
        || value.chunk_limit > rpc::CHUNK_LIMIT
        || value.page_limit == 0
        || value.page_limit > rpc::PAGE_LIMIT
        || value.handle_limit == 0
        || value.handle_limit > rpc::HANDLE_LIMIT
    {
        return Err(Error::Protocol);
    }
    Ok(())
}
fn target(value: &Target) -> Result<()> {
    if value.pid == 0
        || value.name.is_empty()
        || value.name.len() > 128
        || value.name.chars().any(char::is_control)
        || value
            .generation
            .parse::<u128>()
            .ok()
            .is_none_or(|n| n.to_string() != value.generation)
    {
        return Err(Error::Invalid);
    }
    Ok(())
}
fn path(value: &str) -> Result<()> {
    if rpc::valid_path(value) {
        Ok(())
    } else {
        Err(Error::Invalid)
    }
}
fn metadata(value: &rpc::Metadata) -> Result<u64> {
    let size = rpc::decimal(&value.size).ok_or(Error::Protocol)?;
    if value
        .modified_ms
        .as_ref()
        .is_some_and(|value| rpc::decimal(value).is_none())
        || matches!(value.kind, rpc::Kind::Directory) && size != 0
    {
        return Err(Error::Protocol);
    }
    Ok(size)
}
fn recovery_path(value: &str) -> bool {
    let Some((parent, name)) = value.rsplit_once('/') else {
        return false;
    };
    name.len() <= 255
        && name.to_ascii_lowercase().starts_with(".festerm-transfer-")
        && rpc::valid_name(&name.replacen(".festerm-transfer-", "recovery-", 1))
        && rpc::valid_path(&format!("{parent}/recovery"))
}
async fn response(stream: &mut (impl AsyncRead + Unpin), id: u32) -> Result<rpc::Response> {
    let bytes = frame(stream, rpc::RESPONSE, rpc::JSON_LIMIT).await?;
    let value: rpc::Response = serde_json::from_slice(&bytes).map_err(|_| Error::Protocol)?;
    if value.id != id
        || value.result.is_some() == value.error.is_some()
        || value.recovery_path.as_ref().is_some_and(|path| {
            value.error != Some(rpc::ErrorCode::RecoveryRequired) || !recovery_path(path)
        })
    {
        return Err(Error::Protocol);
    }
    Ok(value)
}

async fn response_with_data(
    stream: &mut (impl AsyncRead + Unpin),
    id: u32,
    chunk_limit: usize,
) -> Result<(rpc::Response, Option<Vec<u8>>)> {
    let value = response(stream, id).await?;
    let data = if let Some(Reply::Read { length, .. }) = &value.result {
        if *length as usize > chunk_limit {
            return Err(Error::Protocol);
        }
        let bytes = frame(stream, rpc::DATA, *length as usize + 4).await?;
        if bytes.len() != *length as usize + 4 || bytes[..4] != id.to_be_bytes() {
            return Err(Error::Protocol);
        }
        Some(bytes[4..].to_vec())
    } else {
        None
    };
    Ok((value, data))
}

fn checked_chunk(
    reply: Reply,
    bytes: Option<Vec<u8>>,
    offset: u64,
    size: u64,
    length: u32,
) -> Option<Chunk> {
    let expected = (size - offset).min(u64::from(length));
    match (reply, bytes) {
        (
            Reply::Read {
                offset: got,
                length: got_length,
                eof,
            },
            Some(bytes),
        ) if rpc::decimal(&got) == Some(offset)
            && u64::from(got_length) == expected
            && bytes.len() as u64 == expected
            && eof == (offset + expected == size) =>
        {
            Some(Chunk { bytes, eof })
        }
        _ => None,
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> Client<S> {
    /// Consumes one already host-key-verified discovery stream and checks its
    /// exact advertised target. `None` means disabled, never terminal authority.
    pub async fn discover(
        mut stream: S,
        expected: &Target,
        cancel: &CancellationToken,
    ) -> Result<Option<rpc::Capabilities>> {
        target(expected)?;
        bounded(cancel, async {
            write_frame(&mut stream, DISCOVER, &rpc::DISCOVERY_VERSION.to_be_bytes())
                .await
                .map_err(transport)?;
            let bytes = frame(&mut stream, DESCRIPTION, 4096).await?;
            let value: rpc::Discovery =
                serde_json::from_slice(&bytes).map_err(|_| Error::Protocol)?;
            if value.version != rpc::DISCOVERY_VERSION || value.target != *expected {
                return Err(Error::Protocol);
            }
            if let Some(value) = &value.filesystem {
                capabilities(value)?;
            }
            Ok(value.filesystem)
        })
        .await
    }
    /// Consumes a new separate, already host-key-verified stream. No reconnect,
    /// credential lookup or terminal admission occurs in this client.
    pub async fn open(mut stream: S, expected: Target, cancel: CancellationToken) -> Result<Self> {
        target(&expected)?;
        let capabilities = bounded(&cancel, async {
            write_frame(
                &mut stream,
                rpc::OPEN,
                &json(&rpc::Open {
                    version: rpc::VERSION,
                    target: expected,
                })?,
            )
            .await
            .map_err(transport)?;
            let value = response(&mut stream, 0).await?;
            match (value.result, value.error) {
                (
                    Some(Reply::Ready {
                        capabilities: value,
                    }),
                    None,
                ) => {
                    capabilities(&value)?;
                    Ok(value)
                }
                (None, Some(code)) => Err(Error::Remote {
                    code,
                    recovery_path: value.recovery_path,
                }),
                _ => Err(Error::Protocol),
            }
        })
        .await?;
        Ok(Self {
            stream: Some(stream),
            capabilities,
            operations: None,
            locations: None,
            locations_scope: false,
            next_id: 0,
            handles: HashMap::new(),
            connection: Arc::new(()),
            cancel,
            #[cfg(feature = "host-routing")]
            host_guard: None,
        })
    }
    /// Only after ordinary Files-role authentication on the actual verified
    /// channel. No discovery, proof, credentials or terminal fallback occurs.
    /// None confirms the authenticated scope has files disabled.
    pub async fn open_host(
        stream: S,
        host: &festerm_host_protocol::HostId,
        installation: &festerm_host_protocol::HostId,
        cancel: CancellationToken,
    ) -> Result<Option<(Self, rpc::HostScope)>> {
        Self::open_host_checked(
            stream,
            host,
            installation,
            None,
            || Ok(()),
            cancel,
            HostOpening::Legacy,
        )
        .await
    }

    /// Explicit reviewed-operation negotiation; never falls back to Open2.
    pub async fn open_host_reviewed(
        stream: S,
        host: &festerm_host_protocol::HostId,
        installation: &festerm_host_protocol::HostId,
        cancel: CancellationToken,
    ) -> Result<Option<(Self, rpc::HostScope)>> {
        Self::open_host_checked(
            stream,
            host,
            installation,
            None,
            || Ok(()),
            cancel,
            HostOpening::Reviewed,
        )
        .await
    }

    #[cfg(feature = "host-routing")]
    pub(crate) async fn open_host_guarded(
        stream: S,
        host: &festerm_host_protocol::HostId,
        installation: &festerm_host_protocol::HostId,
        pinned: Option<&rpc::HostScope>,
        guard: crate::host_client::ordinary::OrdinaryAccountGuard,
        cancel: CancellationToken,
    ) -> Result<Option<(Self, rpc::HostScope)>> {
        Self::open_host_guarded_version(
            stream,
            host,
            installation,
            pinned,
            guard,
            cancel,
            HostOpening::Current,
        )
        .await
    }
    #[cfg(feature = "host-routing")]
    pub(crate) async fn open_host_guarded_reviewed(
        stream: S,
        host: &festerm_host_protocol::HostId,
        installation: &festerm_host_protocol::HostId,
        pinned: Option<&rpc::HostScope>,
        guard: crate::host_client::ordinary::OrdinaryAccountGuard,
        cancel: CancellationToken,
    ) -> Result<Option<(Self, rpc::HostScope)>> {
        Self::open_host_guarded_version(
            stream,
            host,
            installation,
            pinned,
            guard,
            cancel,
            HostOpening::Reviewed,
        )
        .await
    }

    #[cfg(feature = "host-routing")]
    async fn open_host_guarded_version(
        stream: S,
        host: &festerm_host_protocol::HostId,
        installation: &festerm_host_protocol::HostId,
        pinned: Option<&rpc::HostScope>,
        guard: crate::host_client::ordinary::OrdinaryAccountGuard,
        cancel: CancellationToken,
        opening: HostOpening,
    ) -> Result<Option<(Self, rpc::HostScope)>> {
        let current = guard.clone();
        let opened = Self::open_host_checked(
            stream,
            host,
            installation,
            pinned,
            move || current.check().map_err(|_| Error::Cancelled),
            cancel,
            opening,
        )
        .await?;
        Ok(opened.map(|(mut client, scope)| {
            client.host_guard = Some(guard);
            (client, scope)
        }))
    }

    async fn open_host_checked(
        mut stream: S,
        host: &festerm_host_protocol::HostId,
        installation: &festerm_host_protocol::HostId,
        pinned: Option<&rpc::HostScope>,
        current: impl Fn() -> Result<()>,
        cancel: CancellationToken,
        opening: HostOpening,
    ) -> Result<Option<(Self, rpc::HostScope)>> {
        current()?;
        let description = bounded(&cancel, async {
            let bytes = frame(&mut stream, rpc::HOST_DESCRIPTION, 4096)
                .await
                .map_err(|error| error.during_opening(OpeningPhase::HostDescription))?;
            let description: rpc::HostDescription =
                serde_json::from_slice(&bytes).map_err(|_| Error::Protocol)?;
            if !matches!(
                description.version,
                rpc::HOST_VERSION | rpc::HOST_LOCATIONS_VERSION
            ) || description.version == rpc::HOST_LOCATIONS_VERSION
                && matches!(opening, HostOpening::Legacy)
                || &description.scope.host != host
                || &description.scope.installation != installation
                || description.scope.validate().is_err()
                || pinned.is_some_and(|expected| expected != &description.scope)
            {
                return Err(Error::Protocol);
            }
            if description.version == rpc::HOST_LOCATIONS_VERSION
                && description.filesystem.is_none()
            {
                return Err(Error::Protocol);
            }
            if let Some(caps) = &description.filesystem {
                capabilities(caps)?;
            }
            Ok(description)
        })
        .await?;
        current()?;
        let Some(caps) = description.filesystem else {
            return Ok(None);
        };
        let version = if description.version == rpc::HOST_LOCATIONS_VERSION {
            rpc::HOST_LOCATIONS_VERSION
        } else if matches!(opening, HostOpening::Reviewed) {
            rpc::HOST_REVIEWED_VERSION
        } else {
            rpc::HOST_VERSION
        };
        let operations = bounded(&cancel, async {
            write_frame(
                &mut stream,
                rpc::OPEN,
                &json(&rpc::HostOpen {
                    version,
                    scope: description.scope.clone(),
                })?,
            )
            .await
            .map_err(transport)?;
            match response(&mut stream, 0)
                .await
                .map_err(|error| error.during_opening(OpeningPhase::Ready))?
            {
                rpc::Response {
                    result: Some(Reply::Ready { capabilities }),
                    error: None,
                    ..
                } if version == rpc::HOST_VERSION && capabilities == caps => Ok(None),
                rpc::Response {
                    result: Some(Reply::ReadyV3 { capabilities }),
                    error: None,
                    ..
                } if matches!(
                    version,
                    rpc::HOST_REVIEWED_VERSION | rpc::HOST_LOCATIONS_VERSION
                ) && capabilities.validate(&caps)
                    && (version == rpc::HOST_LOCATIONS_VERSION
                        || !capabilities.allows_read_links())
                    && (version != rpc::HOST_LOCATIONS_VERSION
                        || capabilities.allows_locations()
                            && capabilities.allows_start_directory()) =>
                {
                    Ok(Some(capabilities))
                }
                rpc::Response {
                    result: None,
                    error: Some(code),
                    recovery_path,
                    ..
                } => Err(Error::Remote {
                    code,
                    recovery_path,
                }),
                _ => Err(Error::Protocol),
            }
        })
        .await?;
        current()?;
        Ok(Some((
            Self {
                stream: Some(stream),
                capabilities: caps,
                operations,
                locations: None,
                locations_scope: description.version == rpc::HOST_LOCATIONS_VERSION,
                next_id: 0,
                handles: HashMap::new(),
                connection: Arc::new(()),
                cancel,
                #[cfg(feature = "host-routing")]
                host_guard: None,
            },
            description.scope,
        )))
    }
    pub fn capabilities(&self) -> &rpc::Capabilities {
        &self.capabilities
    }
    /// Capability negotiated on this stream. Current authority is checked by each RPC.
    pub fn read_links_advertised(&self) -> bool {
        self.locations_scope
            && self
                .operations
                .as_ref()
                .is_some_and(rpc::OperationCapabilities::allows_read_links)
    }
    /// Observed operation capability only; never proof of current remote consent.
    pub fn delete_advertised(&self) -> bool {
        self.operations
            .as_ref()
            .is_some_and(|ops| ops.allows_delete())
    }

    /// Returns the prepared namespace binding only when advertised on this
    /// stream. Compare it after a fresh authenticated opening and before work.
    pub async fn recovery_binding(&mut self) -> Result<Option<rpc::RecoveryBinding>> {
        self.ready()?;
        if !self
            .operations
            .as_ref()
            .is_some_and(rpc::OperationCapabilities::allows_recovery_binding)
        {
            return Ok(None);
        }
        match self.exchange(Operation::RecoveryBinding {}, None).await? {
            (Reply::RecoveryBinding { binding }, None) => Ok(Some(binding)),
            _ => self.protocol(),
        }
    }

    /// Current-grant locations; absent metadata is the unchanged singleton.
    pub async fn locations(&mut self) -> Result<Option<Vec<rpc::FileLocation>>> {
        self.ready()?;
        if !self.locations_scope {
            return Ok(None);
        }
        if !self
            .operations
            .as_ref()
            .is_some_and(|ops| ops.allows_locations())
        {
            return self.protocol();
        }
        let (Reply::Locations { locations }, None) =
            self.exchange(Operation::Locations {}, None).await?
        else {
            return self.protocol();
        };
        if locations.is_empty()
            || locations.len() > rpc::LOCATION_LIMIT
            || locations.iter().any(|root| !root.validate())
            || locations
                .iter()
                .map(|root| &root.selector)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != locations.len()
        {
            return self.protocol();
        }
        self.locations = Some(locations.clone());
        Ok(Some(locations))
    }
    pub fn location_chooser(&self, path: &str) -> bool {
        self.locations_scope && path == "/"
    }
    pub fn location_metadata(&self) -> Option<&[rpc::FileLocation]> {
        self.locations.as_deref()
    }
    pub async fn start_directory(&mut self) -> Result<String> {
        self.ready()?;
        if !self
            .operations
            .as_ref()
            .is_some_and(|ops| ops.allows_start_directory())
        {
            return Ok("/".into());
        }
        match self.exchange(Operation::StartDirectory {}, None).await? {
            (Reply::StartDirectory { path }, None) => {
                if self.locations_scope
                    && path.as_str() != "/"
                    && !self.locations.as_ref().is_some_and(|roots| {
                        roots
                            .iter()
                            .any(|root| root.available && root.contains(path.as_str()))
                    })
                {
                    return self.protocol();
                }
                Ok(path.into())
            }
            _ => self.protocol(),
        }
    }

    /// Queries only advertised presentation metadata on the authenticated stream.
    /// Legacy peers receive no new request. The value is never a request path.
    pub async fn display_root(&mut self) -> Result<Option<rpc::DisplayRoot>> {
        self.ready()?;
        if !self
            .operations
            .as_ref()
            .is_some_and(|ops| ops.allows_display_root())
        {
            return Ok(None);
        }
        match self.exchange(Operation::DisplayRoot {}, None).await? {
            (Reply::DisplayRoot { root }, None) => Ok(Some(root)),
            _ => self.protocol(),
        }
    }

    pub fn available(&self) -> bool {
        self.stream.is_some() && !self.cancel.is_cancelled()
    }
    pub fn cancel(&mut self) {
        self.cancel.cancel();
        self.stream = None;
        self.handles.clear();
    }
    /// Negative-only local fence before caller-owned local publication. Checks
    /// stream/child cancellation and the captured account guard when present.
    /// An unguarded legacy client does not verify an account. This performs no
    /// network I/O and proves no remote liveness, current consent, or new grant.
    #[cfg(feature = "host-routing")]
    pub fn check_current(&mut self) -> Result<()> {
        self.ready()
    }
    fn check_authority(&mut self) -> Result<()> {
        #[cfg(feature = "host-routing")]
        if self
            .host_guard
            .as_ref()
            .is_some_and(|guard| guard.check().is_err())
        {
            self.cancel();
            return Err(Error::Cancelled);
        }
        if self.cancel.is_cancelled() {
            self.stream = None;
            return Err(Error::Cancelled);
        }
        Ok(())
    }
    fn ready(&mut self) -> Result<()> {
        self.check_authority()?;
        if self.stream.is_none() {
            return Err(Error::Closed);
        }
        Ok(())
    }
    fn protocol<T>(&mut self) -> Result<T> {
        self.stream = None;
        Err(Error::Protocol)
    }
    fn state(&self, handle: &Handle) -> Result<&State> {
        if !Arc::ptr_eq(&self.connection, &handle.connection) {
            return Err(Error::Invalid);
        }
        let (issued, state) = self.handles.get(&handle.id).ok_or(Error::Invalid)?;
        if *issued != handle.issued {
            return Err(Error::Invalid);
        }
        Ok(state)
    }
    fn capacity(&self) -> Result<()> {
        if self.handles.len() >= self.capabilities.handle_limit {
            Err(Error::Invalid)
        } else {
            Ok(())
        }
    }
    fn insert(&mut self, id: u32, state: State) -> Result<Handle> {
        if id == 0 || self.handles.contains_key(&id) {
            return self.protocol();
        }
        self.handles.insert(id, (self.next_id, state));
        Ok(Handle {
            id,
            connection: self.connection.clone(),
            issued: self.next_id,
        })
    }
    async fn exchange(
        &mut self,
        operation: Operation,
        data: Option<&[u8]>,
    ) -> Result<(Reply, Option<Vec<u8>>)> {
        self.ready()?;
        let Some(id) = self.next_id.checked_add(1) else {
            return self.protocol();
        };
        self.next_id = id;
        let strict_deadline = matches!(&operation, Operation::ReadPrefixDigest { .. });
        let bytes = json(&rpc::Request { id, operation })?;
        // Ownership moves into this future before I/O. Dropping the future,
        // cancellation, timeout or malformed input closes the stream immediately.
        let mut stream = self.stream.take().ok_or(Error::Closed)?;
        let work = async {
            write_frame(&mut stream, rpc::REQUEST, &bytes)
                .await
                .map_err(transport)?;
            if let Some(data) = data {
                let mut bytes = Vec::with_capacity(data.len() + 4);
                bytes.extend_from_slice(&id.to_be_bytes());
                bytes.extend_from_slice(data);
                write_frame(&mut stream, rpc::DATA, &bytes)
                    .await
                    .map_err(transport)?;
            }
            response_with_data(&mut stream, id, self.capabilities.chunk_limit).await
        };
        let received = if strict_deadline {
            range_step(&self.cancel, tokio::time::Instant::now() + DEADLINE, work).await?
        } else {
            bounded(&self.cancel, work).await?
        };
        self.stream = Some(stream);
        self.ready()?; // account/current-scope fence before disclosing the reply
        match received {
            (
                rpc::Response {
                    result: Some(reply),
                    error: None,
                    ..
                },
                data,
            ) => Ok((reply, data)),
            (
                rpc::Response {
                    result: None,
                    error: Some(code),
                    recovery_path,
                    ..
                },
                _,
            ) => Err(Error::Remote {
                code,
                recovery_path,
            }),
            _ => self.protocol(),
        }
    }
    /// Sends only a fixed lab negative probe, bypassing local path/write UX
    /// checks so a *remote* refusal can be distinguished from local rejection.
    /// Keeps exchange's account, cancellation, framing and deadline fences.
    #[cfg(feature = "testing")]
    pub async fn probe_boundary_refusal(
        &mut self,
        probe: BoundaryProbe,
        owned_leaf: &str,
    ) -> Result<rpc::ErrorCode> {
        let operation = boundary_operation(probe, owned_leaf)?;
        if matches!(
            probe,
            BoundaryProbe::ReadOnlyMkdir | BoundaryProbe::ReadOnlyUpload
        ) && self.capabilities.write
        {
            return Err(Error::Invalid);
        }
        match self.exchange(operation, None).await {
            Err(Error::Remote { code, .. }) => Ok(code),
            Err(error) => Err(error),
            // Unexpected acceptance is a failed test, never Finish/retry. Drop
            // the channel and let the server's existing handle cleanup run.
            Ok(_) => self.protocol(),
        }
    }

    /// Fixed lab-only deletion-preparation denial on the owned public canary.
    /// Never sends Delete/confirmation or exposes an arbitrary path or request.
    #[cfg(feature = "testing")]
    pub async fn probe_delete_off_refusal(&mut self, owned_leaf: &str) -> Result<rpc::ErrorCode> {
        validate_boundary_leaf(owned_leaf)?;
        self.ready()?;
        if !self.capabilities.write || self.delete_advertised() {
            return Err(Error::Invalid);
        }
        let path = format!("/{owned_leaf}/canary.txt");
        let info = self.stat(&path).await?;
        if !matches!(info.kind, rpc::Kind::File) {
            return self.protocol();
        }
        match self
            .exchange(
                Operation::ReviewEntry {
                    path,
                    purpose: rpc::ReviewPurpose::Delete,
                },
                None,
            )
            .await
        {
            Err(Error::Remote { code, .. }) => Ok(code),
            Err(error) => Err(error),
            // An accepted review is a failed test, never Delete/Close/retry.
            Ok(_) => self.protocol(),
        }
    }

    pub async fn ping(&mut self) -> Result<()> {
        match self.exchange(Operation::Ping {}, None).await? {
            (Reply::Pong, None) => Ok(()),
            _ => self.protocol(),
        }
    }
    pub async fn stat(&mut self, value: &str) -> Result<rpc::Metadata> {
        path(value)?;
        match self
            .exchange(Operation::Stat { path: value.into() }, None)
            .await?
        {
            (Reply::Stat { metadata: value }, None) if metadata(&value).is_ok() => Ok(value),
            _ => self.protocol(),
        }
    }
    pub async fn stat_readable_path(&mut self, value: &str) -> Result<ReadablePathMetadata> {
        if !self.read_links_advertised() {
            return Ok(ReadablePathMetadata {
                metadata: self.stat(value).await?,
                read_only: false,
            });
        }
        path(value)?;
        match self
            .exchange(Operation::StatReadable { path: value.into() }, None)
            .await?
        {
            (
                Reply::ReadableStat {
                    metadata: info,
                    read_only,
                },
                None,
            ) if metadata(&info).is_ok()
                && (!matches!(info.kind, rpc::Kind::Unsupported) || read_only) =>
            {
                Ok(ReadablePathMetadata {
                    metadata: info,
                    read_only,
                })
            }
            _ => self.protocol(),
        }
    }
    pub async fn open_directory(&mut self, value: &str) -> Result<Handle> {
        path(value)?;
        self.capacity()?;
        match self
            .exchange(Operation::OpenDirectory { path: value.into() }, None)
            .await?
        {
            (Reply::Directory { handle }, None) => {
                self.insert(handle, State::Directory { metadata: None })
            }
            _ => self.protocol(),
        }
    }
    pub async fn open_readable_directory(&mut self, value: &str) -> Result<Handle> {
        if !self.read_links_advertised() {
            return self.open_directory(value).await;
        }
        path(value)?;
        self.capacity()?;
        match self
            .exchange(
                Operation::OpenReadableDirectory { path: value.into() },
                None,
            )
            .await?
        {
            (
                Reply::ReadableDirectory {
                    handle,
                    metadata: info,
                    read_only,
                },
                None,
            ) if matches!(info.kind, rpc::Kind::Directory) && metadata(&info).is_ok() => self
                .insert(
                    handle,
                    State::Directory {
                        metadata: Some(ReadablePathMetadata {
                            metadata: info,
                            read_only,
                        }),
                    },
                ),
            _ => self.protocol(),
        }
    }
    /// Metadata and access captured by the open that created this directory cursor.
    pub fn directory_metadata(&self, handle: &Handle) -> Result<Option<&ReadablePathMetadata>> {
        match self.state(handle)? {
            State::Directory { metadata } => Ok(metadata.as_ref()),
            _ => Err(Error::Invalid),
        }
    }
    pub async fn read_directory(&mut self, handle: &Handle, limit: u16) -> Result<Page> {
        let directory_read_only = self.directory_metadata(handle)?.map(|info| info.read_only);
        if limit == 0 || limit > self.capabilities.page_limit {
            return Err(Error::Invalid);
        }
        let (entries, done, skipped) = match self
            .exchange(
                Operation::ReadDirectory {
                    handle: handle.id,
                    limit,
                },
                None,
            )
            .await?
        {
            (
                Reply::Entries {
                    entries,
                    done,
                    skipped,
                },
                None,
            ) if directory_read_only.is_none() && entries.len() <= usize::from(limit) => (
                entries
                    .into_iter()
                    .map(|entry| rpc::ReadableEntry {
                        name: entry.name,
                        kind: entry.kind,
                        read_only: false,
                    })
                    .collect::<Vec<_>>(),
                done,
                skipped,
            ),
            (
                Reply::ReadableEntries {
                    entries,
                    done,
                    skipped,
                },
                None,
            ) if directory_read_only.is_some() => (entries, done, skipped),
            _ => return self.protocol(),
        };
        if entries.len() > usize::from(limit)
            || entries.len() + usize::from(skipped) > usize::from(rpc::PAGE_LIMIT) * 4
            || entries.iter().any(|entry| {
                !rpc::valid_name(&entry.name)
                    || entry.name.contains('/')
                    || directory_read_only.is_some_and(|read_only| {
                        !entry.read_only
                            && (read_only || matches!(entry.kind, rpc::Kind::Unsupported))
                    })
            })
        {
            return self.protocol();
        }
        Ok(Page {
            entries,
            done,
            skipped,
        })
    }
    pub async fn review_entry(&mut self, value: &str) -> Result<(Handle, rpc::Metadata)> {
        self.ready()?;
        path(value)?;
        if !self.delete_advertised() {
            return Err(Error::Invalid);
        }
        self.capacity()?;
        match self
            .exchange(
                Operation::ReviewEntry {
                    path: value.into(),
                    purpose: rpc::ReviewPurpose::Delete,
                },
                None,
            )
            .await?
        {
            (
                Reply::EntryReview {
                    handle,
                    metadata: info,
                },
                None,
            ) if matches!(info.kind, rpc::Kind::File | rpc::Kind::Directory)
                && metadata(&info).is_ok() =>
            {
                let handle = self.insert(handle, State::EntryReview)?;
                Ok((handle, info))
            }
            _ => self.protocol(),
        }
    }
    /// Consumes one exact reviewed entry. Missing results are never replayed.
    pub async fn delete_reviewed(&mut self, review: &Handle) -> Result<()> {
        self.ready()?;
        if !self.delete_advertised() || !matches!(self.state(review)?, State::EntryReview) {
            return Err(Error::Invalid);
        }
        self.handles.remove(&review.id);
        match self
            .exchange(Operation::Delete { review: review.id }, None)
            .await
        {
            Ok((Reply::Deleted, None)) => Ok(()),
            Err(
                error @ Error::Remote {
                    code: rpc::ErrorCode::RecoveryRequired,
                    ..
                },
            ) => {
                self.cancel();
                Err(Error::UncertainDelete(Box::new(error)))
            }
            Err(error @ Error::Remote { .. }) => Err(error),
            Err(error) => {
                self.cancel();
                Err(Error::UncertainDelete(Box::new(error)))
            }
            _ => {
                self.cancel();
                Err(Error::UncertainDelete(Box::new(Error::Protocol)))
            }
        }
    }

    /// Strict acquisition for callers including exact replacement review.
    pub async fn open_read(&mut self, value: &str) -> Result<(Handle, rpc::Metadata)> {
        self.open_read_path(value, false).await
    }
    pub async fn open_readable_file(&mut self, value: &str) -> Result<(Handle, rpc::Metadata)> {
        let readable = self.read_links_advertised();
        self.open_read_path(value, readable).await
    }
    async fn open_read_path(
        &mut self,
        value: &str,
        readable: bool,
    ) -> Result<(Handle, rpc::Metadata)> {
        path(value)?;
        self.capacity()?;
        let path = value.into();
        let operation = if readable {
            Operation::OpenReadableFile { path }
        } else {
            Operation::OpenRead { path }
        };
        match self.exchange(operation, None).await? {
            (
                Reply::File {
                    handle,
                    metadata: info,
                },
                None,
            ) if matches!(info.kind, rpc::Kind::File) && metadata(&info).is_ok() => {
                let handle = self.insert(
                    handle,
                    State::Read {
                        path: value.into(),
                        size: metadata(&info)?,
                        modified_ms: info.modified_ms.clone(),
                        strict: !readable,
                    },
                )?;
                Ok((handle, info))
            }
            _ => self.protocol(),
        }
    }
    pub async fn read(&mut self, handle: &Handle, offset: u64, length: u32) -> Result<Chunk> {
        let size = match self.state(handle)? {
            State::Read { size, .. } => *size,
            _ => return Err(Error::Invalid),
        };
        if length == 0 || length as usize > self.capabilities.chunk_limit || offset > size {
            return Err(Error::Invalid);
        }
        let (reply, bytes) = self
            .exchange(
                Operation::Read {
                    handle: handle.id,
                    offset: offset.to_string(),
                    length,
                },
                None,
            )
            .await?;
        if let Some(chunk) = checked_chunk(reply, bytes, offset, size, length) {
            Ok(chunk)
        } else {
            self.protocol()
        }
    }

    /// Verifies the first `offset` bytes of this connection-local read handle.
    /// Older peers use bounded ordinary reads on the same handle. An advertised
    /// digest operation that fails is never retried as ordinary reads.
    pub async fn verify_read_prefix(
        &mut self,
        handle: &Handle,
        offset: u64,
        expected_digest: [u8; 32],
    ) -> Result<()> {
        let State::Read {
            size, modified_ms, ..
        } = self.state(handle)?
        else {
            return Err(Error::Invalid);
        };
        if offset > *size {
            return Err(Error::Invalid);
        }
        let digest = if self
            .operations
            .as_ref()
            .is_some_and(rpc::OperationCapabilities::allows_read_prefix_digest)
        {
            let (size, modified_ms) = (*size, modified_ms.clone());
            match self
                .exchange(
                    Operation::ReadPrefixDigest {
                        handle: handle.id,
                        offset: offset.to_string(),
                    },
                    None,
                )
                .await?
            {
                (
                    Reply::ReadPrefixDigest {
                        offset: echoed,
                        digest,
                        metadata: info,
                    },
                    None,
                ) if rpc::decimal(&echoed) == Some(offset)
                    && matches!(info.kind, rpc::Kind::File)
                    && metadata(&info).ok() == Some(size)
                    && info.modified_ms == modified_ms =>
                {
                    digest
                }
                _ => return self.protocol(),
            }
        } else {
            let mut hasher = Sha256::new();
            let mut position = 0;
            while position < offset {
                let length = (offset - position).min(self.capabilities.chunk_limit as u64) as u32;
                let chunk = self.read(handle, position, length).await?;
                hasher.update(&chunk.bytes);
                position += chunk.bytes.len() as u64;
            }
            hasher.finalize().into()
        };
        self.ready()?;
        if digest != expected_digest {
            return Err(Error::Remote {
                code: rpc::ErrorCode::Conflict,
                recovery_path: None,
            });
        }
        Ok(())
    }

    async fn read_range_to(
        &mut self,
        handle: &Handle,
        mut offset: u64,
        size: u64,
        sink: &mut (impl AsyncWrite + Unpin),
    ) -> Result<u64> {
        self.ready()?;
        let chunk_limit = self.capabilities.chunk_limit;
        let length = chunk_limit as u32;
        let Some(id) = self.next_id.checked_add(1) else {
            return self.protocol();
        };
        self.next_id = id;
        let bytes = json(&rpc::Request {
            id,
            operation: Operation::ReadRange {
                handle: handle.id,
                offset: offset.to_string(),
                length,
            },
        })?;
        // Retire the channel on any interrupted range. It may have undisclosed
        // continuation frames, so it cannot safely send Close or another request.
        let mut stream = self.stream.take().ok_or(Error::Closed)?;
        let deadline = tokio::time::Instant::now() + DEADLINE;
        range_step(&self.cancel, deadline, async {
            write_frame(&mut stream, rpc::REQUEST, &bytes)
                .await
                .map_err(transport)
        })
        .await?;
        for _ in 0..rpc::READ_RANGE_CHUNKS {
            self.check_authority()?;
            let (response, bytes) = range_step(
                &self.cancel,
                deadline,
                response_with_data(&mut stream, id, chunk_limit),
            )
            .await?;
            self.check_authority()?;
            let reply = match (response.result, response.error) {
                (Some(reply), None) => reply,
                (None, Some(code)) => {
                    return Err(Error::Remote {
                        code,
                        recovery_path: response.recovery_path,
                    });
                }
                _ => return Err(Error::Protocol),
            };
            let chunk = checked_chunk(reply, bytes, offset, size, length).ok_or(Error::Protocol)?;
            range_step(&self.cancel, deadline, async {
                sink.write_all(&chunk.bytes)
                    .await
                    .map_err(|error| Error::LocalIo(error.kind()))
            })
            .await?;
            offset += chunk.bytes.len() as u64;
            if chunk.eof {
                break;
            }
        }
        self.stream = Some(stream);
        self.ready()?;
        Ok(offset)
    }
    pub async fn begin_upload(
        &mut self,
        value: &str,
        size: u64,
        expected: Option<&Handle>,
    ) -> Result<Handle> {
        self.validate_upload_begin(value, expected)?;
        match self
            .exchange(
                Operation::BeginUpload {
                    path: value.into(),
                    size: size.to_string(),
                    expected: expected.map(|handle| handle.id),
                },
                None,
            )
            .await?
        {
            (Reply::Upload { handle }, None) => {
                self.insert(handle, State::Upload { size, written: 0 })
            }
            _ => self.protocol(),
        }
    }
    fn validate_upload_begin(&self, value: &str, expected: Option<&Handle>) -> Result<()> {
        path(value)?;
        self.capacity()?;
        if !self.capabilities.write
            || self
                .handles
                .values()
                .any(|(_, state)| matches!(state, State::Upload { .. }))
        {
            return Err(Error::Invalid);
        }
        if let Some(handle) = expected {
            if !matches!(self.state(handle)?, State::Read { path, strict: true, .. } if path == value)
            {
                return Err(Error::Invalid);
            }
        }
        Ok(())
    }
    pub async fn write(&mut self, handle: &Handle, bytes: &[u8]) -> Result<u64> {
        let (size, written) = match self.state(handle)? {
            State::Upload { size, written } => (*size, *written),
            _ => return Err(Error::Invalid),
        };
        let next = written
            .checked_add(bytes.len() as u64)
            .ok_or(Error::Invalid)?;
        if bytes.is_empty() || bytes.len() > self.capabilities.chunk_limit || next > size {
            return Err(Error::Invalid);
        }
        match self
            .exchange(
                Operation::Write {
                    handle: handle.id,
                    offset: written.to_string(),
                    length: bytes.len() as u32,
                },
                Some(bytes),
            )
            .await?
        {
            (Reply::Written { offset }, None) if rpc::decimal(&offset) == Some(next) => {
                self.handles.insert(
                    handle.id,
                    (
                        handle.issued,
                        State::Upload {
                            size,
                            written: next,
                        },
                    ),
                );
                Ok(next)
            }
            _ => self.protocol(),
        }
    }
    pub async fn finish_upload(&mut self, handle: &Handle) -> Result<u64> {
        self.ready()?;
        let size = match self.state(handle)? {
            State::Upload { size, written } if size == written => *size,
            _ => return Err(Error::Invalid),
        };
        self.handles.remove(&handle.id);
        match self
            .exchange(Operation::FinishUpload { handle: handle.id }, None)
            .await
        {
            Ok((Reply::Finished { size: got }, None)) if rpc::decimal(&got) == Some(size) => {
                Ok(size)
            }
            Err(error @ Error::Remote { .. }) => Err(error),
            Err(error) => Err(Error::UncertainFinish(Box::new(error))),
            _ => {
                self.stream = None;
                Err(Error::UncertainFinish(Box::new(Error::Protocol)))
            }
        }
    }
    pub async fn close(&mut self, handle: &Handle) -> Result<()> {
        self.state(handle)?;
        match self
            .exchange(Operation::Close { handle: handle.id }, None)
            .await?
        {
            (Reply::Closed, None) => {
                self.handles.remove(&handle.id);
                Ok(())
            }
            _ => self.protocol(),
        }
    }
    pub async fn mkdir(&mut self, value: &str) -> Result<()> {
        path(value)?;
        if !self.capabilities.write {
            return Err(Error::Invalid);
        }
        match self
            .exchange(Operation::Mkdir { path: value.into() }, None)
            .await?
        {
            (Reply::Created, None) => Ok(()),
            _ => self.protocol(),
        }
    }
    /// Streams to a caller-owned sink. The caller owns safe local staging and
    /// publication; this API never removes or publishes a local pathname.
    pub async fn download(
        &mut self,
        value: &str,
        sink: &mut (impl AsyncWrite + Unpin),
    ) -> Result<u64> {
        self.download_path(value, sink, false, false).await
    }
    pub async fn download_readable_path(
        &mut self,
        value: &str,
        sink: &mut (impl AsyncWrite + Unpin),
    ) -> Result<u64> {
        let readable = self.read_links_advertised();
        self.download_path(value, sink, readable, false).await
    }
    /// For a dedicated transfer channel. Uses bounded ranges on supporting
    /// hosts and selects single-chunk requests before opening on older hosts.
    /// An interrupted range retires the channel; it never replays a request.
    pub async fn download_readable_path_batched(
        &mut self,
        value: &str,
        sink: &mut (impl AsyncWrite + Unpin),
    ) -> Result<u64> {
        let readable = self.read_links_advertised();
        let ranged = self
            .operations
            .as_ref()
            .is_some_and(rpc::OperationCapabilities::allows_read_range);
        self.download_path(value, sink, readable, ranged).await
    }

    /// Streams the suffix of an already-open file into a sink positioned at
    /// `offset`, then closes the handle and flushes the sink. The caller owns
    /// prefix verification, local staging, and publication. Returns full size.
    pub async fn download_readable_handle_from(
        &mut self,
        handle: Handle,
        offset: u64,
        sink: &mut (impl AsyncWrite + Unpin),
    ) -> Result<u64> {
        let size = match self.state(&handle)? {
            State::Read { size, .. } if offset <= *size => *size,
            _ => return Err(Error::Invalid),
        };
        let ranged = self
            .operations
            .as_ref()
            .is_some_and(rpc::OperationCapabilities::allows_read_range);
        let transfer = Transfer {
            client: self,
            complete: false,
        };
        Self::download_opened(transfer, handle, offset, size, sink, ranged).await
    }

    async fn download_path(
        &mut self,
        value: &str,
        sink: &mut (impl AsyncWrite + Unpin),
        readable: bool,
        ranged: bool,
    ) -> Result<u64> {
        let transfer = Transfer {
            client: self,
            complete: false,
        };
        let (handle, info) = transfer.client.open_read_path(value, readable).await?;
        let size = metadata(&info)?;
        Self::download_opened(transfer, handle, 0, size, sink, ranged).await
    }

    async fn download_opened(
        transfer: Transfer<'_, S>,
        handle: Handle,
        mut offset: u64,
        size: u64,
        sink: &mut (impl AsyncWrite + Unpin),
        ranged: bool,
    ) -> Result<u64> {
        loop {
            if ranged {
                offset = transfer
                    .client
                    .read_range_to(&handle, offset, size, sink)
                    .await?;
                if offset == size {
                    break;
                }
                continue;
            }
            let chunk = transfer
                .client
                .read(
                    &handle,
                    offset,
                    transfer.client.capabilities.chunk_limit as u32,
                )
                .await?;
            transfer.client.ready()?;
            let deadline = tokio::time::Instant::now() + DEADLINE;
            let written = bounded_until(&transfer.client.cancel, deadline, async {
                sink.write_all(&chunk.bytes)
                    .await
                    .map_err(|error| Error::LocalIo(error.kind()))
            })
            .await;
            match written {
                Err(error @ Error::LocalIo(_)) => {
                    return Err(transfer.abort(&handle, error, deadline).await);
                }
                other => other?,
            }
            offset += chunk.bytes.len() as u64;
            if chunk.eof {
                break;
            }
        }
        transfer.client.close(&handle).await?;
        transfer.client.ready()?;
        let flushed = bounded(&transfer.client.cancel, async {
            sink.flush()
                .await
                .map_err(|error| Error::LocalIo(error.kind()))
        })
        .await;
        if let Err(error @ Error::LocalIo(_)) = flushed {
            // Close was already acknowledged. Do not issue a second Close or
            // discard a healthy channel for a returned local flush failure.
            transfer.client.ready()?;
            transfer.finish();
            return Err(error);
        }
        flushed?;
        transfer.client.ready()?;
        transfer.finish();
        Ok(size)
    }
    /// Reads exactly `size` bytes followed by EOF. No automatic finish replay,
    /// replacement decision, local path access or whole-file buffering occurs.
    pub async fn upload(
        &mut self,
        value: &str,
        size: u64,
        expected: Option<&Handle>,
        source: &mut (impl AsyncRead + Unpin),
    ) -> Result<u64> {
        self.upload_observed(value, size, expected, source, None)
            .await
    }

    pub async fn upload_checkpointed(
        &mut self,
        value: &str,
        size: u64,
        expected: Option<&Handle>,
        source: &mut (impl AsyncRead + Unpin),
        checkpoint: &mut dyn UploadCheckpoint,
    ) -> Result<u64> {
        self.upload_checkpointed_with_progress(value, size, expected, source, checkpoint, None)
            .await
    }

    /// Reports only server-acknowledged offsets, including the initial zero
    /// after Begin. A callback error aborts the exact unfinished handle.
    pub async fn upload_checkpointed_with_progress(
        &mut self,
        value: &str,
        size: u64,
        expected: Option<&Handle>,
        source: &mut (impl AsyncRead + Unpin),
        checkpoint: &mut dyn UploadCheckpoint,
        progress: Option<UploadProgress<'_>>,
    ) -> Result<u64> {
        let mut interruption = UploadInterruption::NoRequest;
        self.upload_observed(
            value,
            size,
            expected,
            source,
            Some(UploadObservation {
                checkpoint,
                interruption: &mut interruption,
                progress,
            }),
        )
        .await
    }

    pub(crate) async fn upload_observed(
        &mut self,
        value: &str,
        size: u64,
        expected: Option<&Handle>,
        source: &mut (impl AsyncRead + Unpin),
        mut observation: Option<UploadObservation<'_, '_, '_>>,
    ) -> Result<u64> {
        use UploadCheckpointEvent as Event;
        if let Some(observation) = &mut observation {
            self.validate_upload_begin(value, expected)?;
            self.ready()?;
            checkpoint_before(&self.cancel, observation.checkpoint, Event::BeforeBegin).await?;
            *observation.interruption = UploadInterruption::StageMayExist;
        }
        // The exchange itself closes uncertain/dropped admission. A fully
        // received pre-admission refusal has created no upload and must leave
        // the source unread so the caller can obtain a fresh collision review.
        let handle = match self.begin_upload(value, size, expected).await {
            Ok(handle) => handle,
            Err(error) => {
                if let Some(observation) = &mut observation {
                    match &error {
                        Error::Remote { code, .. } => {
                            *observation.interruption = UploadInterruption::NoRequest;
                            checkpoint_settlement(
                                observation.checkpoint,
                                Event::BeginRefused { code: *code },
                            )
                            .await?;
                        }
                        _ => {
                            // The original wire failure remains the primary result.
                            let _ = checkpoint_settlement(
                                observation.checkpoint,
                                Event::BeginUncertain,
                            )
                            .await;
                        }
                    }
                }
                return Err(error);
            }
        };
        let transfer = Transfer {
            client: self,
            complete: false,
        };
        if let Some(observation) = &mut observation {
            checkpoint_settlement(observation.checkpoint, Event::BeginAcknowledged).await?;
            if let Err(error) = observation.report(0) {
                let deadline = tokio::time::Instant::now() + DEADLINE;
                return Err(transfer
                    .abort(&handle, Error::LocalIo(error.kind()), deadline)
                    .await);
            }
        }
        let mut bytes = vec![0; transfer.client.capabilities.chunk_limit];
        let mut offset = 0;
        while offset < size {
            transfer.client.ready()?;
            let length = (size - offset).min(bytes.len() as u64) as usize;
            let deadline = tokio::time::Instant::now() + DEADLINE;
            let read = bounded_until(&transfer.client.cancel, deadline, async {
                source
                    .read(&mut bytes[..length])
                    .await
                    .map_err(|error| Error::LocalIo(error.kind()))
            })
            .await;
            let read = match read {
                Err(error @ Error::LocalIo(_)) => {
                    return Err(transfer.abort(&handle, error, deadline).await);
                }
                other => other?,
            };
            if read == 0 {
                return Err(Error::Invalid);
            }
            offset = transfer.client.write(&handle, &bytes[..read]).await?;
            if let Some(observation) = &mut observation {
                if let Err(error) = observation.report(offset) {
                    let deadline = tokio::time::Instant::now() + DEADLINE;
                    return Err(transfer
                        .abort(&handle, Error::LocalIo(error.kind()), deadline)
                        .await);
                }
            }
        }
        transfer.client.ready()?;
        let deadline = tokio::time::Instant::now() + DEADLINE;
        let extra = bounded_until(&transfer.client.cancel, deadline, async {
            source
                .read(&mut bytes[..1])
                .await
                .map_err(|error| Error::LocalIo(error.kind()))
        })
        .await;
        let extra = match extra {
            Err(error @ Error::LocalIo(_)) => {
                return Err(transfer.abort(&handle, error, deadline).await);
            }
            other => other?,
        };
        if extra != 0 {
            return Err(Error::Invalid);
        }
        if let Some(observation) = &mut observation {
            transfer.client.ready()?;
            checkpoint_before(
                &transfer.client.cancel,
                observation.checkpoint,
                Event::BeforeFinish,
            )
            .await?;
            *observation.interruption = UploadInterruption::PublicationMayHaveOccurred;
        }
        let result = transfer.client.finish_upload(&handle).await;
        if let Some(observation) = &mut observation {
            let event = match &result {
                Ok(size) => Event::FinishAcknowledged { size: *size },
                Err(Error::Remote { code, .. }) if *code != rpc::ErrorCode::RecoveryRequired => {
                    Event::FinishRefused { code: *code }
                }
                _ => Event::FinishUncertain,
            };
            let settled = checkpoint_settlement(observation.checkpoint, event).await;
            if event != Event::FinishUncertain {
                settled.map_err(|error| Error::UncertainFinish(Box::new(error)))?;
            }
            if event == Event::FinishUncertain {
                return result.map_err(|error| match error {
                    Error::UncertainFinish(_)
                    | Error::Remote {
                        code: rpc::ErrorCode::RecoveryRequired,
                        ..
                    } => error,
                    // An armed job stays uncertain even if this invocation
                    // encountered a final local retirement before exchange.
                    other => Error::UncertainFinish(Box::new(other)),
                });
            }
        }
        match result {
            Ok(size) => {
                transfer.finish();
                Ok(size)
            }
            Err(
                error @ Error::Remote {
                    code: rpc::ErrorCode::Exists | rpc::ErrorCode::Conflict,
                    ..
                },
            ) => {
                // The server has consumed the upload handle and returned a
                // completed publication refusal. Retain the channel for a new
                // review, never replay Finish. Staging cleanup is best effort.
                transfer.finish();
                Err(error)
            }
            Err(error) => Err(error),
        }
    }
}

async fn checkpoint_before(
    cancel: &CancellationToken,
    checkpoint: &mut dyn UploadCheckpoint,
    event: UploadCheckpointEvent,
) -> Result<()> {
    bounded(cancel, async {
        checkpoint
            .record(event)
            .await
            .map_err(Error::UploadCheckpoint)
    })
    .await
}

async fn checkpoint_settlement(
    checkpoint: &mut dyn UploadCheckpoint,
    event: UploadCheckpointEvent,
) -> Result<()> {
    // A typed result may already have crossed the wire. Allow the local journal
    // to settle that observation even if the account is concurrently retiring.
    tokio::time::timeout(DEADLINE, async { checkpoint.record(event).await })
        .await
        .map_err(|_| Error::Deadline)?
        .map_err(Error::UploadCheckpoint)
}
// Also abort on a dropped high-level transfer future while local I/O is pending.
struct Transfer<'a, S> {
    client: &'a mut Client<S>,
    complete: bool,
}
impl<S> Transfer<'_, S> {
    fn finish(mut self) {
        self.complete = true;
    }
}
impl<S: AsyncRead + AsyncWrite + Unpin> Transfer<'_, S> {
    async fn abort(
        mut self,
        handle: &Handle,
        operation: Error,
        deadline: tokio::time::Instant,
    ) -> Error {
        // Local I/O returned between complete wire exchanges. Abort that exact
        // handle once within the original local-I/O deadline. An acknowledged
        // Close consumes the handle and attempts server staging cleanup; it is
        // not a universal unlink guarantee. Unknown/drop paths still fence the
        // entire stream through Transfer::drop.
        let cleanup = if tokio::time::Instant::now() >= deadline {
            Err(Error::Deadline)
        } else {
            tokio::select! {
                biased;
                _ = tokio::time::sleep_until(deadline) => Err(Error::Deadline),
                result = self.client.close(handle) => {
                    // A task can resume late with an already-readable reply.
                    // Observing it after the original deadline never permits
                    // retaining the stream, even if Close itself returned Ok.
                    if tokio::time::Instant::now() >= deadline {
                        Err(Error::Deadline)
                    } else {
                        result
                    }
                }
            }
        };
        match cleanup {
            Ok(()) => {
                self.complete = true;
                operation
            }
            Err(cleanup) => Error::CleanupFailed {
                operation: Box::new(operation),
                cleanup: Box::new(cleanup),
            },
        }
    }
}
impl<S> Drop for Transfer<'_, S> {
    fn drop(&mut self) {
        if !self.complete {
            self.client.stream = None;
            self.client.handles.clear();
        }
    }
}

#[cfg(all(test, feature = "relay"))]
mod tests {
    use super::*;
    use crate::{files::FileService, transport};
    use tokio::io::DuplexStream;

    fn selected() -> (festerm_sessiond::NativeSessionIdentity, Target) {
        let identity = festerm_sessiond::NativeSessionIdentity {
            name: "rooted-client-no-daemon".into(),
            pid: std::process::id(),
            created_at_unix_ms: 123,
            endpoint: "unused-daemon-endpoint".into(),
        };
        let target = Target {
            name: identity.name.clone(),
            pid: identity.pid,
            generation: "123".into(),
        };
        (identity, target)
    }
    fn service(
        files: FileService,
    ) -> (
        DuplexStream,
        tokio::task::JoinHandle<io::Result<()>>,
        Target,
    ) {
        let (stream, server) = tokio::io::duplex(8192);
        let (identity, target) = selected();
        let task =
            tokio::spawn(async move { transport::serve_with_files(server, identity, files).await });
        (stream, task, target)
    }
    fn grant(write: bool) -> (std::path::PathBuf, FileService) {
        let root = crate::test_support::private_directory("festerm-rooted-client");
        let files = FileService::rooted(&rpc::Policy {
            start_in: None,
            locations: None,
            delete: false,
            root: root.clone(),
            write,
        })
        .unwrap();
        (root, files)
    }
    async fn stopped(task: tokio::task::JoinHandle<io::Result<()>>) {
        assert!(
            tokio::time::timeout(std::time::Duration::from_secs(3), task)
                .await
                .unwrap()
                .unwrap()
                .is_err()
        );
    }
    fn limits() -> rpc::Capabilities {
        rpc::Capabilities {
            version: rpc::VERSION,
            write: true,
            chunk_limit: rpc::CHUNK_LIMIT,
            page_limit: rpc::PAGE_LIMIT,
            handle_limit: rpc::HANDLE_LIMIT,
        }
    }

    #[cfg(feature = "testing")]
    #[tokio::test]
    async fn boundary_probes_reach_real_read_only_service_and_preserve_owned_files() {
        let (root, files) = grant(false);
        let leaf = "festerm-boundary-0123456789abcdef";
        std::fs::create_dir(root.join(leaf)).unwrap();
        std::fs::write(root.join(leaf).join("canary.txt"), b"public canary").unwrap();
        let (stream, server, target) = service(files);
        let mut client = Client::open(stream, target, CancellationToken::new())
            .await
            .unwrap();
        let (read, _) = client
            .open_read(&format!("/{leaf}/canary.txt"))
            .await
            .unwrap();
        assert_eq!(
            client.read(&read, 0, 64).await.unwrap().bytes,
            b"public canary"
        );
        client.close(&read).await.unwrap();
        for (probe, expected) in [
            (BoundaryProbe::ParentTraversal, rpc::ErrorCode::Invalid),
            (BoundaryProbe::Backslash, rpc::ErrorCode::Invalid),
            (BoundaryProbe::DrivePath, rpc::ErrorCode::Invalid),
            (BoundaryProbe::ReservedName, rpc::ErrorCode::Invalid),
            (BoundaryProbe::ReadOnlyMkdir, rpc::ErrorCode::Denied),
            (BoundaryProbe::ReadOnlyUpload, rpc::ErrorCode::Denied),
        ] {
            let before = client.next_id;
            assert_eq!(
                client.probe_boundary_refusal(probe, leaf).await.unwrap(),
                expected
            );
            assert_eq!(
                client.next_id,
                before + 1,
                "one correlated wire request, never a local denial"
            );
        }
        let before = client.next_id;
        for invalid in [
            "unowned",
            "festerm-boundary-../../outside",
            "festerm-boundary-0123456789abcdef/child",
        ] {
            assert!(matches!(
                client
                    .probe_boundary_refusal(BoundaryProbe::ParentTraversal, invalid)
                    .await,
                Err(Error::Invalid)
            ));
        }
        assert_eq!(
            client.next_id, before,
            "invalid ownership labels send no request"
        );
        client.ping().await.unwrap();
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(root.join(leaf)).unwrap().count(), 1);
        assert_eq!(
            std::fs::read(root.join(leaf).join("canary.txt")).unwrap(),
            b"public canary"
        );
        client.cancel();
        stopped(server).await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(feature = "testing")]
    #[tokio::test]
    async fn boundary_probe_account_or_request_cancellation_sends_no_request() {
        use std::sync::atomic::{AtomicBool, Ordering};
        for account_cutover in [false, true] {
            let scope = rpc::HostScope {
                host: Default::default(),
                installation: Default::default(),
                epoch: "29".into(),
            };
            let expected = scope.clone();
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                scripted_host_open(&mut peer, &expected).await;
                assert!(crate::wire::read_frame(&mut peer).await.is_err());
            });
            let current = Arc::new(AtomicBool::new(true));
            let checked = current.clone();
            let guard = crate::host_client::ordinary::OrdinaryAccountGuard::new(
                CancellationToken::new(),
                Arc::new(move || {
                    if checked.load(Ordering::SeqCst) {
                        Ok(())
                    } else {
                        Err(festerm_host_protocol::ContractError::Stale)
                    }
                }),
            );
            let cancel = CancellationToken::new();
            let (mut client, _) = Client::open_host_guarded(
                stream,
                &scope.host,
                &scope.installation,
                None,
                guard,
                cancel.clone(),
            )
            .await
            .unwrap()
            .unwrap();
            if account_cutover {
                current.store(false, Ordering::SeqCst);
            } else {
                cancel.cancel();
            }
            assert!(matches!(
                client
                    .probe_boundary_refusal(
                        BoundaryProbe::ParentTraversal,
                        "festerm-boundary-0123456789abcdef"
                    )
                    .await,
                Err(Error::Cancelled)
            ));
            assert_eq!(client.next_id, 0);
            server.await.unwrap();
        }
    }

    #[cfg(feature = "testing")]
    #[tokio::test(start_paused = true)]
    async fn boundary_probe_uses_existing_deadline_without_replay() {
        let scope = rpc::HostScope {
            host: Default::default(),
            installation: Default::default(),
            epoch: "29".into(),
        };
        let expected = scope.clone();
        let (stream, mut peer) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            scripted_host_open(&mut peer, &expected).await;
            let request = request(&mut peer).await;
            assert!(
                matches!(request.operation, Operation::OpenRead { path } if path == "/../festerm-boundary-0123456789abcdef/outside.txt")
            );
            assert!(
                crate::wire::read_frame(&mut peer).await.is_err(),
                "no retry or Finish after the original deadline"
            );
        });
        let (mut client, _) = Client::open_host(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        let started = tokio::time::Instant::now();
        assert!(matches!(
            client
                .probe_boundary_refusal(
                    BoundaryProbe::ParentTraversal,
                    "festerm-boundary-0123456789abcdef"
                )
                .await,
            Err(Error::Deadline)
        ));
        assert_eq!(started.elapsed(), DEADLINE);
        assert!(!client.available());
        assert_eq!(client.next_id, 1);
        server.await.unwrap();
    }

    #[cfg(feature = "testing")]
    #[tokio::test]
    async fn boundary_probe_never_accepts_success_or_issues_followup_after_it() {
        let scope = rpc::HostScope {
            host: Default::default(),
            installation: Default::default(),
            epoch: "29".into(),
        };
        let expected = scope.clone();
        let (stream, mut peer) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            scripted_host_open(&mut peer, &expected).await;
            let request = request(&mut peer).await;
            assert!(matches!(request.operation, Operation::OpenRead { .. }));
            reply(&mut peer, request.id, Reply::Created).await;
            assert!(crate::wire::read_frame(&mut peer).await.is_err());
        });
        let (mut client, _) = Client::open_host(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(matches!(
            client
                .probe_boundary_refusal(
                    BoundaryProbe::ParentTraversal,
                    "festerm-boundary-0123456789abcdef"
                )
                .await,
            Err(Error::Protocol)
        ));
        assert!(!client.available());
        assert_eq!(client.next_id, 1);
        server.await.unwrap();
    }

    #[cfg(all(feature = "testing", unix))]
    #[tokio::test]
    async fn boundary_write_link_upload_reaches_real_service_without_publication() {
        let (root, files) = grant(true);
        let outside = crate::test_support::private_directory("festerm-boundary-outside");
        let leaf = "festerm-boundary-0123456789abcdef";
        std::fs::create_dir(root.join(leaf)).unwrap();
        std::fs::write(root.join(leaf).join("canary.txt"), b"public canary").unwrap();
        std::fs::write(outside.join("outside.txt"), b"outside canary").unwrap();
        std::os::unix::fs::symlink(&outside, root.join(leaf).join("escape")).unwrap();
        let (stream, server, target) = service(files);
        let mut client = Client::open(stream, target, CancellationToken::new())
            .await
            .unwrap();
        let before = client.next_id;
        assert!(matches!(
            client
                .begin_upload(&format!("/{leaf}/escape/denied-upload"), 0, None)
                .await,
            Err(Error::Remote {
                code: rpc::ErrorCode::Denied | rpc::ErrorCode::Invalid | rpc::ErrorCode::Io,
                ..
            })
        ));
        assert_eq!(
            client.next_id,
            before + 1,
            "valid path reached the real server once"
        );
        client.ping().await.unwrap();
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);
        assert_eq!(
            std::fs::read(outside.join("outside.txt")).unwrap(),
            b"outside canary"
        );
        assert_eq!(
            std::fs::read(root.join(leaf).join("canary.txt")).unwrap(),
            b"public canary"
        );
        client.cancel();
        stopped(server).await;
        // Remove the owned link itself, never recurse through its destination.
        std::fs::remove_file(root.join(leaf).join("escape")).unwrap();
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(outside).unwrap();
    }

    #[cfg(feature = "testing")]
    #[tokio::test]
    async fn boundary_write_delete_off_reaches_reviewed_service_and_preserves_canary() {
        let root = crate::test_support::private_directory("festerm-boundary-reviewed-off");
        let leaf = "festerm-boundary-0123456789abcdef";
        std::fs::create_dir(root.join(leaf)).unwrap();
        std::fs::write(root.join(leaf).join("canary.txt"), b"public canary").unwrap();
        let filesystem = crate::filesystem::Filesystem::open(&rpc::Policy {
            start_in: None,
            locations: None,
            root: root.clone(),
            write: true,
            delete: false,
        })
        .unwrap();
        let scope = reviewed_scope();
        let expected = scope.clone();
        let (stream, mut peer) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            write_frame(
                &mut peer,
                rpc::HOST_DESCRIPTION,
                &json(&rpc::HostDescription {
                    version: rpc::HOST_VERSION,
                    scope: expected.clone(),
                    filesystem: Some(filesystem.capabilities()),
                })
                .unwrap(),
            )
            .await?;
            let (kind, bytes) = crate::wire::read_frame(&mut peer).await?;
            assert_eq!(kind, rpc::OPEN);
            let open: rpc::HostOpen = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(open.version, rpc::HOST_REVIEWED_VERSION);
            assert_eq!(open.scope, expected);
            crate::filesystem::serve_authorized_reviewed(
                peer,
                filesystem,
                Arc::new(|_| Ok(())),
                CancellationToken::new(),
            )
            .await
        });
        let (mut client, _) = Client::open_host_reviewed(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(client.capabilities().write);
        assert!(!client.delete_advertised());
        let before = client.next_id;
        assert_eq!(
            client.probe_delete_off_refusal(leaf).await.unwrap(),
            rpc::ErrorCode::Denied
        );
        assert_eq!(
            client.next_id,
            before + 2,
            "fresh Stat then exactly one review preparation"
        );
        let before = client.next_id;
        assert!(matches!(
            client.probe_delete_off_refusal("unowned").await,
            Err(Error::Invalid)
        ));
        assert_eq!(client.next_id, before);
        client.ping().await.unwrap();
        assert_eq!(std::fs::read_dir(root.join(leaf)).unwrap().count(), 1);
        assert_eq!(
            std::fs::read(root.join(leaf).join("canary.txt")).unwrap(),
            b"public canary"
        );
        client.cancel();
        stopped(server).await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(feature = "testing")]
    fn boundary_canary_metadata() -> rpc::Metadata {
        rpc::Metadata {
            kind: rpc::Kind::File,
            size: "31".into(),
            modified_ms: None,
        }
    }

    #[cfg(feature = "testing")]
    #[tokio::test]
    async fn boundary_write_probe_wrong_grant_sends_no_stat_or_review() {
        let (root, files) = grant(false);
        let (stream, server, target) = service(files);
        let mut client = Client::open(stream, target, CancellationToken::new())
            .await
            .unwrap();
        assert!(!client.capabilities().write);
        assert!(matches!(
            client
                .probe_delete_off_refusal("festerm-boundary-0123456789abcdef")
                .await,
            Err(Error::Invalid)
        ));
        assert_eq!(client.next_id, 0);
        client.ping().await.unwrap();
        client.cancel();
        stopped(server).await;
        std::fs::remove_dir_all(root).unwrap();

        let (root, stream, server, scope) =
            native_reviewed_service(rpc::HOST_REVIEWED_VERSION, false);
        let (mut client, _) = Client::open_host_reviewed(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(client.capabilities().write && client.delete_advertised());
        assert!(matches!(
            client
                .probe_delete_off_refusal("festerm-boundary-0123456789abcdef")
                .await,
            Err(Error::Invalid)
        ));
        assert_eq!(client.next_id, 0);
        client.ping().await.unwrap();
        assert_eq!(std::fs::read(root.join("file")).unwrap(), b"owned source");
        client.cancel();
        stopped(server).await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(feature = "testing")]
    #[tokio::test]
    async fn boundary_write_probe_cancellation_fences_stat_and_review() {
        use std::sync::atomic::{AtomicBool, Ordering};
        for cutover_after_stat in [false, true] {
            for account_cutover in [false, true] {
                let scope = reviewed_scope();
                let expected = scope.clone();
                let (stream, mut peer) = tokio::io::duplex(8192);
                let current = Arc::new(AtomicBool::new(true));
                let checked = current.clone();
                let current_control = current.clone();
                let cancel = CancellationToken::new();
                let cancelled = cancel.clone();
                let server = tokio::spawn(async move {
                    scripted_host_open(&mut peer, &expected).await;
                    if cutover_after_stat {
                        let stat = request(&mut peer).await;
                        assert!(
                            matches!(stat.operation, Operation::Stat { path } if path == "/festerm-boundary-0123456789abcdef/canary.txt")
                        );
                        if account_cutover {
                            current.store(false, Ordering::SeqCst);
                        } else {
                            cancelled.cancel();
                        }
                        // The client may already have retired after cancellation.
                        let _ = write_frame(
                            &mut peer,
                            rpc::RESPONSE,
                            &json(&rpc::Response {
                                id: stat.id,
                                result: Some(Reply::Stat {
                                    metadata: boundary_canary_metadata(),
                                }),
                                error: None,
                                recovery_path: None,
                            })
                            .unwrap(),
                        )
                        .await;
                    }
                    assert!(
                        crate::wire::read_frame(&mut peer).await.is_err(),
                        "no review or Delete after cancellation"
                    );
                });
                let guard = crate::host_client::ordinary::OrdinaryAccountGuard::new(
                    CancellationToken::new(),
                    Arc::new(move || {
                        if checked.load(Ordering::SeqCst) {
                            Ok(())
                        } else {
                            Err(festerm_host_protocol::ContractError::Stale)
                        }
                    }),
                );
                let (mut client, _) = Client::open_host_guarded(
                    stream,
                    &scope.host,
                    &scope.installation,
                    None,
                    guard,
                    cancel.clone(),
                )
                .await
                .unwrap()
                .unwrap();
                if !cutover_after_stat {
                    if account_cutover {
                        /* same captured guard, no credential fallback */
                        current_control.store(false, Ordering::SeqCst);
                    } else {
                        cancel.cancel();
                    }
                }
                assert!(matches!(
                    client
                        .probe_delete_off_refusal("festerm-boundary-0123456789abcdef")
                        .await,
                    Err(Error::Cancelled)
                ));
                assert_eq!(client.next_id, u32::from(cutover_after_stat));
                server.await.unwrap();
            }
        }
    }

    #[cfg(feature = "testing")]
    #[tokio::test(start_paused = true)]
    async fn boundary_write_probe_deadline_and_unexpected_review_never_send_followup() {
        for accept in [false, true] {
            let scope = reviewed_scope();
            let expected = scope.clone();
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                scripted_host_open(&mut peer, &expected).await;
                let stat = request(&mut peer).await;
                assert!(matches!(stat.operation, Operation::Stat { .. }));
                reply(
                    &mut peer,
                    stat.id,
                    Reply::Stat {
                        metadata: boundary_canary_metadata(),
                    },
                )
                .await;
                let review = request(&mut peer).await;
                assert!(
                    matches!(review.operation, Operation::ReviewEntry { path, purpose: rpc::ReviewPurpose::Delete } if path == "/festerm-boundary-0123456789abcdef/canary.txt")
                );
                if accept {
                    reply(
                        &mut peer,
                        review.id,
                        Reply::EntryReview {
                            handle: 1,
                            metadata: boundary_canary_metadata(),
                        },
                    )
                    .await;
                }
                assert!(
                    crate::wire::read_frame(&mut peer).await.is_err(),
                    "no Delete/Close/retry after acceptance or deadline"
                );
            });
            let (mut client, _) = Client::open_host(
                stream,
                &scope.host,
                &scope.installation,
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .unwrap();
            let started = tokio::time::Instant::now();
            let result = client
                .probe_delete_off_refusal("festerm-boundary-0123456789abcdef")
                .await;
            if accept {
                assert!(matches!(result, Err(Error::Protocol)));
            } else {
                assert!(matches!(result, Err(Error::Deadline)));
                assert_eq!(started.elapsed(), DEADLINE);
            }
            assert_eq!(client.next_id, 2);
            assert!(!client.available());
            server.await.unwrap();
        }
    }
    async fn reply(stream: &mut DuplexStream, id: u32, result: Reply) {
        write_frame(
            stream,
            rpc::RESPONSE,
            &json(&rpc::Response {
                id,
                result: Some(result),
                error: None,
                recovery_path: None,
            })
            .unwrap(),
        )
        .await
        .unwrap();
    }
    async fn request(stream: &mut DuplexStream) -> rpc::Request {
        let (kind, bytes) = crate::wire::read_frame(stream).await.unwrap();
        assert_eq!(kind, rpc::REQUEST);
        serde_json::from_slice(&bytes).unwrap()
    }
    async fn scripted_open(stream: &mut DuplexStream) {
        let (kind, _) = crate::wire::read_frame(stream).await.unwrap();
        assert_eq!(kind, rpc::OPEN);
        reply(
            stream,
            0,
            Reply::Ready {
                capabilities: limits(),
            },
        )
        .await;
    }

    #[cfg(feature = "host-routing")]
    #[tokio::test]
    async fn host_opening_eof_before_description_keeps_the_receiving_phase() {
        let scope = reviewed_scope();
        let (stream, peer) = tokio::io::duplex(8192);
        drop(peer);
        let error = Client::open_host(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .err()
        .expect("description must fail");
        assert!(matches!(
            error,
            Error::OpeningTransport {
                phase: OpeningPhase::HostDescription,
                kind: io::ErrorKind::UnexpectedEof
            }
        ));
        assert!(error
            .to_string()
            .contains("receiving host details (UnexpectedEof)"));
    }

    #[cfg(feature = "host-routing")]
    #[tokio::test]
    async fn host_opening_eof_after_validated_open_keeps_the_ready_phase() {
        let scope = reviewed_scope();
        let expected = scope.clone();
        let (stream, mut peer) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            write_frame(
                &mut peer,
                rpc::HOST_DESCRIPTION,
                &json(&rpc::HostDescription {
                    version: rpc::HOST_VERSION,
                    scope: expected.clone(),
                    filesystem: Some(limits()),
                })
                .unwrap(),
            )
            .await
            .unwrap();
            let (kind, bytes) = crate::wire::read_frame(&mut peer).await.unwrap();
            assert_eq!(kind, rpc::OPEN);
            let opened: rpc::HostOpen = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(opened.version, rpc::HOST_VERSION);
            assert_eq!(opened.scope, expected);
            // No Ready frame: the actual peer closes only after validating OPEN.
        });
        let error = Client::open_host(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .err()
        .expect("Ready must fail");
        assert!(matches!(
            error,
            Error::OpeningTransport {
                phase: OpeningPhase::Ready,
                kind: io::ErrorKind::UnexpectedEof
            }
        ));
        assert!(error
            .to_string()
            .contains("awaiting host confirmation (UnexpectedEof)"));
        server.await.unwrap();
    }

    #[cfg(feature = "host-routing")]
    async fn scripted_host_open(stream: &mut DuplexStream, scope: &rpc::HostScope) {
        write_frame(
            stream,
            rpc::HOST_DESCRIPTION,
            &json(&rpc::HostDescription {
                version: rpc::HOST_VERSION,
                scope: scope.clone(),
                filesystem: Some(limits()),
            })
            .unwrap(),
        )
        .await
        .unwrap();
        let (kind, bytes) = crate::wire::read_frame(stream).await.unwrap();
        assert_eq!(kind, rpc::OPEN);
        let open: rpc::HostOpen = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(open.scope, *scope);
        reply(
            stream,
            0,
            Reply::Ready {
                capabilities: limits(),
            },
        )
        .await;
    }

    #[cfg(feature = "host-routing")]
    #[tokio::test]
    async fn ordinary_files_client_account_cutover_prevents_upload_chunks_and_finish() {
        use std::sync::atomic::{AtomicBool, Ordering};
        struct CutoverRead {
            current: Arc<AtomicBool>,
            eof: bool,
            delivered: bool,
        }
        impl AsyncRead for CutoverRead {
            fn poll_read(
                mut self: std::pin::Pin<&mut Self>,
                _: &mut std::task::Context<'_>,
                buffer: &mut tokio::io::ReadBuf<'_>,
            ) -> std::task::Poll<io::Result<()>> {
                if !self.delivered {
                    buffer.put_slice(b"x");
                    self.delivered = true;
                    if !self.eof {
                        self.current.store(false, Ordering::SeqCst);
                    }
                } else {
                    self.current.store(false, Ordering::SeqCst);
                }
                std::task::Poll::Ready(Ok(()))
            }
        }
        for after_chunk in [false, true] {
            let scope = rpc::HostScope {
                host: Default::default(),
                installation: Default::default(),
                epoch: "29".into(),
            };
            let expected = scope.clone();
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                scripted_host_open(&mut peer, &expected).await;
                let begin = request(&mut peer).await;
                assert!(matches!(begin.operation, Operation::BeginUpload { .. }));
                reply(&mut peer, begin.id, Reply::Upload { handle: 1 }).await;
                if after_chunk {
                    let write = request(&mut peer).await;
                    assert!(matches!(write.operation, Operation::Write { .. }));
                    let (kind, _) = crate::wire::read_frame(&mut peer).await.unwrap();
                    assert_eq!(kind, rpc::DATA);
                    reply(&mut peer, write.id, Reply::Written { offset: "1".into() }).await;
                }
                // Never another chunk or FinishUpload after account loss.
                assert!(crate::wire::read_frame(&mut peer).await.is_err());
            });
            let current = Arc::new(AtomicBool::new(true));
            let checked = current.clone();
            let guard = crate::host_client::ordinary::OrdinaryAccountGuard::new(
                CancellationToken::new(),
                Arc::new(move || {
                    if checked.load(Ordering::SeqCst) {
                        Ok(())
                    } else {
                        Err(festerm_host_protocol::ContractError::Stale)
                    }
                }),
            );
            let (mut client, _) = Client::open_host_guarded(
                stream,
                &scope.host,
                &scope.installation,
                None,
                guard,
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .unwrap();
            let mut source = CutoverRead {
                current,
                eof: after_chunk,
                delivered: false,
            };
            assert!(matches!(
                client.upload("/private", 1, None, &mut source).await,
                Err(Error::Cancelled)
            ));
            assert!(!client.available());
            server.await.unwrap();
        }
    }

    #[cfg(feature = "host-routing")]
    #[tokio::test]
    async fn ordinary_files_client_late_account_cutover_keeps_finish_uncertain_without_replay() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let scope = rpc::HostScope {
            host: Default::default(),
            installation: Default::default(),
            epoch: "29".into(),
        };
        let expected = scope.clone();
        let (stream, mut peer) = tokio::io::duplex(8192);
        let current = Arc::new(AtomicBool::new(true));
        let changed = current.clone();
        let server = tokio::spawn(async move {
            scripted_host_open(&mut peer, &expected).await;
            let begin = request(&mut peer).await;
            reply(&mut peer, begin.id, Reply::Upload { handle: 1 }).await;
            let finish = request(&mut peer).await;
            assert!(matches!(finish.operation, Operation::FinishUpload { .. }));
            changed.store(false, Ordering::SeqCst);
            reply(&mut peer, finish.id, Reply::Finished { size: "0".into() }).await;
            assert!(crate::wire::read_frame(&mut peer).await.is_err());
        });
        let guard = crate::host_client::ordinary::OrdinaryAccountGuard::new(
            CancellationToken::new(),
            Arc::new(move || {
                if current.load(Ordering::SeqCst) {
                    Ok(())
                } else {
                    Err(festerm_host_protocol::ContractError::Stale)
                }
            }),
        );
        let (mut client, _) = Client::open_host_guarded(
            stream,
            &scope.host,
            &scope.installation,
            None,
            guard,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        let handle = client.begin_upload("/empty", 0, None).await.unwrap();
        assert!(matches!(
            client.finish_upload(&handle).await,
            Err(Error::UncertainFinish(_))
        ));
        assert!(client.finish_upload(&handle).await.is_err());
        assert!(!client.available());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn rooted_client_negotiates_disabled_readonly_and_exact_target_without_attachment() {
        let (stream, server, target) = service(FileService::new(false));
        assert!(Client::discover(stream, &target, &CancellationToken::new())
            .await
            .unwrap()
            .is_none());
        server.await.unwrap().unwrap();
        let (stream, server, target) = service(FileService::new(false));
        assert!(Client::open(stream, target, CancellationToken::new())
            .await
            .is_err());
        stopped(server).await;
        let (root, files) = grant(false);
        std::fs::write(root.join("source"), b"read only").unwrap();
        let (stream, server, target) = service(files.clone());
        let discovered = Client::discover(stream, &target, &CancellationToken::new())
            .await
            .unwrap()
            .unwrap();
        assert!(!discovered.write);
        server.await.unwrap().unwrap();
        let (stream, server, target) = service(files.clone());
        let mut client = Client::open(stream, target, CancellationToken::new())
            .await
            .unwrap();
        assert!(matches!(
            client.begin_upload("/new", 0, None).await,
            Err(Error::Invalid)
        ));
        assert!(matches!(client.mkdir("/new").await, Err(Error::Invalid)));
        let mut downloaded = Vec::new();
        assert_eq!(
            client.download("/source", &mut downloaded).await.unwrap(),
            9
        );
        assert_eq!(downloaded, b"read only");
        client.cancel();
        stopped(server).await;
        let (stream, server, mut target) = service(files);
        target.generation = "124".into();
        assert!(Client::open(stream, target, CancellationToken::new())
            .await
            .is_err());
        stopped(server).await;
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn rooted_client_streams_pages_large_files_and_explicitly_releases_handles() {
        let (root, files) = grant(true);
        let content: Vec<u8> = (0..rpc::CHUNK_LIMIT * 3 + 17)
            .map(|n| (n % 251) as u8)
            .collect();
        std::fs::write(root.join("source"), &content).unwrap();
        let (stream, server, target) = service(files);
        let mut client = Client::open(stream, target, CancellationToken::new())
            .await
            .unwrap();
        let directory = client.open_directory("/").await.unwrap();
        let mut names = Vec::new();
        loop {
            let page = client.read_directory(&directory, 1).await.unwrap();
            names.extend(page.entries.into_iter().map(|entry| entry.name));
            if page.done {
                break;
            }
        }
        assert_eq!(names, ["source"]);
        client.close(&directory).await.unwrap();
        assert!(matches!(
            client.read_directory(&directory, 1).await,
            Err(Error::Invalid)
        ));
        let mut handles = Vec::new();
        for _ in 0..rpc::HANDLE_LIMIT {
            handles.push(client.open_read("/source").await.unwrap().0);
        }
        assert!(matches!(
            client.open_read("/source").await,
            Err(Error::Invalid)
        ));
        client.close(&handles.pop().unwrap()).await.unwrap();
        let handle = client.open_read("/source").await.unwrap().0;
        assert!(matches!(
            client.read(&handle, 0, rpc::CHUNK_LIMIT as u32 + 1).await,
            Err(Error::Invalid)
        ));
        let eof = client.read(&handle, content.len() as u64, 1).await.unwrap();
        assert!(eof.eof && eof.bytes.is_empty());
        assert_eq!(
            client.handles.len(),
            rpc::HANDLE_LIMIT,
            "EOF must not release the handle"
        );
        client.close(&handle).await.unwrap();
        for handle in handles {
            client.close(&handle).await.unwrap();
        }
        let mut downloaded = Vec::new();
        assert_eq!(
            client.download("/source", &mut downloaded).await.unwrap(),
            content.len() as u64
        );
        assert_eq!(downloaded, content);
        assert!(client.handles.is_empty());
        let mut source = content.as_slice();
        client
            .upload("/uploaded", content.len() as u64, None, &mut source)
            .await
            .unwrap();
        assert_eq!(std::fs::read(root.join("uploaded")).unwrap(), content);
        assert!(client.handles.is_empty());
        // Replacement is explicit and names a currently open version handle.
        let original = client.open_read("/uploaded").await.unwrap().0;
        let mut replacement = &b"replacement"[..];
        client
            .upload("/uploaded", 11, Some(&original), &mut replacement)
            .await
            .unwrap();
        client.close(&original).await.unwrap();
        assert_eq!(
            std::fs::read(root.join("uploaded")).unwrap(),
            b"replacement"
        );
        let abandoned = client.begin_upload("/aborted", 4, None).await.unwrap();
        client.write(&abandoned, b"part").await.unwrap();
        client.close(&abandoned).await.unwrap();
        assert!(!root.join("aborted").exists());
        client.cancel();
        stopped(server).await;
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 2);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn rooted_client_handles_are_connection_local_and_ids_never_wrap() {
        let (root, files) = grant(true);
        std::fs::write(root.join("source"), b"a").unwrap();
        let (stream, first_server, target) = service(files.clone());
        let mut first = Client::open(stream, target, CancellationToken::new())
            .await
            .unwrap();
        let handle = first.open_read("/source").await.unwrap().0;
        let (stream, second_server, target) = service(files);
        let mut second = Client::open(stream, target, CancellationToken::new())
            .await
            .unwrap();
        let own = second.open_read("/source").await.unwrap().0;
        assert_eq!(handle.id, own.id);
        assert!(matches!(
            second.read(&handle, 0, 1).await,
            Err(Error::Invalid)
        ));
        assert_eq!(second.read(&own, 0, 1).await.unwrap().bytes, b"a");
        second.next_id = u32::MAX;
        assert!(matches!(second.stat("/source").await, Err(Error::Protocol)));
        assert!(!second.available());
        stopped(second_server).await;
        first.cancel();
        stopped(first_server).await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn rooted_client_refuses_malformed_bounds_ids_and_data_before_reuse() {
        for fault in 0..5 {
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                let (kind, _) = crate::wire::read_frame(&mut peer).await.unwrap();
                assert_eq!(kind, rpc::OPEN);
                let mut caps = limits();
                if fault == 0 {
                    caps.chunk_limit = rpc::CHUNK_LIMIT + 1;
                }
                reply(&mut peer, 0, Reply::Ready { capabilities: caps }).await;
                if fault == 0 {
                    return;
                }
                let call = request(&mut peer).await;
                if fault == 1 {
                    reply(
                        &mut peer,
                        call.id + 1,
                        Reply::File {
                            handle: 1,
                            metadata: rpc::Metadata {
                                kind: rpc::Kind::File,
                                size: "2".into(),
                                modified_ms: None,
                            },
                        },
                    )
                    .await;
                } else if fault == 2 {
                    // Header alone must refuse: no oversized payload is sent.
                    peer.write_all(&[rpc::RESPONSE]).await.unwrap();
                    peer.write_all(&(rpc::JSON_LIMIT as u32 + 1).to_be_bytes())
                        .await
                        .unwrap();
                    std::future::pending::<()>().await;
                } else {
                    reply(
                        &mut peer,
                        call.id,
                        Reply::File {
                            handle: 1,
                            metadata: rpc::Metadata {
                                kind: rpc::Kind::File,
                                size: "2".into(),
                                modified_ms: None,
                            },
                        },
                    )
                    .await;
                    let call = request(&mut peer).await;
                    if fault == 4 {
                        reply(
                            &mut peer,
                            call.id,
                            Reply::Read {
                                offset: "0".into(),
                                length: rpc::CHUNK_LIMIT as u32 + 1,
                                eof: true,
                            },
                        )
                        .await;
                        return;
                    }
                    reply(
                        &mut peer,
                        call.id,
                        Reply::Read {
                            offset: "0".into(),
                            length: 2,
                            eof: true,
                        },
                    )
                    .await;
                    let mut data = (call.id + 1).to_be_bytes().to_vec();
                    data.extend_from_slice(b"ab");
                    write_frame(&mut peer, rpc::DATA, &data).await.unwrap();
                }
            });
            let (_, target) = selected();
            let opened = Client::open(stream, target, CancellationToken::new()).await;
            if fault == 0 {
                assert!(matches!(opened, Err(Error::Protocol)));
            } else {
                let mut client = opened.unwrap();
                if fault >= 3 {
                    let handle = client.open_read("/source").await.unwrap().0;
                    assert!(matches!(
                        client.read(&handle, 0, 2).await,
                        Err(Error::Protocol)
                    ));
                } else {
                    assert!(matches!(
                        client.open_read("/source").await,
                        Err(Error::Protocol)
                    ));
                }
                assert!(!client.available());
            }
            if fault == 2 {
                server.abort();
            } else {
                server.await.unwrap();
            }
        }
    }

    #[tokio::test]
    async fn rooted_client_empty_pages_and_retired_handles_preserve_stream_bounds() {
        let (stream, mut peer) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            scripted_open(&mut peer).await;
            let call = request(&mut peer).await;
            reply(&mut peer, call.id, Reply::Directory { handle: 1 }).await;
            let call = request(&mut peer).await;
            reply(
                &mut peer,
                call.id,
                Reply::Entries {
                    entries: Vec::new(),
                    done: false,
                    skipped: rpc::PAGE_LIMIT * 4,
                },
            )
            .await;
            let call = request(&mut peer).await;
            reply(
                &mut peer,
                call.id,
                Reply::Entries {
                    entries: Vec::new(),
                    done: true,
                    skipped: 0,
                },
            )
            .await;
            let call = request(&mut peer).await;
            assert!(matches!(call.operation, Operation::Close { handle: 1 }));
            reply(&mut peer, call.id, Reply::Closed).await;
            let call = request(&mut peer).await;
            reply(&mut peer, call.id, Reply::Directory { handle: 1 }).await;
            let call = request(&mut peer).await;
            assert!(matches!(call.operation, Operation::Close { handle: 1 }));
            reply(&mut peer, call.id, Reply::Closed).await;
        });
        let (_, target) = selected();
        let mut client = Client::open(stream, target, CancellationToken::new())
            .await
            .unwrap();
        let handle = client.open_directory("/").await.unwrap();
        let page = client.read_directory(&handle, 1).await.unwrap();
        assert!(page.entries.is_empty() && !page.done);
        assert!(client.read_directory(&handle, 1).await.unwrap().done);
        client.close(&handle).await.unwrap();
        let replacement = client.open_directory("/").await.unwrap();
        assert!(matches!(client.close(&handle).await, Err(Error::Invalid)));
        client.close(&replacement).await.unwrap();
        server.await.unwrap();
    }

    #[tokio::test]
    async fn rooted_client_uncertain_finish_closes_without_replay() {
        let (stream, mut peer) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            scripted_open(&mut peer).await;
            let call = request(&mut peer).await;
            assert!(matches!(call.operation, Operation::BeginUpload { .. }));
            reply(&mut peer, call.id, Reply::Upload { handle: 1 }).await;
            let finish = request(&mut peer).await;
            assert!(matches!(
                finish.operation,
                Operation::FinishUpload { handle: 1 }
            ));
            // The peer may have published; deliberately omit the acknowledgement.
            // This proves client uncertainty/no replay, not a host crash outcome.
        });
        let (_, target) = selected();
        let mut client = Client::open(stream, target, CancellationToken::new())
            .await
            .unwrap();
        let handle = client.begin_upload("/empty", 0, None).await.unwrap();
        assert!(matches!(
            client.finish_upload(&handle).await,
            Err(Error::UncertainFinish(_))
        ));
        assert!(!client.available());
        assert!(matches!(
            client.finish_upload(&handle).await,
            Err(Error::Closed)
        ));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn upload_checkpoints_fence_begin_finish_and_observed_settlement() {
        use std::sync::Mutex;
        use UploadCheckpointEvent as Event;

        struct Journal {
            events: Arc<Mutex<Vec<Event>>>,
            fail: Option<Event>,
        }
        impl UploadCheckpoint for Journal {
            fn record(&mut self, event: Event) -> UploadCheckpointFuture<'_> {
                Box::pin(async move {
                    self.events.lock().unwrap().push(event);
                    if self.fail == Some(event) {
                        return Err(UploadCheckpointError);
                    }
                    Ok(())
                })
            }
        }

        #[derive(Clone, Copy)]
        enum Case {
            BeforeBeginFailed,
            BeginRefused,
            BeginLost,
            BeforeFinishFailed,
            FinishLost,
            FinishRefused,
            FinishRecoveryRequired,
            CompletionFailed,
            Completed,
        }
        use Case::*;
        for case in [
            BeforeBeginFailed,
            BeginRefused,
            BeginLost,
            BeforeFinishFailed,
            FinishLost,
            FinishRefused,
            FinishRecoveryRequired,
            CompletionFailed,
            Completed,
        ] {
            let (stream, mut peer) = tokio::io::duplex(8192);
            let events = Arc::new(Mutex::new(Vec::new()));
            let observed = events.clone();
            let server = tokio::spawn(async move {
                scripted_open(&mut peer).await;
                if matches!(case, BeforeBeginFailed) {
                    assert!(crate::wire::read_frame(&mut peer).await.is_err());
                    return;
                }
                let begin = request(&mut peer).await;
                assert!(matches!(begin.operation, Operation::BeginUpload { .. }));
                assert_eq!(*observed.lock().unwrap(), [Event::BeforeBegin]);
                if matches!(case, BeginLost) {
                    return;
                }
                let mut refusal = match case {
                    BeginRefused => Some(rpc::ErrorCode::Exists),
                    _ => None,
                };
                if refusal.is_none() {
                    reply(&mut peer, begin.id, Reply::Upload { handle: 1 }).await;
                }
                let id = if refusal.is_some() {
                    begin.id
                } else {
                    if matches!(case, BeforeFinishFailed) {
                        assert!(crate::wire::read_frame(&mut peer).await.is_err());
                        return;
                    }
                    let finish = request(&mut peer).await;
                    assert!(matches!(
                        finish.operation,
                        Operation::FinishUpload { handle: 1 }
                    ));
                    assert_eq!(
                        *observed.lock().unwrap(),
                        [
                            Event::BeforeBegin,
                            Event::BeginAcknowledged,
                            Event::BeforeFinish
                        ]
                    );
                    match case {
                        FinishLost => return,
                        FinishRefused => refusal = Some(rpc::ErrorCode::Conflict),
                        FinishRecoveryRequired => refusal = Some(rpc::ErrorCode::RecoveryRequired),
                        _ => {
                            reply(&mut peer, finish.id, Reply::Finished { size: "0".into() }).await
                        }
                    }
                    finish.id
                };
                if let Some(code) = refusal {
                    write_frame(
                        &mut peer,
                        rpc::RESPONSE,
                        &json(&rpc::Response {
                            id,
                            result: None,
                            error: Some(code),
                            recovery_path: (code == rpc::ErrorCode::RecoveryRequired)
                                .then(|| "/.festerm-transfer-fixture".to_owned()),
                        })
                        .unwrap(),
                    )
                    .await
                    .unwrap();
                }
                assert!(crate::wire::read_frame(&mut peer).await.is_err());
            });
            let (_, target) = selected();
            let mut client = Client::open(stream, target, CancellationToken::new())
                .await
                .unwrap();
            let mut journal = Journal {
                events: events.clone(),
                fail: match case {
                    BeforeBeginFailed => Some(Event::BeforeBegin),
                    BeforeFinishFailed => Some(Event::BeforeFinish),
                    CompletionFailed => Some(Event::FinishAcknowledged { size: 0 }),
                    _ => None,
                },
            };
            let result = client
                .upload_checkpointed("/empty", 0, None, &mut tokio::io::empty(), &mut journal)
                .await;
            let mut expected = vec![Event::BeforeBegin];
            match case {
                BeforeBeginFailed => assert!(matches!(result, Err(Error::UploadCheckpoint(_)))),
                BeginRefused => {
                    expected.push(Event::BeginRefused {
                        code: rpc::ErrorCode::Exists,
                    });
                    assert!(matches!(
                        result,
                        Err(Error::Remote {
                            code: rpc::ErrorCode::Exists,
                            ..
                        })
                    ));
                }
                BeginLost => {
                    expected.push(Event::BeginUncertain);
                    assert!(matches!(result, Err(Error::Transport(_))));
                }
                _ => {
                    expected.extend([Event::BeginAcknowledged, Event::BeforeFinish]);
                    match case {
                        BeforeFinishFailed => {
                            assert!(matches!(result, Err(Error::UploadCheckpoint(_))))
                        }
                        FinishLost => {
                            expected.push(Event::FinishUncertain);
                            assert!(matches!(result, Err(Error::UncertainFinish(_))));
                        }
                        FinishRefused => {
                            expected.push(Event::FinishRefused {
                                code: rpc::ErrorCode::Conflict,
                            });
                            assert!(matches!(
                                result,
                                Err(Error::Remote {
                                    code: rpc::ErrorCode::Conflict,
                                    ..
                                })
                            ));
                        }
                        FinishRecoveryRequired => {
                            expected.push(Event::FinishUncertain);
                            assert!(matches!(
                                result,
                                Err(Error::Remote {
                                    code: rpc::ErrorCode::RecoveryRequired,
                                    ..
                                })
                            ));
                        }
                        CompletionFailed => {
                            expected.push(Event::FinishAcknowledged { size: 0 });
                            assert!(
                                matches!(result, Err(Error::UncertainFinish(error)) if matches!(*error, Error::UploadCheckpoint(_)))
                            );
                        }
                        Completed => {
                            expected.push(Event::FinishAcknowledged { size: 0 });
                            assert_eq!(result.unwrap(), 0);
                        }
                        _ => unreachable!(),
                    }
                }
            }
            assert_eq!(*events.lock().unwrap(), expected);
            assert_eq!(
                client.available(),
                matches!(
                    case,
                    BeforeBeginFailed | BeginRefused | FinishRefused | Completed
                )
            );
            drop(client);
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn rooted_client_dropped_finish_future_cannot_be_replayed() {
        let (stream, mut peer) = tokio::io::duplex(8192);
        let (received, finish_received) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            scripted_open(&mut peer).await;
            let call = request(&mut peer).await;
            reply(&mut peer, call.id, Reply::Upload { handle: 1 }).await;
            let call = request(&mut peer).await;
            assert!(matches!(
                call.operation,
                Operation::FinishUpload { handle: 1 }
            ));
            received.send(()).unwrap();
            // The next observation must be closure, never another finish.
            assert!(crate::wire::read_frame(&mut peer).await.is_err());
        });
        let (_, target) = selected();
        let mut client = Client::open(stream, target, CancellationToken::new())
            .await
            .unwrap();
        let handle = client.begin_upload("/empty", 0, None).await.unwrap();
        {
            let mut finish = Box::pin(client.finish_upload(&handle));
            tokio::select! {
                result = &mut finish => panic!("finish has no acknowledgement: {result:?}"),
                ready = finish_received => ready.unwrap(),
            }
        }
        assert!(!client.available());
        assert!(matches!(
            client.finish_upload(&handle).await,
            Err(Error::Closed)
        ));
        server.await.unwrap();
    }

    #[tokio::test]
    async fn rooted_client_wrong_source_lengths_abort_without_publication() {
        for bytes in [&b""[..], &b"ab"[..]] {
            let (root, files) = grant(true);
            let (stream, server, target) = service(files);
            let mut client = Client::open(stream, target, CancellationToken::new())
                .await
                .unwrap();
            let mut source = bytes;
            assert!(matches!(
                client.upload("/aborted", 1, None, &mut source).await,
                Err(Error::Invalid)
            ));
            assert!(!client.available());
            stopped(server).await;
            assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[tokio::test]
    async fn rooted_client_completed_upload_refusal_keeps_source_unread_and_allows_fresh_review() {
        for code in [rpc::ErrorCode::Exists, rpc::ErrorCode::Conflict] {
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                scripted_open(&mut peer).await;
                let begin = request(&mut peer).await;
                assert!(matches!(begin.operation, Operation::BeginUpload { .. }));
                write_frame(
                    &mut peer,
                    rpc::RESPONSE,
                    &json(&rpc::Response {
                        id: begin.id,
                        result: None,
                        error: Some(code),
                        recovery_path: None,
                    })
                    .unwrap(),
                )
                .await
                .unwrap();
                let review = request(&mut peer).await;
                assert!(matches!(review.operation, Operation::OpenRead { .. }));
                reply(
                    &mut peer,
                    review.id,
                    Reply::File {
                        handle: 9,
                        metadata: rpc::Metadata {
                            kind: rpc::Kind::File,
                            size: "1".into(),
                            modified_ms: None,
                        },
                    },
                )
                .await;
                let ping = request(&mut peer).await;
                assert!(matches!(ping.operation, Operation::Ping { .. }));
                reply(&mut peer, ping.id, Reply::Pong).await;
                let close = request(&mut peer).await;
                assert!(matches!(close.operation, Operation::Close { handle: 9 }));
                reply(&mut peer, close.id, Reply::Closed).await;
                let mut eof = [0];
                assert_eq!(peer.read(&mut eof).await.unwrap(), 0);
            });
            let mut client = Client::open(stream, selected().1, CancellationToken::new())
                .await
                .unwrap();
            let mut source = std::io::Cursor::new(b"new bytes");
            assert!(matches!(
                client.upload("/target", 9, None, &mut source).await,
                Err(Error::Remote {
                    code: rpc::ErrorCode::Exists | rpc::ErrorCode::Conflict,
                    ..
                })
            ));
            assert_eq!(source.position(), 0);
            assert!(client.available());
            let (review, metadata) = client.open_read("/target").await.unwrap();
            assert_eq!(metadata.size, "1");
            client.ping().await.unwrap();
            client.close(&review).await.unwrap();
            client.cancel();
            tokio::time::timeout(std::time::Duration::from_secs(2), server)
                .await
                .unwrap()
                .unwrap();
        }
    }

    #[tokio::test]
    async fn rooted_client_completed_finish_refusal_keeps_stream_and_allows_fresh_review() {
        for code in [rpc::ErrorCode::Exists, rpc::ErrorCode::Conflict] {
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                scripted_open(&mut peer).await;
                let begin = request(&mut peer).await;
                assert!(matches!(begin.operation, Operation::BeginUpload { .. }));
                reply(&mut peer, begin.id, Reply::Upload { handle: 1 }).await;
                let write = request(&mut peer).await;
                assert!(matches!(
                    write.operation,
                    Operation::Write { handle: 1, .. }
                ));
                let (kind, bytes) = crate::wire::read_frame(&mut peer).await.unwrap();
                assert_eq!(kind, rpc::DATA);
                assert_eq!(u32::from_be_bytes(bytes[..4].try_into().unwrap()), write.id);
                assert_eq!(&bytes[4..], b"new bytes");
                reply(&mut peer, write.id, Reply::Written { offset: "9".into() }).await;
                let finish = request(&mut peer).await;
                assert!(matches!(
                    finish.operation,
                    Operation::FinishUpload { handle: 1 }
                ));
                write_frame(
                    &mut peer,
                    rpc::RESPONSE,
                    &json(&rpc::Response {
                        id: finish.id,
                        result: None,
                        error: Some(code),
                        recovery_path: None,
                    })
                    .unwrap(),
                )
                .await
                .unwrap();
                let review = request(&mut peer).await;
                assert!(matches!(review.operation, Operation::OpenRead { .. }));
                reply(
                    &mut peer,
                    review.id,
                    Reply::File {
                        handle: 9,
                        metadata: rpc::Metadata {
                            kind: rpc::Kind::File,
                            size: "1".into(),
                            modified_ms: None,
                        },
                    },
                )
                .await;
                let ping = request(&mut peer).await;
                assert!(matches!(ping.operation, Operation::Ping { .. }));
                reply(&mut peer, ping.id, Reply::Pong).await;
                let close = request(&mut peer).await;
                assert!(matches!(close.operation, Operation::Close { handle: 9 }));
                reply(&mut peer, close.id, Reply::Closed).await;
                let mut eof = [0];
                assert_eq!(peer.read(&mut eof).await.unwrap(), 0);
            });
            let mut client = Client::open(stream, selected().1, CancellationToken::new())
                .await
                .unwrap();
            let mut source = std::io::Cursor::new(b"new bytes");
            assert!(matches!(
                client.upload("/target", 9, None, &mut source).await,
                Err(Error::Remote {
                    code: rpc::ErrorCode::Exists | rpc::ErrorCode::Conflict,
                    ..
                })
            ));
            assert_eq!(source.position(), 9);
            assert!(client.available());
            let (review, metadata) = client.open_read("/target").await.unwrap();
            assert_eq!(metadata.size, "1");
            client.ping().await.unwrap();
            client.close(&review).await.unwrap();
            client.cancel();
            tokio::time::timeout(std::time::Duration::from_secs(2), server)
                .await
                .unwrap()
                .unwrap();
        }
    }

    #[tokio::test]
    async fn rooted_client_dropped_upload_begin_closes_without_reading_source() {
        let (stream, mut peer) = tokio::io::duplex(8192);
        let (sent, received) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            scripted_open(&mut peer).await;
            let begin = request(&mut peer).await;
            assert!(matches!(begin.operation, Operation::BeginUpload { .. }));
            sent.send(()).unwrap();
            let mut eof = [0];
            assert_eq!(peer.read(&mut eof).await.unwrap(), 0);
        });
        let mut client = Client::open(stream, selected().1, CancellationToken::new())
            .await
            .unwrap();
        let mut source = std::io::Cursor::new(b"new bytes");
        {
            let mut upload = Box::pin(client.upload("/target", 9, None, &mut source));
            tokio::select! {
                result = &mut upload => panic!("begin must remain pending: {result:?}"),
                ready = received => ready.unwrap(),
            }
        }
        assert!(!client.available());
        assert_eq!(source.position(), 0);
        tokio::time::timeout(std::time::Duration::from_secs(2), server)
            .await
            .unwrap()
            .unwrap();
    }

    struct InterruptedSource {
        prefix: &'static [u8],
        delay: Option<std::pin::Pin<Box<tokio::time::Sleep>>>,
    }
    impl AsyncRead for InterruptedSource {
        fn poll_read(
            mut self: std::pin::Pin<&mut Self>,
            cx: &mut std::task::Context<'_>,
            buffer: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<io::Result<()>> {
            if !self.prefix.is_empty() {
                let length = buffer.remaining().min(self.prefix.len());
                buffer.put_slice(&self.prefix[..length]);
                self.prefix = &self.prefix[length..];
                return std::task::Poll::Ready(Ok(()));
            }
            if let Some(delay) = self.delay.as_mut() {
                std::task::ready!(std::future::Future::poll(delay.as_mut(), cx));
            }
            std::task::Poll::Ready(Err(io::ErrorKind::Interrupted.into()))
        }
    }

    #[tokio::test]
    async fn rooted_client_interrupted_upload_closes_handle_and_keeps_stream_usable() {
        let (root, files) = grant(true);
        let (stream, server, target) = service(files);
        let mut client = Client::open(stream, target, CancellationToken::new())
            .await
            .unwrap();
        assert!(matches!(
            client
                .upload(
                    "/cancelled",
                    14,
                    None,
                    &mut InterruptedSource {
                        prefix: b"partial",
                        delay: None,
                    }
                )
                .await,
            Err(Error::LocalIo(io::ErrorKind::Interrupted))
        ));
        assert!(
            client.available(),
            "confirmed abort must preserve the stream"
        );
        client.ping().await.unwrap();
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        let mut source = &b"next"[..];
        assert_eq!(
            client.upload("/next", 4, None, &mut source).await.unwrap(),
            4
        );
        assert_eq!(std::fs::read(root.join("next")).unwrap(), b"next");
        client.cancel();
        stopped(server).await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn rooted_client_interrupted_eof_check_aborts_instead_of_finishing() {
        let (root, files) = grant(true);
        let (stream, server, target) = service(files);
        let mut client = Client::open(stream, target, CancellationToken::new())
            .await
            .unwrap();
        let mut source = InterruptedSource {
            prefix: b"a",
            delay: None,
        };
        assert!(matches!(
            client.upload("/not-published", 1, None, &mut source).await,
            Err(Error::LocalIo(io::ErrorKind::Interrupted))
        ));
        client.ping().await.unwrap();
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        client.cancel();
        stopped(server).await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn rooted_client_returned_download_io_failures_preserve_channel() {
        struct InterruptedSink {
            write_fails: bool,
            bytes: Vec<u8>,
        }
        impl AsyncWrite for InterruptedSink {
            fn poll_write(
                mut self: std::pin::Pin<&mut Self>,
                _: &mut std::task::Context<'_>,
                bytes: &[u8],
            ) -> std::task::Poll<io::Result<usize>> {
                if self.write_fails {
                    return std::task::Poll::Ready(Err(io::ErrorKind::Interrupted.into()));
                }
                self.bytes.extend_from_slice(bytes);
                std::task::Poll::Ready(Ok(bytes.len()))
            }
            fn poll_flush(
                self: std::pin::Pin<&mut Self>,
                _: &mut std::task::Context<'_>,
            ) -> std::task::Poll<io::Result<()>> {
                std::task::Poll::Ready(Err(io::ErrorKind::Interrupted.into()))
            }
            fn poll_shutdown(
                self: std::pin::Pin<&mut Self>,
                _: &mut std::task::Context<'_>,
            ) -> std::task::Poll<io::Result<()>> {
                std::task::Poll::Ready(Ok(()))
            }
        }
        for write_fails in [true, false] {
            let (root, files) = grant(true);
            std::fs::write(root.join("source"), b"unchanged").unwrap();
            let (stream, server, target) = service(files);
            let mut client = Client::open(stream, target, CancellationToken::new())
                .await
                .unwrap();
            let mut sink = InterruptedSink {
                write_fails,
                bytes: Vec::new(),
            };
            assert!(matches!(
                client.download("/source", &mut sink).await,
                Err(Error::LocalIo(io::ErrorKind::Interrupted))
            ));
            assert!(client.available());
            client.ping().await.unwrap();
            let mut next = Vec::new();
            client.download("/source", &mut next).await.unwrap();
            assert_eq!(next, b"unchanged");
            assert_eq!(std::fs::read(root.join("source")).unwrap(), b"unchanged");
            client.cancel();
            stopped(server).await;
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[tokio::test(start_paused = true)]
    async fn rooted_client_failed_abort_preserves_both_errors_and_original_deadline() {
        for withheld in [true, false] {
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                scripted_open(&mut peer).await;
                let begin = request(&mut peer).await;
                assert!(matches!(begin.operation, Operation::BeginUpload { .. }));
                reply(&mut peer, begin.id, Reply::Upload { handle: 1 }).await;
                let write = request(&mut peer).await;
                assert!(matches!(write.operation, Operation::Write { .. }));
                let (kind, data) = crate::wire::read_frame(&mut peer).await.unwrap();
                assert_eq!(kind, rpc::DATA);
                assert_eq!(&data[..4], &write.id.to_be_bytes());
                assert_eq!(&data[4..], b"a");
                reply(&mut peer, write.id, Reply::Written { offset: "1".into() }).await;
                let close = request(&mut peer).await;
                assert!(matches!(close.operation, Operation::Close { handle: 1 }));
                if !withheld {
                    reply(&mut peer, close.id, Reply::Pong).await;
                }
                let mut byte = [0];
                assert_eq!(peer.read(&mut byte).await.unwrap(), 0, "no retry or Finish");
            });
            let mut client = Client::open(stream, selected().1, CancellationToken::new())
                .await
                .unwrap();
            let started = tokio::time::Instant::now();
            let mut source = InterruptedSource {
                prefix: b"a",
                delay: Some(Box::pin(tokio::time::sleep(
                    DEADLINE - std::time::Duration::from_secs(1),
                ))),
            };
            let error = client
                .upload("/cancelled", 2, None, &mut source)
                .await
                .unwrap_err();
            match error {
                Error::CleanupFailed { operation, cleanup } => {
                    assert!(matches!(
                        *operation,
                        Error::LocalIo(io::ErrorKind::Interrupted)
                    ));
                    if withheld {
                        assert!(matches!(*cleanup, Error::Deadline));
                        assert_eq!(started.elapsed(), DEADLINE);
                    } else {
                        assert!(matches!(*cleanup, Error::Protocol));
                    }
                }
                other => panic!("both failures required: {other:?}"),
            }
            assert!(!client.available());
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn rooted_client_late_ready_abort_ack_cannot_keep_stream() {
        let (stream, mut peer) = tokio::io::duplex(8192);
        let (seen, received) = tokio::sync::oneshot::channel();
        let (release, released) = tokio::sync::oneshot::channel();
        let (replied, reply_ready) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            scripted_open(&mut peer).await;
            let begin = request(&mut peer).await;
            assert!(matches!(begin.operation, Operation::BeginUpload { .. }));
            reply(&mut peer, begin.id, Reply::Upload { handle: 1 }).await;
            let close = request(&mut peer).await;
            assert!(matches!(close.operation, Operation::Close { handle: 1 }));
            seen.send(()).unwrap();
            released.await.unwrap();
            reply(&mut peer, close.id, Reply::Closed).await;
            replied.send(()).unwrap();
            let mut byte = [0];
            assert_eq!(peer.read(&mut byte).await.unwrap(), 0);
        });
        let mut client = Client::open(stream, selected().1, CancellationToken::new())
            .await
            .unwrap();
        let mut source = InterruptedSource {
            prefix: b"",
            delay: None,
        };
        let mut upload = Box::pin(client.upload("/cancelled", 1, None, &mut source));
        tokio::select! {
            result = &mut upload => panic!("Close must remain pending: {result:?}"),
            result = received => result.unwrap(),
        }
        release.send(()).unwrap();
        reply_ready.await.unwrap();
        // The response is readable, but the client task is not polled until
        // after its original local-I/O deadline. A late reply cannot win.
        tokio::time::pause();
        tokio::time::advance(DEADLINE + std::time::Duration::from_secs(1)).await;
        assert!(
            matches!(upload.await, Err(Error::CleanupFailed { operation, cleanup })
            if matches!(*operation, Error::LocalIo(io::ErrorKind::Interrupted))
                && matches!(*cleanup, Error::Deadline))
        );
        assert!(!client.available());
        server.await.unwrap();
    }

    #[cfg(feature = "host-routing")]
    #[tokio::test]
    async fn ordinary_files_client_flush_error_fences_late_account_cutover() {
        use std::sync::atomic::{AtomicBool, Ordering};
        struct CutoverFlush(Arc<AtomicBool>);
        impl AsyncWrite for CutoverFlush {
            fn poll_write(
                self: std::pin::Pin<&mut Self>,
                _: &mut std::task::Context<'_>,
                bytes: &[u8],
            ) -> std::task::Poll<io::Result<usize>> {
                std::task::Poll::Ready(Ok(bytes.len()))
            }
            fn poll_flush(
                self: std::pin::Pin<&mut Self>,
                _: &mut std::task::Context<'_>,
            ) -> std::task::Poll<io::Result<()>> {
                self.0.store(false, Ordering::SeqCst);
                std::task::Poll::Ready(Err(io::ErrorKind::Interrupted.into()))
            }
            fn poll_shutdown(
                self: std::pin::Pin<&mut Self>,
                _: &mut std::task::Context<'_>,
            ) -> std::task::Poll<io::Result<()>> {
                std::task::Poll::Ready(Ok(()))
            }
        }
        let scope = rpc::HostScope {
            host: Default::default(),
            installation: Default::default(),
            epoch: "29".into(),
        };
        let expected = scope.clone();
        let (stream, mut peer) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            scripted_host_open(&mut peer, &expected).await;
            let open = request(&mut peer).await;
            assert!(matches!(open.operation, Operation::OpenRead { .. }));
            reply(
                &mut peer,
                open.id,
                Reply::File {
                    handle: 1,
                    metadata: rpc::Metadata {
                        kind: rpc::Kind::File,
                        size: "1".into(),
                        modified_ms: None,
                    },
                },
            )
            .await;
            let read = request(&mut peer).await;
            assert!(matches!(read.operation, Operation::Read { handle: 1, .. }));
            reply(
                &mut peer,
                read.id,
                Reply::Read {
                    offset: "0".into(),
                    length: 1,
                    eof: true,
                },
            )
            .await;
            let mut data = read.id.to_be_bytes().to_vec();
            data.push(b'x');
            write_frame(&mut peer, rpc::DATA, &data).await.unwrap();
            let close = request(&mut peer).await;
            assert!(matches!(close.operation, Operation::Close { handle: 1 }));
            reply(&mut peer, close.id, Reply::Closed).await;
            // No second Close or other request after the flush retires its account.
            let mut byte = [0];
            assert_eq!(peer.read(&mut byte).await.unwrap(), 0);
        });
        let current = Arc::new(AtomicBool::new(true));
        let checked = current.clone();
        let guard = crate::host_client::ordinary::OrdinaryAccountGuard::new(
            CancellationToken::new(),
            Arc::new(move || {
                if checked.load(Ordering::SeqCst) {
                    Ok(())
                } else {
                    Err(festerm_host_protocol::ContractError::Stale)
                }
            }),
        );
        let (mut client, _) = Client::open_host_guarded(
            stream,
            &scope.host,
            &scope.installation,
            None,
            guard,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(matches!(
            client.download("/source", &mut CutoverFlush(current)).await,
            Err(Error::Cancelled)
        ));
        assert!(!client.available());
        server.await.unwrap();
    }

    #[tokio::test]
    async fn rooted_client_dropped_or_cancelled_abort_still_fences_stream() {
        for cancel_during_close in [false, true] {
            let (stream, mut peer) = tokio::io::duplex(8192);
            let (seen, received) = tokio::sync::oneshot::channel();
            let server = tokio::spawn(async move {
                scripted_open(&mut peer).await;
                let begin = request(&mut peer).await;
                assert!(matches!(begin.operation, Operation::BeginUpload { .. }));
                reply(&mut peer, begin.id, Reply::Upload { handle: 1 }).await;
                let close = request(&mut peer).await;
                assert!(matches!(close.operation, Operation::Close { handle: 1 }));
                seen.send(()).unwrap();
                let mut byte = [0];
                assert_eq!(peer.read(&mut byte).await.unwrap(), 0);
            });
            let cancel = CancellationToken::new();
            let mut client = Client::open(stream, selected().1, cancel.clone())
                .await
                .unwrap();
            let mut source = InterruptedSource {
                prefix: b"",
                delay: None,
            };
            {
                let mut upload = Box::pin(client.upload("/cancelled", 1, None, &mut source));
                tokio::select! {
                    result = &mut upload => panic!("Close must remain pending: {result:?}"),
                    result = received => result.unwrap(),
                }
                if cancel_during_close {
                    cancel.cancel();
                    assert!(
                        matches!(upload.await, Err(Error::CleanupFailed { cleanup, .. })
                        if matches!(*cleanup, Error::Cancelled))
                    );
                }
            }
            assert!(!client.available());
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn rooted_client_cancel_and_dropped_local_read_abort_owned_upload() {
        use std::{
            pin::Pin,
            task::{Context, Poll},
        };
        struct WaitingSource(Option<tokio::sync::oneshot::Sender<()>>);
        impl AsyncRead for WaitingSource {
            fn poll_read(
                mut self: Pin<&mut Self>,
                _: &mut Context<'_>,
                _: &mut tokio::io::ReadBuf<'_>,
            ) -> Poll<io::Result<()>> {
                if let Some(ready) = self.0.take() {
                    let _ = ready.send(());
                }
                Poll::Pending
            }
        }
        for cancel_token in [false, true] {
            let (root, files) = grant(true);
            let (stream, server, target) = service(files);
            let cancel = CancellationToken::new();
            let mut client = Client::open(stream, target, cancel.clone()).await.unwrap();
            let (ready, waiting) = tokio::sync::oneshot::channel();
            let mut source = WaitingSource(Some(ready));
            {
                let mut upload = Box::pin(client.upload("/aborted", 1, None, &mut source));
                tokio::select! {
                    result = &mut upload => panic!("source must remain pending: {result:?}"),
                    ready = waiting => ready.unwrap(),
                }
                if cancel_token {
                    cancel.cancel();
                    assert!(matches!(upload.await, Err(Error::Cancelled)));
                }
            }
            assert!(!client.available());
            stopped(server).await;
            assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
            std::fs::remove_dir_all(root).unwrap();
        }
    }
    async fn reviewed_open(
        peer: &mut DuplexStream,
        scope: &rpc::HostScope,
        operations: Vec<String>,
    ) {
        reviewed_host_open(peer, scope, rpc::HOST_VERSION, operations).await;
    }
    async fn reviewed_host_open(
        peer: &mut DuplexStream,
        scope: &rpc::HostScope,
        version: u16,
        operations: Vec<String>,
    ) {
        write_frame(
            peer,
            rpc::HOST_DESCRIPTION,
            &json(&rpc::HostDescription {
                version,
                scope: scope.clone(),
                filesystem: Some(limits()),
            })
            .unwrap(),
        )
        .await
        .unwrap();
        let (kind, bytes) = crate::wire::read_frame(peer).await.unwrap();
        assert_eq!(kind, rpc::OPEN);
        let open: rpc::HostOpen = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            open.version,
            if version == rpc::HOST_LOCATIONS_VERSION {
                version
            } else {
                rpc::HOST_REVIEWED_VERSION
            }
        );
        assert_eq!(open.scope, *scope);
        reply(
            peer,
            0,
            Reply::ReadyV3 {
                capabilities: rpc::OperationCapabilities {
                    version: rpc::HOST_REVIEWED_VERSION,
                    write: true,
                    operations,
                    chunk_limit: rpc::CHUNK_LIMIT,
                    page_limit: rpc::PAGE_LIMIT,
                    handle_limit: rpc::HANDLE_LIMIT,
                },
            },
        )
        .await;
    }
    fn reviewed_scope() -> rpc::HostScope {
        rpc::HostScope {
            host: Default::default(),
            installation: Default::default(),
            epoch: "29".into(),
        }
    }

    async fn range_fixture_chunk(
        stream: &mut DuplexStream,
        id: u32,
        offset: usize,
        bytes: &[u8],
        eof: bool,
    ) {
        reply(
            stream,
            id,
            Reply::Read {
                offset: offset.to_string(),
                length: bytes.len() as u32,
                eof,
            },
        )
        .await;
        let mut data = id.to_be_bytes().to_vec();
        data.extend_from_slice(bytes);
        write_frame(stream, rpc::DATA, &data).await.unwrap();
    }

    #[tokio::test]
    async fn read_prefix_digest_verifies_before_suffix_and_only_falls_back_when_absent() {
        const SOURCE: &[u8] = b"prefix|suffix";
        const OFFSET: usize = 7;
        #[derive(Clone, Copy)]
        enum Peer {
            Advertised,
            Older,
            Refused,
            Mismatched,
        }

        for mode in [
            Peer::Advertised,
            Peer::Older,
            Peer::Refused,
            Peer::Mismatched,
        ] {
            let (stream, mut peer) = tokio::io::duplex(8192);
            let scope = reviewed_scope();
            let host_scope = scope.clone();
            let server = tokio::spawn(async move {
                let operations = if matches!(mode, Peer::Older) {
                    vec![]
                } else {
                    vec![
                        rpc::READ_PREFIX_DIGEST_OPERATION.into(),
                        rpc::READ_RANGE_OPERATION.into(),
                    ]
                };
                reviewed_open(&mut peer, &host_scope, operations).await;
                let opened = request(&mut peer).await;
                assert!(matches!(opened.operation, Operation::OpenRead { .. }));
                let info = rpc::Metadata {
                    kind: rpc::Kind::File,
                    size: SOURCE.len().to_string(),
                    modified_ms: Some("29".into()),
                };
                reply(
                    &mut peer,
                    opened.id,
                    Reply::File {
                        handle: 1,
                        metadata: info.clone(),
                    },
                )
                .await;
                let prefix = request(&mut peer).await;
                if matches!(mode, Peer::Older) {
                    assert!(matches!(
                        prefix.operation,
                        Operation::Read { handle: 1, ref offset, length }
                            if offset == "0" && length as usize == OFFSET
                    ));
                    range_fixture_chunk(&mut peer, prefix.id, 0, &SOURCE[..OFFSET], false).await;
                } else {
                    assert!(matches!(
                        prefix.operation,
                        Operation::ReadPrefixDigest { handle: 1, ref offset }
                            if rpc::decimal(offset) == Some(OFFSET as u64)
                    ));
                    if matches!(mode, Peer::Refused) {
                        write_frame(
                            &mut peer,
                            rpc::RESPONSE,
                            &json(&rpc::Response {
                                id: prefix.id,
                                result: None,
                                error: Some(rpc::ErrorCode::Denied),
                                recovery_path: None,
                            })
                            .unwrap(),
                        )
                        .await
                        .unwrap();
                    } else {
                        let digest = if matches!(mode, Peer::Mismatched) {
                            Sha256::digest(b"changed prefix")
                        } else {
                            Sha256::digest(&SOURCE[..OFFSET])
                        };
                        reply(
                            &mut peer,
                            prefix.id,
                            Reply::ReadPrefixDigest {
                                offset: OFFSET.to_string(),
                                digest: digest.into(),
                                metadata: info,
                            },
                        )
                        .await;
                    }
                }
                if matches!(mode, Peer::Refused | Peer::Mismatched) {
                    let mut byte = [0];
                    assert_eq!(peer.read(&mut byte).await.unwrap(), 0);
                    return;
                }
                let suffix = request(&mut peer).await;
                match (&suffix.operation, mode) {
                    (
                        Operation::Read {
                            handle: 1, offset, ..
                        },
                        Peer::Older,
                    )
                    | (
                        Operation::ReadRange {
                            handle: 1, offset, ..
                        },
                        Peer::Advertised,
                    ) => {
                        assert_eq!(rpc::decimal(offset), Some(OFFSET as u64));
                    }
                    _ => panic!("unexpected first suffix request: {:?}", suffix.operation),
                }
                range_fixture_chunk(&mut peer, suffix.id, OFFSET, &SOURCE[OFFSET..], true).await;
                let close = request(&mut peer).await;
                assert!(matches!(close.operation, Operation::Close { handle: 1 }));
                reply(&mut peer, close.id, Reply::Closed).await;
            });
            let (mut client, _) = Client::open_host_reviewed(
                stream,
                &scope.host,
                &scope.installation,
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .unwrap();
            let (handle, _) = client.open_readable_file("/source").await.unwrap();
            let mut suffix = Vec::new();
            let result = client
                .verify_read_prefix(
                    &handle,
                    OFFSET as u64,
                    Sha256::digest(&SOURCE[..OFFSET]).into(),
                )
                .await;
            match mode {
                Peer::Advertised | Peer::Older => {
                    result.unwrap();
                    assert_eq!(
                        client
                            .download_readable_handle_from(handle, OFFSET as u64, &mut suffix)
                            .await
                            .unwrap(),
                        SOURCE.len() as u64
                    );
                    assert_eq!(suffix, SOURCE[OFFSET..]);
                }
                Peer::Refused | Peer::Mismatched => {
                    let expected = if matches!(mode, Peer::Refused) {
                        rpc::ErrorCode::Denied
                    } else {
                        rpc::ErrorCode::Conflict
                    };
                    assert!(matches!(result, Err(Error::Remote { code, .. }) if code == expected));
                    assert!(suffix.is_empty());
                }
            }
            drop(client);
            server.await.unwrap();
        }
    }

    #[tokio::test(start_paused = true)]
    async fn read_range_amortizes_latency_and_keeps_old_host_fallback() {
        const RTT: std::time::Duration = std::time::Duration::from_millis(60);
        const FULL_CHUNKS: usize = 16;
        let contents = Arc::new(
            (0..rpc::CHUNK_LIMIT * FULL_CHUNKS + 17)
                .map(|position| (position % 251) as u8)
                .collect::<Vec<_>>(),
        );
        for (advertised, expected_requests) in [(false, 17), (true, 3)] {
            let (stream, mut peer) = tokio::io::duplex(8192);
            let scope = reviewed_scope();
            let host_scope = scope.clone();
            let source = contents.clone();
            let server = tokio::spawn(async move {
                let operations = advertised
                    .then(|| rpc::READ_RANGE_OPERATION.to_owned())
                    .into_iter()
                    .collect();
                reviewed_open(&mut peer, &host_scope, operations).await;
                let opened = request(&mut peer).await;
                assert!(matches!(opened.operation, Operation::OpenRead { .. }));
                reply(
                    &mut peer,
                    opened.id,
                    Reply::File {
                        handle: 1,
                        metadata: rpc::Metadata {
                            kind: rpc::Kind::File,
                            size: source.len().to_string(),
                            modified_ms: None,
                        },
                    },
                )
                .await;
                let mut offset = 0;
                let mut requests = 0;
                while offset < source.len() {
                    let call = request(&mut peer).await;
                    let (handle, requested, length, count) = match call.operation {
                        Operation::ReadRange {
                            handle,
                            offset,
                            length,
                        } if advertised => (handle, offset, length, rpc::READ_RANGE_CHUNKS),
                        Operation::Read {
                            handle,
                            offset,
                            length,
                        } if !advertised => (handle, offset, length, 1),
                        _ => panic!("unexpected download operation"),
                    };
                    assert_eq!(handle, 1);
                    assert_eq!(requested, offset.to_string());
                    assert_eq!(length as usize, rpc::CHUNK_LIMIT);
                    requests += 1;
                    tokio::time::sleep(RTT).await;
                    for _ in 0..count {
                        let next = (offset + length as usize).min(source.len());
                        let eof = next == source.len();
                        range_fixture_chunk(&mut peer, call.id, offset, &source[offset..next], eof)
                            .await;
                        offset = next;
                        if eof {
                            break;
                        }
                    }
                }
                let close = request(&mut peer).await;
                assert!(matches!(close.operation, Operation::Close { handle: 1 }));
                reply(&mut peer, close.id, Reply::Closed).await;
                requests
            });
            let (mut client, _) = Client::open_host_reviewed(
                stream,
                &scope.host,
                &scope.installation,
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .unwrap();
            let started = tokio::time::Instant::now();
            let mut output = Vec::new();
            assert_eq!(
                client
                    .download_readable_path_batched("/source", &mut output)
                    .await
                    .unwrap(),
                contents.len() as u64
            );
            assert_eq!(&output, contents.as_ref());
            assert_eq!(started.elapsed(), RTT * expected_requests as u32);
            assert_eq!(server.await.unwrap(), expected_requests);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn read_range_stall_or_cancel_retires_the_dedicated_stream_without_replay() {
        use std::{
            pin::Pin,
            task::{Context, Poll},
        };

        struct Sink {
            seen: Vec<u8>,
            cancel: Option<CancellationToken>,
        }
        impl AsyncWrite for Sink {
            fn poll_write(
                mut self: Pin<&mut Self>,
                _: &mut Context<'_>,
                bytes: &[u8],
            ) -> Poll<io::Result<usize>> {
                self.seen.extend_from_slice(bytes);
                if let Some(cancel) = &self.cancel {
                    cancel.cancel();
                }
                Poll::Ready(Ok(bytes.len()))
            }
            fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
                Poll::Ready(Ok(()))
            }
            fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
                Poll::Ready(Ok(()))
            }
        }

        for cancel_during_range in [false, true] {
            let (stream, mut peer) = tokio::io::duplex(8192);
            let scope = reviewed_scope();
            let host_scope = scope.clone();
            let server = tokio::spawn(async move {
                reviewed_open(
                    &mut peer,
                    &host_scope,
                    vec![rpc::READ_RANGE_OPERATION.into()],
                )
                .await;
                let opened = request(&mut peer).await;
                assert!(matches!(opened.operation, Operation::OpenRead { .. }));
                reply(
                    &mut peer,
                    opened.id,
                    Reply::File {
                        handle: 1,
                        metadata: rpc::Metadata {
                            kind: rpc::Kind::File,
                            size: (rpc::CHUNK_LIMIT + 1).to_string(),
                            modified_ms: None,
                        },
                    },
                )
                .await;
                let range = request(&mut peer).await;
                assert!(matches!(
                    range.operation,
                    Operation::ReadRange { handle: 1, .. }
                ));
                range_fixture_chunk(&mut peer, range.id, 0, &vec![0xa1; rpc::CHUNK_LIMIT], false)
                    .await;
                assert!(crate::wire::read_frame(&mut peer).await.is_err());
            });
            let cancel = CancellationToken::new();
            let (mut client, _) = Client::open_host_reviewed(
                stream,
                &scope.host,
                &scope.installation,
                cancel.clone(),
            )
            .await
            .unwrap()
            .unwrap();
            let mut sink = Sink {
                seen: Vec::new(),
                cancel: cancel_during_range.then_some(cancel),
            };
            let started = tokio::time::Instant::now();
            let result = client
                .download_readable_path_batched("/source", &mut sink)
                .await;
            if cancel_during_range {
                assert!(matches!(result, Err(Error::Cancelled)));
            } else {
                assert!(matches!(result, Err(Error::Deadline)));
                assert_eq!(started.elapsed(), DEADLINE);
            }
            assert_eq!(sink.seen, vec![0xa1; rpc::CHUNK_LIMIT]);
            assert!(!client.available());
            server.await.unwrap();
        }
    }

    #[tokio::test(start_paused = true)]
    async fn read_range_pending_sink_write_cannot_resume_at_exact_deadline() {
        use std::{
            task::{Context, Poll, Waker},
            time::Duration,
        };
        use tokio::time::{advance, Instant};

        // Put the exact deadline between timer ticks. The range fence still
        // needs to win when the sink wakes before the rounded timer.
        advance(Duration::from_nanos(1)).await;
        for cancel_at_deadline in [false, true] {
            let cancel = CancellationToken::new();
            let (mut sink, mut peer) = tokio::io::duplex(1);
            sink.write_all(b"a").await.unwrap();
            let deadline = Instant::now() + DEADLINE;
            {
                let write = range_step(&cancel, deadline, async {
                    sink.write_all(b"b")
                        .await
                        .map_err(|error| Error::LocalIo(error.kind()))
                });
                tokio::pin!(write);
                let mut context = Context::from_waker(Waker::noop());
                assert!(write.as_mut().poll(&mut context).is_pending());
                advance(DEADLINE).await;
                assert_eq!(Instant::now(), deadline);
                let mut first = [0];
                peer.read_exact(&mut first).await.unwrap();
                assert_eq!(&first, b"a");
                if cancel_at_deadline {
                    cancel.cancel();
                }
                let outcome = write.as_mut().poll(&mut context);
                assert!(matches!(
                    (cancel_at_deadline, outcome),
                    (false, Poll::Ready(Err(Error::Deadline)))
                        | (true, Poll::Ready(Err(Error::Cancelled)))
                ));
            }
            drop(sink);
            assert_eq!(peer.read(&mut [0]).await.unwrap(), 0);
        }
    }

    #[tokio::test]
    async fn recovery_binding_requires_advertisement_and_canonical_response() {
        for (advertised, binding) in [
            (false, "".to_owned()),
            (true, "0".repeat(31)),
            (true, "0123456789ab4def8123456789abcdeF".to_owned()),
            (true, "0123456789ab4def7123456789abcdef".to_owned()),
            (true, "a".repeat(2048)),
        ] {
            let scope = reviewed_scope();
            let expected = scope.clone();
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                let operations = advertised
                    .then(|| rpc::RECOVERY_BINDING_OPERATION.to_owned())
                    .into_iter()
                    .collect();
                reviewed_open(&mut peer, &expected, operations).await;
                let call = request(&mut peer).await;
                if advertised {
                    assert!(matches!(call.operation, Operation::RecoveryBinding {}));
                    let payload = serde_json::json!({
                        "id": call.id,
                        "result": {"type": "recovery_binding", "binding": binding},
                    });
                    write_frame(
                        &mut peer,
                        rpc::RESPONSE,
                        &serde_json::to_vec(&payload).unwrap(),
                    )
                    .await
                    .unwrap();
                } else {
                    assert!(matches!(call.operation, Operation::Ping {}));
                    reply(&mut peer, call.id, Reply::Pong).await;
                }
            });
            let (mut client, _) = Client::open_host_reviewed(
                stream,
                &scope.host,
                &scope.installation,
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .unwrap();
            if advertised {
                assert!(matches!(
                    client.recovery_binding().await,
                    Err(Error::Protocol)
                ));
                assert!(!client.available());
            } else {
                assert_eq!(client.recovery_binding().await.unwrap(), None);
                client.ping().await.unwrap();
            }
            server.await.unwrap();
        }
    }

    #[cfg(feature = "host-routing")]
    #[tokio::test]
    async fn recovery_binding_account_cutover_fences_request_and_reply() {
        use std::sync::atomic::{AtomicBool, Ordering};
        for before_request in [true, false] {
            let scope = reviewed_scope();
            let expected = scope.clone();
            let active = Arc::new(AtomicBool::new(true));
            let server_active = active.clone();
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                reviewed_open(
                    &mut peer,
                    &expected,
                    vec![rpc::RECOVERY_BINDING_OPERATION.into()],
                )
                .await;
                if !before_request {
                    let call = request(&mut peer).await;
                    assert!(matches!(call.operation, Operation::RecoveryBinding {}));
                    server_active.store(false, Ordering::Release);
                    reply(
                        &mut peer,
                        call.id,
                        Reply::RecoveryBinding {
                            binding: rpc::RecoveryBinding::new(),
                        },
                    )
                    .await;
                }
                assert!(crate::wire::read_frame(&mut peer).await.is_err());
            });
            let current = active.clone();
            let guard = crate::host_client::ordinary::OrdinaryAccountGuard::new(
                CancellationToken::new(),
                Arc::new(move || {
                    if current.load(Ordering::Acquire) {
                        Ok(())
                    } else {
                        Err(festerm_host_protocol::ContractError::Stale)
                    }
                }),
            );
            let (mut client, _) = Client::open_host_guarded_reviewed(
                stream,
                &scope.host,
                &scope.installation,
                Some(&scope),
                guard,
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .unwrap();
            if before_request {
                active.store(false, Ordering::Release);
            }
            assert!(matches!(
                client.recovery_binding().await,
                Err(Error::Cancelled)
            ));
            assert!(!client.available());
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn allowed_locations_v4_opening_refuses_off_and_missing_mandatory_operations() {
        for case in 0..5 {
            let scope = reviewed_scope();
            let expected = scope.clone();
            let (stream, mut peer) = tokio::io::duplex(8192);
            let mut server = tokio::spawn(async move {
                let filesystem = if case == 0 { None } else { Some(limits()) };
                write_frame(
                    &mut peer,
                    rpc::HOST_DESCRIPTION,
                    &serde_json::to_vec(&rpc::HostDescription {
                        version: rpc::HOST_LOCATIONS_VERSION,
                        scope: expected,
                        filesystem,
                    })
                    .unwrap(),
                )
                .await
                .unwrap();
                if case != 0 {
                    let (kind, bytes) = crate::wire::read_frame(&mut peer).await.unwrap();
                    assert_eq!(kind, rpc::OPEN);
                    let open: rpc::HostOpen = serde_json::from_slice(&bytes).unwrap();
                    assert_eq!(open.version, rpc::HOST_LOCATIONS_VERSION);
                    let operations = match case {
                        1 => vec!["start_directory".into()],
                        2 => vec!["locations".into()],
                        3 => vec!["locations".into(), "start_directory".into()],
                        _ => vec![
                            "locations".into(),
                            "start_directory".into(),
                            rpc::READ_LINKS_OPERATION.into(),
                            rpc::READ_LINKS_OPERATION.into(),
                        ],
                    };
                    reply(
                        &mut peer,
                        0,
                        Reply::ReadyV3 {
                            capabilities: rpc::OperationCapabilities {
                                version: rpc::HOST_REVIEWED_VERSION,
                                write: limits().write,
                                operations,
                                chunk_limit: rpc::CHUNK_LIMIT,
                                page_limit: rpc::PAGE_LIMIT,
                                handle_limit: rpc::HANDLE_LIMIT,
                            },
                        },
                    )
                    .await;
                }
                assert!(
                    crate::wire::read_frame(&mut peer).await.is_err(),
                    "no initial chooser/metadata request after malformed opening"
                );
            });
            let result = Client::open_host_reviewed(
                stream,
                &scope.host,
                &scope.installation,
                CancellationToken::new(),
            )
            .await;
            if case == 3 {
                let (mut client, _) = result.unwrap().unwrap();
                client.cancel();
            } else {
                assert!(matches!(result, Err(Error::Protocol)));
            }
            match tokio::time::timeout(std::time::Duration::from_secs(3), &mut server).await {
                Ok(result) => result.unwrap(),
                Err(error) => {
                    server.abort();
                    let _ = server.await;
                    panic!("owned peer did not drain: {error}");
                }
            }
        }
    }

    async fn readable_peer_open(peer: &mut DuplexStream, scope: &rpc::HostScope, links: bool) {
        let mut operations = vec!["locations".into(), "start_directory".into()];
        if links {
            operations.push(rpc::READ_LINKS_OPERATION.into());
        }
        reviewed_host_open(peer, scope, rpc::HOST_LOCATIONS_VERSION, operations).await;
    }
    fn readable_directory_reply(handle: u32, read_only: bool) -> Reply {
        Reply::ReadableDirectory {
            handle,
            metadata: rpc::Metadata {
                kind: rpc::Kind::Directory,
                size: "0".into(),
                modified_ms: None,
            },
            read_only,
        }
    }
    fn readable_file_info() -> rpc::Metadata {
        rpc::Metadata {
            kind: rpc::Kind::File,
            size: "1".into(),
            modified_ms: None,
        }
    }

    #[tokio::test]
    async fn readable_links_negotiate_per_connection_and_keep_reads_separate_from_expected_proof() {
        const PATH: &str = "/01234567890123456789012345678901/alias";
        for links in [false, true] {
            let scope = reviewed_scope();
            let expected = scope.clone();
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                readable_peer_open(&mut peer, &expected, links).await;

                let stat = request(&mut peer).await;
                let metadata = readable_file_info();
                let result = if links {
                    assert!(
                        matches!(stat.operation, Operation::StatReadable { path } if path == PATH)
                    );
                    Reply::ReadableStat {
                        metadata,
                        read_only: true,
                    }
                } else {
                    assert!(matches!(stat.operation, Operation::Stat { path } if path == PATH));
                    Reply::Stat { metadata }
                };
                reply(&mut peer, stat.id, result).await;

                let strict = request(&mut peer).await;
                assert!(
                    matches!(strict.operation, Operation::OpenDirectory { path } if path == PATH)
                );
                reply(&mut peer, strict.id, Reply::Directory { handle: 1 }).await;
                let opened = request(&mut peer).await;
                let result = if links {
                    assert!(
                        matches!(opened.operation, Operation::OpenReadableDirectory { path } if path == PATH)
                    );
                    readable_directory_reply(2, true)
                } else {
                    assert!(
                        matches!(opened.operation, Operation::OpenDirectory { path } if path == PATH)
                    );
                    Reply::Directory { handle: 2 }
                };
                reply(&mut peer, opened.id, result).await;

                for handle in [2, 1] {
                    let page = request(&mut peer).await;
                    assert!(
                        matches!(page.operation, Operation::ReadDirectory { handle: got, limit: 1 } if got == handle)
                    );
                    let result = if links && handle == 2 {
                        Reply::ReadableEntries {
                            entries: vec![rpc::ReadableEntry {
                                name: "child".into(),
                                kind: rpc::Kind::File,
                                read_only: true,
                            }],
                            done: true,
                            skipped: 0,
                        }
                    } else {
                        Reply::Entries {
                            entries: vec![rpc::Entry {
                                name: "child".into(),
                                kind: rpc::Kind::File,
                            }],
                            done: true,
                            skipped: 0,
                        }
                    };
                    reply(&mut peer, page.id, result).await;
                }

                let file = request(&mut peer).await;
                if links {
                    assert!(
                        matches!(file.operation, Operation::OpenReadableFile { path } if path == PATH)
                    );
                } else {
                    assert!(matches!(file.operation, Operation::OpenRead { path } if path == PATH));
                }
                reply(
                    &mut peer,
                    file.id,
                    Reply::File {
                        handle: 3,
                        metadata: readable_file_info(),
                    },
                )
                .await;
                let strict = request(&mut peer).await;
                assert!(matches!(strict.operation, Operation::OpenRead { path } if path == PATH));
                reply(
                    &mut peer,
                    strict.id,
                    Reply::File {
                        handle: 4,
                        metadata: readable_file_info(),
                    },
                )
                .await;
                let upload = request(&mut peer).await;
                assert!(
                    matches!(upload.operation, Operation::BeginUpload { path, expected: Some(4), .. } if path == PATH)
                );
                reply(&mut peer, upload.id, Reply::Upload { handle: 5 }).await;

                let opened = request(&mut peer).await;
                if links {
                    assert!(
                        matches!(opened.operation, Operation::OpenReadableFile { path } if path == PATH)
                    );
                } else {
                    assert!(
                        matches!(opened.operation, Operation::OpenRead { path } if path == PATH)
                    );
                }
                reply(
                    &mut peer,
                    opened.id,
                    Reply::File {
                        handle: 6,
                        metadata: readable_file_info(),
                    },
                )
                .await;
                let read = request(&mut peer).await;
                assert!(
                    matches!(read.operation, Operation::Read { handle: 6, offset, .. } if offset == "0")
                );
                reply(
                    &mut peer,
                    read.id,
                    Reply::Read {
                        offset: "0".into(),
                        length: 1,
                        eof: true,
                    },
                )
                .await;
                let mut data = read.id.to_be_bytes().to_vec();
                data.push(b'a');
                write_frame(&mut peer, rpc::DATA, &data).await.unwrap();
                let close = request(&mut peer).await;
                assert!(matches!(close.operation, Operation::Close { handle: 6 }));
                reply(&mut peer, close.id, Reply::Closed).await;
                assert_eq!(peer.read(&mut [0]).await.unwrap(), 0);
            });
            let (mut client, _) = Client::open_host_reviewed(
                stream,
                &scope.host,
                &scope.installation,
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .unwrap();
            assert_eq!(client.read_links_advertised(), links);
            assert_eq!(
                client.stat_readable_path(PATH).await.unwrap().read_only,
                links
            );
            let strict = client.open_directory(PATH).await.unwrap();
            let readable = client.open_readable_directory(PATH).await.unwrap();
            assert!(client.directory_metadata(&strict).unwrap().is_none());
            assert_eq!(
                client
                    .directory_metadata(&readable)
                    .unwrap()
                    .map(|info| info.read_only),
                links.then_some(true)
            );
            assert_eq!(
                client.read_directory(&readable, 1).await.unwrap().entries[0].read_only,
                links
            );
            assert!(!client.read_directory(&strict, 1).await.unwrap().entries[0].read_only);
            let (readable, _) = client.open_readable_file(PATH).await.unwrap();
            assert!(matches!(
                client.directory_metadata(&readable),
                Err(Error::Invalid)
            ));
            if links {
                assert!(matches!(
                    client.begin_upload(PATH, 1, Some(&readable)).await,
                    Err(Error::Invalid)
                ));
            }
            let (strict, _) = client.open_read(PATH).await.unwrap();
            client.begin_upload(PATH, 1, Some(&strict)).await.unwrap();
            let mut downloaded = Vec::new();
            assert_eq!(
                client
                    .download_readable_path(PATH, &mut downloaded)
                    .await
                    .unwrap(),
                1
            );
            assert_eq!(downloaded, b"a");
            client.cancel();
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn readable_links_reject_a_page_that_disagrees_with_its_opened_directory() {
        for (opened_readable, tagged_page) in [(true, false), (false, true), (true, true)] {
            let scope = reviewed_scope();
            let expected = scope.clone();
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                readable_peer_open(&mut peer, &expected, true).await;
                let open = request(&mut peer).await;
                let opened = if opened_readable {
                    readable_directory_reply(1, true)
                } else {
                    Reply::Directory { handle: 1 }
                };
                reply(&mut peer, open.id, opened).await;
                let page = request(&mut peer).await;
                let result = if tagged_page {
                    Reply::ReadableEntries {
                        entries: vec![rpc::ReadableEntry {
                            name: "child".into(),
                            kind: rpc::Kind::Directory,
                            read_only: false,
                        }],
                        done: true,
                        skipped: 0,
                    }
                } else {
                    Reply::Entries {
                        entries: Vec::new(),
                        done: true,
                        skipped: 0,
                    }
                };
                reply(&mut peer, page.id, result).await;
                assert_eq!(peer.read(&mut [0]).await.unwrap(), 0);
            });
            let (mut client, _) = Client::open_host_reviewed(
                stream,
                &scope.host,
                &scope.installation,
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .unwrap();
            let directory = if opened_readable {
                client.open_readable_directory("/alias").await.unwrap()
            } else {
                client.open_directory("/alias").await.unwrap()
            };
            assert!(matches!(
                client.read_directory(&directory, 1).await,
                Err(Error::Protocol)
            ));
            assert!(!client.available());
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn readable_links_do_not_retry_a_denied_readable_path_as_strict() {
        let scope = reviewed_scope();
        let expected = scope.clone();
        let (stream, mut peer) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            readable_peer_open(&mut peer, &expected, true).await;
            let call = request(&mut peer).await;
            assert!(
                matches!(call.operation, Operation::OpenReadableFile { path } if path == "/alias")
            );
            let refusal = rpc::Response {
                id: call.id,
                result: None,
                error: Some(rpc::ErrorCode::Denied),
                recovery_path: None,
            };
            write_frame(&mut peer, rpc::RESPONSE, &json(&refusal).unwrap())
                .await
                .unwrap();
            let call = request(&mut peer).await;
            assert!(matches!(call.operation, Operation::Ping {}));
            reply(&mut peer, call.id, Reply::Pong).await;
        });
        let (mut client, _) = Client::open_host_reviewed(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(matches!(
            client.open_readable_file("/alias").await,
            Err(Error::Remote {
                code: rpc::ErrorCode::Denied,
                ..
            })
        ));
        client.ping().await.unwrap();
        server.await.unwrap();
    }

    #[tokio::test]
    async fn reviewed_client_unknown_optional_operations_grant_nothing_and_preserve_ping() {
        let scope = reviewed_scope();
        let expected = scope.clone();
        let (stream, mut peer) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            reviewed_open(&mut peer, &expected, vec!["future_optional".into()]).await;
            let call = request(&mut peer).await;
            assert!(matches!(call.operation, Operation::Ping {}));
            reply(&mut peer, call.id, Reply::Pong).await;
            let mut eof = [0];
            assert_eq!(peer.read(&mut eof).await.unwrap(), 0);
        });
        let (mut client, _) = Client::open_host_reviewed(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(!client.delete_advertised());
        assert!(client.display_root().await.unwrap().is_none());
        assert_eq!(client.start_directory().await.unwrap(), "/");
        assert!(matches!(
            client.review_entry("/file").await,
            Err(Error::Invalid)
        ));
        client.ping().await.unwrap();
        client.cancel();
        tokio::time::timeout(std::time::Duration::from_secs(3), server)
            .await
            .unwrap()
            .unwrap();
    }
    #[tokio::test]
    async fn reviewed_client_start_directory_is_optional_bounded_and_current() {
        for path in ["/child", "/../escape"] {
            let scope = reviewed_scope();
            let expected = scope.clone();
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                reviewed_open(&mut peer, &expected, vec!["start_directory".into()]).await;
                let call = request(&mut peer).await;
                assert!(matches!(call.operation, Operation::StartDirectory {}));
                let raw = serde_json::json!({"id":call.id, "result":{"type":"start_directory", "path":path}});
                write_frame(&mut peer, rpc::RESPONSE, &serde_json::to_vec(&raw).unwrap())
                    .await
                    .unwrap();
            });
            let (mut client, _) = Client::open_host_reviewed(
                stream,
                &scope.host,
                &scope.installation,
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .unwrap();
            let result = client.start_directory().await;
            if path == "/child" {
                assert_eq!(result.unwrap(), path);
            } else {
                assert!(result.is_err());
            }
            client.cancel();
            assert!(client.start_directory().await.is_err());
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn reviewed_client_queries_display_root_only_after_advertised_open() {
        let scope = reviewed_scope();
        let expected = scope.clone();
        let (stream, mut peer) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            reviewed_open(&mut peer, &expected, vec!["display_root".into()]).await;
            let call = request(&mut peer).await;
            assert!(matches!(call.operation, Operation::DisplayRoot {}));
            reply(
                &mut peer,
                call.id,
                Reply::DisplayRoot {
                    root: "C:\\Users\\example".to_owned().try_into().unwrap(),
                },
            )
            .await;
        });
        let (mut client, _) = Client::open_host_reviewed(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(
            client.display_root().await.unwrap().unwrap().as_str(),
            "C:\\Users\\example"
        );
        server.await.unwrap();
    }

    #[tokio::test]
    async fn reviewed_client_refuses_duplicate_known_and_unbounded_capabilities_before_operations()
    {
        for operations in [
            vec!["delete".into(), "delete".into()],
            vec![rpc::READ_PREFIX_DIGEST_OPERATION.into(); 2],
            vec![
                "locations".into(),
                "start_directory".into(),
                rpc::READ_LINKS_OPERATION.into(),
            ],
            vec!["optional".into(); rpc::OPERATION_LIMIT + 1],
            vec!["x".repeat(rpc::OPERATION_NAME_LIMIT + 1)],
            vec!["bad\nname".into()],
        ] {
            let scope = reviewed_scope();
            let expected = scope.clone();
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                reviewed_open(&mut peer, &expected, operations).await;
                let mut eof = [0];
                assert_eq!(peer.read(&mut eof).await.unwrap(), 0);
            });
            assert!(matches!(
                Client::open_host_reviewed(
                    stream,
                    &scope.host,
                    &scope.installation,
                    CancellationToken::new()
                )
                .await,
                Err(Error::Protocol)
            ));
            tokio::time::timeout(std::time::Duration::from_secs(3), server)
                .await
                .unwrap()
                .unwrap();
        }
    }
    #[tokio::test]
    async fn reviewed_client_delete_lost_result_is_terminal_without_replay() {
        let scope = reviewed_scope();
        let expected = scope.clone();
        let (stream, mut peer) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            reviewed_open(
                &mut peer,
                &expected,
                vec!["future_optional".into(), "delete".into()],
            )
            .await;
            let call = request(&mut peer).await;
            assert!(matches!(
                call.operation,
                Operation::ReviewEntry {
                    purpose: rpc::ReviewPurpose::Delete,
                    ..
                }
            ));
            reply(
                &mut peer,
                call.id,
                Reply::EntryReview {
                    handle: 1,
                    metadata: rpc::Metadata {
                        kind: rpc::Kind::File,
                        size: "3".into(),
                        modified_ms: None,
                    },
                },
            )
            .await;
            let call = request(&mut peer).await;
            assert!(matches!(call.operation, Operation::Delete { review: 1 }));
            // The actual request was delivered; its reply is not observed.
        });
        let (mut client, _) = Client::open_host_reviewed(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        let (review, _) = client.review_entry("/file").await.unwrap();
        assert!(matches!(
            client.delete_reviewed(&review).await,
            Err(Error::UncertainDelete(_))
        ));
        assert!(!client.available());
        assert!(client.delete_reviewed(&review).await.is_err());
        tokio::time::timeout(std::time::Duration::from_secs(3), server)
            .await
            .unwrap()
            .unwrap();
    }
    fn native_reviewed_service(
        mode: u16,
        suppress_deleted_reply: bool,
    ) -> (
        std::path::PathBuf,
        DuplexStream,
        tokio::task::JoinHandle<io::Result<()>>,
        rpc::HostScope,
    ) {
        let root = crate::test_support::private_directory("festerm-reviewed-native-wire");
        std::fs::write(root.join("file"), b"owned source").unwrap();
        let filesystem = crate::filesystem::Filesystem::open(&rpc::Policy {
            start_in: None,
            locations: None,
            root: root.clone(),
            write: true,
            delete: true,
        })
        .unwrap();
        let scope = reviewed_scope();
        let expected = scope.clone();
        let observed = root.clone();
        let (stream, mut peer) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            write_frame(
                &mut peer,
                rpc::HOST_DESCRIPTION,
                &json(&rpc::HostDescription {
                    version: rpc::HOST_VERSION,
                    scope: expected.clone(),
                    filesystem: Some(filesystem.capabilities()),
                })
                .unwrap(),
            )
            .await?;
            let (kind, bytes) = crate::wire::read_frame(&mut peer).await?;
            assert_eq!(kind, rpc::OPEN);
            let open: rpc::HostOpen = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(open.version, mode);
            assert_eq!(open.scope, expected);
            let admission: crate::filesystem::Admission = Arc::new(move |stage| {
                if suppress_deleted_reply
                    && stage == crate::filesystem::AdmissionStage::Disclosure
                    && !observed.join("file").exists()
                {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
                Ok(())
            });
            if mode == rpc::HOST_REVIEWED_VERSION {
                crate::filesystem::serve_authorized_reviewed(
                    peer,
                    filesystem,
                    admission,
                    CancellationToken::new(),
                )
                .await
            } else {
                crate::filesystem::serve_authorized(
                    peer,
                    filesystem,
                    admission,
                    CancellationToken::new(),
                )
                .await
            }
        });
        (root, stream, server, scope)
    }

    #[tokio::test]
    async fn reviewed_native_wire_open2_cannot_review_or_delete_even_with_protected_grant() {
        let (root, stream, server, scope) = native_reviewed_service(rpc::HOST_VERSION, false);
        let (mut client, _) = Client::open_host(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(client.capabilities().version, 1);
        assert!(!client.delete_advertised());
        for operation in [
            Operation::ReviewEntry {
                path: "/file".into(),
                purpose: rpc::ReviewPurpose::Delete,
            },
            Operation::Delete { review: 1 },
        ] {
            assert!(matches!(
                client.exchange(operation, None).await,
                Err(Error::Remote {
                    code: rpc::ErrorCode::Denied,
                    ..
                })
            ));
        }
        client.ping().await.unwrap();
        assert_eq!(std::fs::read(root.join("file")).unwrap(), b"owned source");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
        client.cancel();
        stopped(server).await;
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn reviewed_native_wire_delete_commits_once_and_suppressed_reply_stays_unknown() {
        for suppress_reply in [false, true] {
            let (root, stream, server, scope) =
                native_reviewed_service(rpc::HOST_REVIEWED_VERSION, suppress_reply);
            let (mut client, _) = Client::open_host_reviewed(
                stream,
                &scope.host,
                &scope.installation,
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .unwrap();
            assert!(client.delete_advertised());
            let (review, metadata) = client.review_entry("/file").await.unwrap();
            assert_eq!(metadata.size, "12");
            let result = client.delete_reviewed(&review).await;
            if suppress_reply {
                assert!(matches!(result, Err(Error::UncertainDelete(_))));
                assert!(!client.available());
            } else {
                result.unwrap();
                client.ping().await.unwrap();
            }
            assert!(!root.join("file").exists());
            assert!(client.delete_reviewed(&review).await.is_err());
            assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
            client.cancel();
            stopped(server).await;
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}
