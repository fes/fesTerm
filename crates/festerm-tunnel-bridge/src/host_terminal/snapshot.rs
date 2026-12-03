//! HOST-only compact recovery. No legacy/native/control protocol limit changes.
use super::{Error, Frame, HOST_DECLARED_HISTORY_LIMIT, HOST_SNAPSHOT_LIMIT, SNAPSHOT};
use festerm_core::{Terminal, TerminalSemantics};
use festerm_host_protocol::{SnapshotPermit, SnapshotRecoveryProfile};
#[cfg(any(test, feature = "relay"))]
use flate2::Compression;
use flate2::{Decompress, FlushDecompress, Status};
#[cfg(any(test, feature = "relay"))]
use std::io::Write;
use std::{
    io::{self, Read},
    sync::Arc,
    time::Instant,
};
const HEADER: usize = 6;
const CHUNK: usize = 16 * 1024;
const WIRE_CAP: usize = HOST_SNAPSHOT_LIMIT;
const RAW_CAP: usize = 32 * 1024 * 1024;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Failure {
    Header,
    Size,
    Allocation,
    #[cfg(any(test, feature = "relay"))]
    Encode,
    Stream,
    Length,
    Trailing,
    NoProgress,
    Cancelled,
    Deadline,
    Model,
}
impl Failure {
    pub(super) fn client_error(self) -> Error {
        match self {
            Self::Cancelled => Error::Cancelled,
            Self::Deadline => Error::Deadline,
            _ => {
                io::Error::new(io::ErrorKind::InvalidData, "invalid HOST recovery snapshot").into()
            }
        }
    }
    #[cfg(feature = "relay")]
    pub(super) fn sender_error(self) -> Error {
        match self {
            Self::Cancelled | Self::Deadline => self.client_error(),
            _ => Error::Refused(festerm_host_protocol::Refusal::Incompatible),
        }
    }
}
#[derive(Clone, Copy)]
struct Limits {
    wire: usize,
    raw: usize,
}
const LIMITS: Limits = Limits {
    wire: WIRE_CAP,
    raw: RAW_CAP,
};
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Inflate,
    Preflight,
    Model,
    Validation,
    Restore,
}
pub(super) struct Guard<'a> {
    deadline: Instant,
    cancelled: &'a (dyn Fn() -> bool + Sync),
    #[cfg(test)]
    observer: Option<&'a (dyn Fn(Phase) + Sync)>,
}
impl<'a> Guard<'a> {
    pub(super) fn new(deadline: Instant, cancelled: &'a (dyn Fn() -> bool + Sync)) -> Self {
        Self {
            deadline,
            cancelled,
            #[cfg(test)]
            observer: None,
        }
    }
    fn phase(&self, phase: Phase) -> Result<(), Failure> {
        #[cfg(test)]
        if let Some(observer) = self.observer {
            observer(phase);
        }
        #[cfg(not(test))]
        let _ = phase;
        self.check()
    }
    fn check(&self) -> Result<(), Failure> {
        if (self.cancelled)() {
            return Err(Failure::Cancelled);
        }
        if Instant::now() >= self.deadline {
            return Err(Failure::Deadline);
        }
        Ok(())
    }
    fn io(&self) -> io::Result<()> {
        self.check()
            .map_err(|_| io::Error::other("HOST recovery interrupted"))
    }
    #[cfg(any(test, feature = "relay"))]
    fn encoding_error(&self) -> Failure {
        self.check().err().unwrap_or(Failure::Encode)
    }
}
#[cfg(any(test, feature = "relay"))]
struct BoundedOutput<'a> {
    bytes: Vec<u8>,
    limit: usize,
    guard: &'a Guard<'a>,
}
#[cfg(any(test, feature = "relay"))]
impl Write for BoundedOutput<'_> {
    fn write(&mut self, input: &[u8]) -> std::io::Result<usize> {
        self.guard.io()?;
        if self
            .bytes
            .len()
            .checked_add(input.len())
            .is_none_or(|n| n > self.limit)
        {
            return Err(std::io::Error::other("compact output budget"));
        }
        let needed = self.bytes.len() + input.len();
        if needed > self.bytes.capacity() {
            let capacity = needed
                .checked_next_power_of_two()
                .unwrap_or(self.limit)
                .min(self.limit);
            self.bytes
                .try_reserve_exact(capacity - self.bytes.len())
                .map_err(io::Error::other)?;
        }
        self.bytes.extend_from_slice(input);
        Ok(input.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.guard.io()
    }
}
#[cfg(any(test, feature = "relay"))]
struct Counted<'a, W> {
    inner: W,
    bytes: usize,
    maximum: usize,
    guard: &'a Guard<'a>,
}
#[cfg(any(test, feature = "relay"))]
impl<W: Write> Write for Counted<'_, W> {
    fn write(&mut self, input: &[u8]) -> std::io::Result<usize> {
        let next = self
            .bytes
            .checked_add(input.len())
            .filter(|n| *n <= self.maximum)
            .ok_or_else(|| std::io::Error::other("compact decoded budget"))?;
        for chunk in input.chunks(CHUNK) {
            self.guard.io()?;
            self.inner.write_all(chunk)?;
        }
        self.bytes = next;
        Ok(input.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.guard.io()?;
        self.inner.flush()
    }
}

#[cfg(any(test, feature = "relay"))]
fn encode_with(
    write_raw: impl Fn(&mut dyn Write) -> std::io::Result<()>,
    limits: Limits,
    guard: &Guard,
    count: usize,
) -> Result<Vec<u8>, Failure> {
    guard.check()?;
    if limits.wire < HEADER || limits.wire > WIRE_CAP || limits.raw > RAW_CAP {
        return Err(Failure::Size);
    }
    let raw_len = u32::try_from(count).map_err(|_| Failure::Size)?;
    if raw_len == 0 || count > limits.raw {
        return Err(Failure::Size);
    }
    let mut header = vec![0xff, 1];
    header.extend_from_slice(&raw_len.to_le_bytes());
    let output = BoundedOutput {
        bytes: header,
        limit: limits.wire,
        guard,
    };
    let mut encoder = Counted {
        inner: flate2::write::ZlibEncoder::new(output, Compression::fast()),
        bytes: 0,
        maximum: limits.raw,
        guard,
    };
    write_raw(&mut encoder).map_err(|_| guard.encoding_error())?;
    if encoder.bytes != count {
        return Err(Failure::Length);
    }
    guard.check()?;
    // Finish/checksum writes use the same bounded writer, before any wire write.
    let output = encoder.inner.finish().map_err(|_| guard.encoding_error())?;
    guard.check()?;
    Ok(output.bytes)
}

fn decode_raw(frame: &[u8], limits: Limits, guard: &Guard) -> Result<Vec<u8>, Failure> {
    guard.check()?;
    if limits.wire > WIRE_CAP || limits.raw > RAW_CAP || frame.len() > limits.wire {
        return Err(Failure::Size);
    }
    if frame.len() < HEADER || frame[..2] != [0xff, 1] {
        return Err(Failure::Header);
    }
    let declared =
        u32::from_le_bytes(frame[2..HEADER].try_into().map_err(|_| Failure::Header)?) as usize;
    if declared == 0 || declared > limits.raw {
        return Err(Failure::Size);
    }
    let input = &frame[HEADER..];
    let mut output = Vec::new();
    output
        .try_reserve_exact(declared)
        .map_err(|_| Failure::Allocation)?;
    while output.len() < declared {
        guard.check()?;
        output.resize(output.len().saturating_add(CHUNK).min(declared), 0);
    }
    let mut decoder = Decompress::new(true);
    let (mut consumed, mut written) = (0usize, 0usize);
    let mut probe = [0u8; 1];
    loop {
        guard.check()?;
        let input_end = consumed.saturating_add(CHUNK).min(input.len());
        let available = if written < declared {
            let end = written.saturating_add(CHUNK).min(declared);
            &mut output[written..end]
        } else {
            &mut probe[..]
        };
        let (before_in, before_out) = (decoder.total_in(), decoder.total_out());
        let status = decoder
            .decompress(
                &input[consumed..input_end],
                available,
                FlushDecompress::None,
            )
            .map_err(|_| Failure::Stream)?;
        let read = usize::try_from(decoder.total_in() - before_in).map_err(|_| Failure::Size)?;
        let made = usize::try_from(decoder.total_out() - before_out).map_err(|_| Failure::Size)?;
        if read > input_end - consumed || made > available.len() {
            return Err(Failure::Stream);
        }
        consumed = consumed.checked_add(read).ok_or(Failure::Size)?;
        written = written.checked_add(made).ok_or(Failure::Size)?;
        // A single extra output byte is sufficient proof of a length/bomb failure.
        // It is never appended and never triggers raw_len+1 Vec growth.
        if written > declared {
            return Err(Failure::Length);
        }
        guard.check()?;
        if status == Status::StreamEnd {
            if written != declared {
                return Err(Failure::Length);
            }
            if consumed != input.len() {
                return Err(Failure::Trailing);
            }
            return Ok(output); // decoder scratch drops before model allocation
        }
        if read == 0 && made == 0 {
            return Err(Failure::NoProgress);
        }
    }
}

fn valid(source: &Terminal, columns: usize) -> Result<(), Failure> {
    source
        .validate_recovery_snapshot()
        .map_err(|_| Failure::Model)?;
    if source.dimensions().columns() > columns
        || source.dimensions().rows() > 128
        || source.scrollback_stats().charged_bytes() > 8 * 1024 * 1024
        || source.scrollback_stats().limit_bytes() > HOST_DECLARED_HISTORY_LIMIT
        || !source.queued_input().is_empty()
        || !source.queued_replies().is_empty()
    {
        return Err(Failure::Model);
    }
    Ok(())
}

#[cfg(any(test, feature = "relay"))]
pub(super) fn encode(
    source: &Terminal,
    profile: SnapshotRecoveryProfile,
    guard: &Guard<'_>,
) -> Result<Vec<u8>, Failure> {
    guard.check()?;
    if profile == SnapshotRecoveryProfile::Legacy8 {
        let bytes = crate::protocol::encode_snapshot_bounded(source, WIRE_CAP)
            .map_err(|_| guard.encoding_error())?;
        guard.check()?;
        return Ok(bytes);
    }
    valid(source, 512)?;
    guard.check()?;
    let write_raw = |writer: &mut dyn Write| -> io::Result<()> {
        writer.write_all(&[source.semantics().wire_id()])?;
        serde_json::to_writer(writer, source).map_err(io::Error::other)
    };
    let mut count = Counted {
        inner: io::sink(),
        bytes: 0,
        maximum: RAW_CAP,
        guard,
    };
    write_raw(&mut count).map_err(|_| guard.encoding_error())?;
    guard.check()?;
    if count.bytes <= WIRE_CAP {
        // Representation compatibility is independent of this local resource
        // profile. Keep legacy bytes when they fit; only SIZE selects FF.
        let output = BoundedOutput {
            bytes: Vec::new(),
            limit: WIRE_CAP,
            guard,
        };
        let mut output = Counted {
            inner: output,
            bytes: 0,
            maximum: count.bytes,
            guard,
        };
        write_raw(&mut output).map_err(|_| guard.encoding_error())?;
        if output.bytes != count.bytes {
            return Err(Failure::Length);
        }
        guard.check()?;
        return Ok(output.inner.bytes);
    }
    encode_with(write_raw, LIMITS, guard, count.bytes)
}

struct CheckedInput<'a, 'g> {
    input: &'a [u8],
    until_check: usize,
    guard: &'a Guard<'g>,
}
impl Read for CheckedInput<'_, '_> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if self.until_check == 0 {
            self.guard.io()?;
            self.until_check = CHUNK;
        }
        let n = output.len().min(self.input.len()).min(self.until_check);
        output[..n].copy_from_slice(&self.input[..n]);
        self.input = &self.input[n..];
        self.until_check -= n;
        Ok(n)
    }
}
fn model(raw: &[u8], columns: usize, guard: &Guard<'_>) -> Result<Terminal, Failure> {
    guard.phase(Phase::Preflight)?;
    let (&id, json) = raw.split_first().ok_or(Failure::Header)?;
    let semantics = TerminalSemantics::from_wire_id(id).ok_or(Failure::Header)?;
    let input = || CheckedInput {
        input: json,
        until_check: 0,
        guard,
    };
    // Entire first deserializer and its scratch drops before one model exists.
    {
        let mut decoder = serde_json::Deserializer::from_reader(input());
        festerm_core::preflight_recovery_snapshot_allocations(
            &mut decoder,
            festerm_core::RecoveryAllocationLimits::host_compact(),
        )
        .map_err(|_| guard.check().err().unwrap_or(Failure::Model))?;
        decoder
            .end()
            .map_err(|_| guard.check().err().unwrap_or(Failure::Model))?;
    }
    guard.check()?;
    guard.phase(Phase::Model)?;
    let mut terminal: Terminal = serde_json::from_reader(input())
        .map_err(|_| guard.check().err().unwrap_or(Failure::Model))?;
    guard.check()?;
    terminal.set_semantics(semantics);
    guard.phase(Phase::Validation)?;
    valid(&terminal, columns)?;
    guard.check()?;
    guard.phase(Phase::Restore)?;
    terminal.restore_recovery_snapshot_allocations();
    guard.check()?;
    Ok(terminal)
}
/// Frame remains the permit owner until inflate, scratch and all temporary
/// models unwind. Raw and frame bytes drop before returning PendingTerminal.
pub(super) fn decode_owned(
    mut frame: Frame,
    guard: &Guard<'_>,
) -> Result<(Terminal, Arc<SnapshotPermit>), Failure> {
    if frame.kind != SNAPSHOT {
        return Err(Failure::Header);
    }
    let permit = frame.snapshot.as_ref().ok_or(Failure::Header)?;
    guard.check()?;
    let terminal = if permit.recovery_profile() == SnapshotRecoveryProfile::Legacy8 {
        let terminal = crate::protocol::decode_snapshot_with_history_limit(
            &frame.bytes,
            HOST_DECLARED_HISTORY_LIMIT,
        )
        .map_err(|_| Failure::Model)?;
        guard.check()?;
        terminal
    } else if frame.bytes.first() == Some(&0xff) {
        guard.phase(Phase::Inflate)?;
        let raw = decode_raw(&frame.bytes, LIMITS, guard)?;
        model(&raw, 512, guard)?
    } else {
        if frame.bytes.len() > WIRE_CAP {
            return Err(Failure::Size);
        }
        model(&frame.bytes, 512, guard)?
    };
    let permit = frame.snapshot.take().ok_or(Failure::Header)?;
    Ok((terminal, permit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use festerm_core::Dimensions;
    use festerm_host_protocol::{Budgets, ContractError};
    use festerm_tunnel_client::host_control::ConnectionPermit;
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };
    fn guard() -> Guard<'static> {
        Guard::new(Instant::now() + Duration::from_secs(15), &|| false)
    }
    fn frame(bytes: Vec<u8>, permit: &ConnectionPermit) -> Frame {
        Frame {
            kind: SNAPSHOT,
            bytes,
            _terminal: None,
            snapshot: Some(Arc::new(permit.reserve_snapshot().unwrap())),
            _control: None,
        }
    }
    fn compact_source_384_styled_history() -> Terminal {
        let mut source =
            Terminal::with_scrollback_limit(Dimensions::new(384, 90).unwrap(), 512 * 1024).unwrap();
        for _ in 0..256 {
            source.ingest(b"retained compact history\r\n");
        }
        for alternate in [false, true] {
            if alternate {
                source.ingest(b"\x1b[?1049h");
            }
            source.ingest(b"\x1b[1;3;4;38;2;123;45;67;48;2;9;87;65m");
            for row in 1..=90 {
                source.ingest(format!("\x1b[{row};1H{}", "X".repeat(384)).as_bytes());
            }
        }
        source.recovery_clone()
    }

    #[test]
    fn host_compact_production_narrow_legacy_bytes_and_wide_profile_roundtrip() {
        let narrow = Terminal::new(Dimensions::new(80, 24).unwrap())
            .unwrap()
            .recovery_clone();
        assert_eq!(
            encode(&narrow, SnapshotRecoveryProfile::Compact32, &guard()).unwrap(),
            crate::protocol::encode_snapshot(&narrow).unwrap()
        );
        // A fitting legacy representation keeps its bytes while Compact32's
        // separate resource profile admits the recovered wider model.
        let sparse_wide = Terminal::new(Dimensions::new(384, 2).unwrap())
            .unwrap()
            .recovery_clone();
        let mut sparse_expected = vec![sparse_wide.semantics().wire_id()];
        sparse_expected.extend(serde_json::to_vec(&sparse_wide).unwrap());
        assert!(sparse_expected.len() <= WIRE_CAP);
        let sparse = encode(&sparse_wide, SnapshotRecoveryProfile::Compact32, &guard()).unwrap();
        assert_eq!(sparse, sparse_expected);
        assert!(crate::protocol::decode_snapshot(&sparse).is_err());
        assert!(encode(&sparse_wide, SnapshotRecoveryProfile::Legacy8, &guard()).is_err());
        let budgets = Budgets::with_recovery_profile(SnapshotRecoveryProfile::Compact32);
        let permit = ConnectionPermit::reserve(&budgets).unwrap();
        let (actual, slot) = decode_owned(frame(sparse.clone(), &permit), &guard()).unwrap();
        assert_eq!(actual, sparse_wide);
        drop(slot);
        let old_permit = ConnectionPermit::reserve(&Budgets::default()).unwrap();
        assert!(decode_owned(frame(sparse, &old_permit), &guard()).is_err());
        let source = compact_source_384_styled_history();
        assert!(encode(&source, SnapshotRecoveryProfile::Legacy8, &guard()).is_err());
        let bytes = encode(&source, SnapshotRecoveryProfile::Compact32, &guard()).unwrap();
        assert_eq!(&bytes[..2], &[0xff, 1]);
        assert!(bytes.len() <= WIRE_CAP && bytes.capacity() <= WIRE_CAP);
        assert!(crate::protocol::decode_snapshot(&bytes).is_err());
        let budgets = Budgets::with_recovery_profile(SnapshotRecoveryProfile::Compact32);
        let permit = ConnectionPermit::reserve(&budgets).unwrap();
        let (actual, slot) = decode_owned(frame(bytes, &permit), &guard()).unwrap();
        assert_eq!(source, actual);
        assert!(matches!(
            permit.reserve_snapshot(),
            Err(ContractError::Busy)
        ));
        drop(slot);
        assert!(permit.reserve_snapshot().is_ok());
    }
    #[test]
    fn host_compact_production_malformed_exact_stream_and_cancel_refuse() {
        let raw = b"checked raw bytes";
        let bytes = encode_with(|w| w.write_all(raw), LIMITS, &guard(), raw.len()).unwrap();
        assert_eq!(decode_raw(&bytes, LIMITS, &guard()).unwrap(), raw);
        let mut cases = Vec::new();
        for n in 0..HEADER {
            cases.push(bytes[..n].to_vec());
        }
        let mut v = bytes.clone();
        v[1] = 2;
        cases.push(v);
        let mut v = bytes.clone();
        v[2..6].copy_from_slice(&0u32.to_le_bytes());
        cases.push(v);
        let mut v = bytes.clone();
        v[2..6].copy_from_slice(&((RAW_CAP + 1) as u32).to_le_bytes());
        cases.push(v);
        let mut v = bytes.clone();
        *v.last_mut().unwrap() ^= 1;
        cases.push(v);
        cases.push(bytes[..bytes.len() - 1].to_vec());
        let mut v = bytes.clone();
        v.push(0);
        cases.push(v);
        let mut v = bytes.clone();
        v.extend_from_slice(&bytes[HEADER..]);
        cases.push(v);
        for n in [raw.len() - 1, raw.len() + 1] {
            let mut v = bytes.clone();
            v[2..6].copy_from_slice(&(n as u32).to_le_bytes());
            cases.push(v);
        }
        for v in cases {
            assert!(decode_raw(&v, LIMITS, &guard()).is_err());
        }
        let checks = AtomicUsize::new(0);
        let cancelled = || checks.fetch_add(1, Ordering::SeqCst) >= 1;
        assert_eq!(
            decode_raw(
                &bytes,
                LIMITS,
                &Guard::new(Instant::now() + Duration::from_secs(15), &cancelled)
            ),
            Err(Failure::Cancelled)
        );
        assert_eq!(
            decode_raw(&bytes, LIMITS, &Guard::new(Instant::now(), &|| false)),
            Err(Failure::Deadline)
        );
    }
    #[test]
    fn host_compact_production_phase_cancel_and_inflate_failure_release_only_after_unwind() {
        use std::sync::atomic::AtomicBool;
        let source = Terminal::new(Dimensions::new(32, 8).unwrap())
            .unwrap()
            .recovery_clone();
        let mut raw = vec![source.semantics().wire_id()];
        raw.extend(serde_json::to_vec(&source).unwrap());
        let bytes = encode_with(|w| w.write_all(&raw), LIMITS, &guard(), raw.len()).unwrap();
        for phase in [
            Phase::Inflate,
            Phase::Preflight,
            Phase::Model,
            Phase::Validation,
            Phase::Restore,
        ] {
            let budgets = Budgets::with_recovery_profile(SnapshotRecoveryProfile::Compact32);
            let permit = ConnectionPermit::reserve(&budgets).unwrap();
            let cancel = AtomicBool::new(false);
            let cancelled = || cancel.load(Ordering::Acquire);
            let observe = |current| {
                if current == phase {
                    cancel.store(true, Ordering::Release);
                }
            };
            let mut checked = Guard::new(Instant::now() + Duration::from_secs(15), &cancelled);
            checked.observer = Some(&observe);
            assert_eq!(
                decode_owned(frame(bytes.clone(), &permit), &checked).map(|_| ()),
                Err(Failure::Cancelled)
            );
            assert!(permit.reserve_snapshot().is_ok());
        }
        let budgets = Budgets::with_recovery_profile(SnapshotRecoveryProfile::Compact32);
        let permit = ConnectionPermit::reserve(&budgets).unwrap();
        let models = AtomicUsize::new(0);
        let observe = |phase| {
            if phase == Phase::Model {
                models.fetch_add(1, Ordering::SeqCst);
            }
        };
        let mut checked = guard();
        checked.observer = Some(&observe);
        let mut invalid = bytes;
        invalid.push(0);
        assert!(decode_owned(frame(invalid, &permit), &checked).is_err());
        assert_eq!(models.load(Ordering::SeqCst), 0);
        assert!(permit.reserve_snapshot().is_ok());
    }
    #[test]
    fn host_compact_production_incompressible_finish_and_count_errors_never_grow_wire_buffer() {
        let mut random = vec![0; 128 * 1024];
        let mut state = 42u64;
        for byte in &mut random {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = state as u8;
        }
        assert!(encode_with(
            |w| w.write_all(&random),
            Limits {
                wire: 1024,
                raw: random.len()
            },
            &guard(),
            random.len()
        )
        .is_err());
        assert_eq!(
            encode_with(|w| w.write_all(b"changed"), LIMITS, &guard(), 1),
            Err(Failure::Length)
        );
        let mut output = BoundedOutput {
            bytes: Vec::new(),
            limit: 1024,
            guard: &guard(),
        };
        output.write_all(&random[..1000]).unwrap();
        assert!(output.bytes.capacity() <= 1024);
        assert!(output.write_all(&random[..25]).is_err());
        assert_eq!(output.bytes.len(), 1000);
        assert!(output.bytes.capacity() <= 1024);
    }
    #[test]
    #[cfg(all(feature = "relay", unix))]
    fn host_compact_production_existing_worker_cancel_drop_and_owner_retire_hold_slot_until_unwind()
    {
        use tokio_util::sync::CancellationToken;
        for retirement in ["cancel", "drop", "account"] {
            let source = Terminal::new(Dimensions::new(32, 8).unwrap())
                .unwrap()
                .recovery_clone();
            let mut raw = vec![source.semantics().wire_id()];
            raw.extend(serde_json::to_vec(&source).unwrap());
            let bytes = encode_with(|w| w.write_all(&raw), LIMITS, &guard(), raw.len()).unwrap();
            let budgets = Budgets::with_recovery_profile(SnapshotRecoveryProfile::Compact32);
            let permit = ConnectionPermit::reserve(&budgets).unwrap();
            let owned = frame(bytes, &permit);
            let scope = crate::host_client::Scope {
                request: festerm_host_protocol::OperationId::new(),
                generation: 1,
                binding: festerm_tunnel_client::host_control::Binding::new(
                    festerm_host_protocol::HostId::new(),
                    "controlled".into(),
                    "controlled".into(),
                )
                .unwrap(),
            };
            let (entered, entry) = std::sync::mpsc::sync_channel(1);
            let (release, wait) = std::sync::mpsc::sync_channel(1);
            let (finished, done) = std::sync::mpsc::sync_channel(1);
            let account = CancellationToken::new();
            let owner = account.clone();
            let wake_owner = Arc::new(());
            let retired = Arc::downgrade(&wake_owner);
            let wake = Arc::new(move || {
                std::hint::black_box(&wake_owner);
            });
            let mut worker = Some(
                crate::host_client::Worker::spawn(
                    scope.clone(),
                    wake,
                    move |_, cancel, _, _| async move {
                        let cancelled = || {
                            if owner.is_cancelled() {
                                cancel.cancel();
                            }
                            cancel.is_cancelled()
                        };
                        let wait = std::sync::Mutex::new(wait);
                        let observe = |phase| {
                            if phase == Phase::Model {
                                entered.send(()).unwrap();
                                wait.lock()
                                    .unwrap()
                                    .recv_timeout(Duration::from_secs(2))
                                    .unwrap();
                            }
                        };
                        let mut checked =
                            Guard::new(Instant::now() + Duration::from_secs(15), &cancelled);
                        checked.observer = Some(&observe);
                        let result = decode_owned(owned, &checked).map(|_| ());
                        finished.send(result).unwrap();
                        Ok(crate::host_client::Outcome::Ended {
                            target: festerm_host_protocol::Target {
                                logical: festerm_host_protocol::LogicalSessionId::new(),
                                generation: festerm_host_protocol::GenerationId::new(1).unwrap(),
                            },
                        })
                    },
                )
                .unwrap(),
            );
            entry.recv_timeout(Duration::from_secs(2)).unwrap();
            match retirement {
                "drop" => drop(worker.take()),
                "account" => account.cancel(),
                _ => worker.as_ref().unwrap().cancel(),
            }
            assert!(matches!(
                permit.reserve_snapshot(),
                Err(ContractError::Busy)
            ));
            release.send(()).unwrap();
            assert_eq!(
                done.recv_timeout(Duration::from_secs(2)).unwrap(),
                Err(Failure::Cancelled)
            );
            assert!(permit.reserve_snapshot().is_ok());
            let deadline = Instant::now() + Duration::from_secs(2);
            while retired.upgrade().is_some() {
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            if let Some(worker) = worker {
                assert!(worker.try_receive(&scope).is_none());
            }
        }
    }
}
