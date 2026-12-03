//! Private, synchronous codec proof. This is neither a runtime route nor a
//! preemptible async deadline/permit/native-writer qualification.
use super::*;
use flate2::{Compression, Decompress, FlushDecompress, Status};
use std::{
    cell::Cell,
    io::Write,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

const HEADER: usize = 6;
const CHUNK: usize = 16 * 1024;
const WIRE_CAP: usize = 8 * 1024 * 1024;
const RAW_CAP: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Failure {
    Header,
    Size,
    Allocation,
    Encode,
    Stream,
    Length,
    Trailing,
    NoProgress,
    Cancelled,
    Deadline,
    Model,
}

// Small adversarial limits stay local to this private test module.
#[derive(Clone, Copy)]
struct Limits {
    wire: usize,
    raw: usize,
}
const LIMITS: Limits = Limits {
    wire: WIRE_CAP,
    raw: RAW_CAP,
};

struct Checkpoint {
    deadline: Cell<Instant>,
    cancelled: AtomicBool,
    checks: Cell<usize>,
    // Deterministic interruption injection, not a product cancellation source.
    cancel_at: Option<usize>,
    worker_cancel: Option<CancellationToken>,
    owner_cancel: Option<CancellationToken>,
}
impl Checkpoint {
    fn new() -> Self {
        Self {
            deadline: Cell::new(Instant::now() + Duration::from_secs(15)),
            cancelled: AtomicBool::new(false),
            checks: Cell::new(0),
            cancel_at: None,
            worker_cancel: None,
            owner_cancel: None,
        }
    }
    fn check(&self) -> Result<(), Failure> {
        let checks = self.checks.get() + 1;
        self.checks.set(checks);
        if self.cancel_at == Some(checks) {
            self.cancelled.store(true, Ordering::Release);
        }
        // The surrounding current-thread select! cannot poll an independent
        // account lifetime while synchronous parsing is in progress. Consult
        // that existing token directly and retire the same worker before any
        // completion can be sent. No account callback/I/O is invoked here.
        if self
            .owner_cancel
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
        {
            if let Some(worker) = &self.worker_cancel {
                worker.cancel();
            }
            return Err(Failure::Cancelled);
        }
        if self.cancelled.load(Ordering::Acquire)
            || self
                .worker_cancel
                .as_ref()
                .is_some_and(CancellationToken::is_cancelled)
        {
            return Err(Failure::Cancelled);
        }
        if Instant::now() >= self.deadline.get() {
            return Err(Failure::Deadline);
        }
        Ok(())
    }
    fn io(&self) -> std::io::Result<()> {
        self.check()
            .map_err(|reason| std::io::Error::other(format!("{reason:?}")))
    }
    fn encoding_error(&self) -> Failure {
        self.check().err().unwrap_or(Failure::Encode)
    }
}

struct BoundedOutput<'a> {
    bytes: Vec<u8>,
    limit: usize,
    guard: &'a Checkpoint,
}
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
        self.bytes
            .try_reserve(input.len())
            .map_err(std::io::Error::other)?;
        self.bytes.extend_from_slice(input);
        Ok(input.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.guard.io()
    }
}
struct Counted<'a, W> {
    inner: W,
    bytes: usize,
    maximum: usize,
    guard: &'a Checkpoint,
}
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

fn encode_with(
    write_raw: impl Fn(&mut dyn Write) -> std::io::Result<()>,
    limits: Limits,
    guard: &Checkpoint,
) -> Result<Vec<u8>, Failure> {
    guard.check()?;
    if limits.wire < HEADER || limits.wire > WIRE_CAP || limits.raw > RAW_CAP {
        return Err(Failure::Size);
    }
    let mut count = Counted {
        inner: std::io::sink(),
        bytes: 0,
        maximum: limits.raw,
        guard,
    };
    write_raw(&mut count).map_err(|_| guard.encoding_error())?;
    let raw_len = u32::try_from(count.bytes).map_err(|_| Failure::Size)?;
    if raw_len == 0 {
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
    if encoder.bytes != count.bytes {
        return Err(Failure::Length);
    }
    guard.check()?;
    // Finish/checksum writes use the same bounded writer, before any wire write.
    let output = encoder.inner.finish().map_err(|_| guard.encoding_error())?;
    guard.check()?;
    Ok(output.bytes)
}

fn encode_snapshot(source: &Terminal, guard: &Checkpoint) -> Result<Vec<u8>, Failure> {
    encode_with(
        |writer| {
            writer.write_all(&[source.semantics().wire_id()])?;
            serde_json::to_writer(writer, source).map_err(std::io::Error::other)
        },
        LIMITS,
        guard,
    )
}

// Only the owned native cancellation fixture may substitute this test codec.
#[cfg(all(feature = "relay", unix))]
pub(super) fn encode_for_native_old_client_refusal(source: &Terminal) -> std::io::Result<Vec<u8>> {
    encode_snapshot(source, &Checkpoint::new())
        .map_err(|failure| std::io::Error::other(format!("compact test encoding: {failure:?}")))
}

fn decode_raw(frame: &[u8], limits: Limits, guard: &Checkpoint) -> Result<Vec<u8>, Failure> {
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
    output.resize(declared, 0);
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

fn decode_snapshot(
    frame: &[u8],
    stats: &mut RecoveryDecodeMeasurement,
    guard: &Checkpoint,
) -> Result<Terminal, Failure> {
    let raw = decode_raw(frame, LIMITS, guard)?;
    guard.check()?;
    let terminal = measurement_decode_snapshot(&raw, stats).map_err(|_| Failure::Model)?;
    guard.check()?;
    Ok(terminal) // raw drops before the owned model is returned
}

fn encoded_raw(input: &[u8]) -> Vec<u8> {
    encode_with(|writer| writer.write_all(input), LIMITS, &Checkpoint::new()).unwrap()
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
fn compact_snapshot_384_styled_history_lossless_and_old_decoder_refuses() {
    let source = compact_source_384_styled_history();
    source.validate_recovery_snapshot().unwrap();
    assert!(source.scrollback_stats().charged_bytes() > 0);
    assert!(crate::protocol::encode_snapshot_bounded(&source, HOST_SNAPSHOT_LIMIT).is_err());
    let frame = encode_snapshot(&source, &Checkpoint::new()).unwrap();
    assert!(frame.len() <= WIRE_CAP);
    // This is the actual unchanged legacy decoder, not an invented Unsupported.
    let old = crate::protocol::decode_snapshot(&frame).unwrap_err();
    assert_eq!(old.kind(), std::io::ErrorKind::InvalidData);
    assert!(festerm_core::TerminalSemantics::from_wire_id(frame[0]).is_none());
    let mut stats = RecoveryDecodeMeasurement::default();
    let decoded = decode_snapshot(&frame, &mut stats, &Checkpoint::new()).unwrap();
    assert_eq!(decoded, source);
    assert_eq!(stats.model_decode_started, 1);
    assert_eq!(stats.restore_started, 1);
    eprintln!(
        "COMPACT_SNAPSHOT_PROOF {}",
        serde_json::json!({"case":"384styled-history", "wire_bytes":frame.len(), "decoded_bytes":u32::from_le_bytes(frame[2..6].try_into().unwrap()), "end_to_end_qualified":false, "old_decoder":"InvalidData", "decode":stats})
    );
}

#[test]
fn compact_snapshot_rejects_malformed_streams_before_model() {
    let source = measurement_source("narrow");
    let valid = encode_snapshot(&source, &Checkpoint::new()).unwrap();
    let mut bad = Vec::new();
    for length in 0..HEADER {
        bad.push(valid[..length].to_vec());
    }
    let mut version = valid.clone();
    version[1] = 2;
    bad.push(version);
    let mut prefix = valid.clone();
    prefix[0] = 0xfe;
    bad.push(prefix);
    for length in [0, RAW_CAP as u32 + 1, u32::MAX] {
        let mut frame = valid.clone();
        frame[2..HEADER].copy_from_slice(&length.to_le_bytes());
        bad.push(frame);
    }
    for removed in [1, 4, valid.len() - HEADER] {
        bad.push(valid[..valid.len() - removed].to_vec());
    }
    let mut checksum = valid.clone();
    *checksum.last_mut().unwrap() ^= 1;
    bad.push(checksum);
    let mut trailing = valid.clone();
    trailing.push(0);
    bad.push(trailing);
    let mut concatenated = valid.clone();
    concatenated.extend_from_slice(&valid[HEADER..]);
    bad.push(concatenated);
    // Valid zlib header with FDICT set; preset dictionaries are not this format.
    let mut dictionary = vec![0xff, 1];
    dictionary.extend_from_slice(&1u32.to_le_bytes());
    dictionary.extend_from_slice(&[0x78, 0xbb, 0, 0, 0, 1]);
    bad.push(dictionary);
    let declared = u32::from_le_bytes(valid[2..HEADER].try_into().unwrap());
    for length in [declared - 1, declared + 1] {
        let mut frame = valid.clone();
        frame[2..HEADER].copy_from_slice(&length.to_le_bytes());
        bad.push(frame);
    }
    // Many output chunks from a tiny stream with a deliberately false small declaration.
    let mut bomb = encoded_raw(&vec![b'a'; CHUNK * 4]);
    bomb[2..HEADER].copy_from_slice(&1u32.to_le_bytes());
    bad.push(bomb);
    for (index, frame) in bad.into_iter().enumerate() {
        let mut stats = RecoveryDecodeMeasurement::default();
        assert!(
            decode_snapshot(&frame, &mut stats, &Checkpoint::new()).is_err(),
            "case {index}"
        );
        assert_eq!(stats.preflight_started, 0, "case {index}");
        assert_eq!(stats.model_decode_started, 0, "case {index}");
        assert_eq!(stats.restore_started, 0, "case {index}");
    }
}

#[test]
fn compact_snapshot_exact_output_probe_limits_and_checkpoint_guards() {
    let input = vec![b'a'; CHUNK];
    let frame = encoded_raw(&input);
    assert_eq!(
        decode_raw(&frame, LIMITS, &Checkpoint::new()).unwrap(),
        input
    );
    assert_eq!(
        decode_raw(
            &frame,
            Limits {
                wire: frame.len(),
                ..LIMITS
            },
            &Checkpoint::new()
        )
        .unwrap(),
        input
    );
    assert!(decode_raw(
        &frame,
        Limits {
            raw: CHUNK - 1,
            ..LIMITS
        },
        &Checkpoint::new()
    )
    .is_err());
    assert!(decode_raw(
        &frame,
        Limits {
            wire: frame.len() - 1,
            ..LIMITS
        },
        &Checkpoint::new()
    )
    .is_err());
    let mut empty = vec![0xff, 1];
    empty.extend_from_slice(&1u32.to_le_bytes());
    assert_eq!(
        decode_raw(&empty, LIMITS, &Checkpoint::new()),
        Err(Failure::NoProgress)
    );
    // Byte boundaries with test-local limits; no change to the compiled profile.
    for length in [15, 16, 17] {
        assert_eq!(
            encode_with(
                |w| w.write_all(&[b'a'; 17][..length]),
                Limits {
                    wire: WIRE_CAP,
                    raw: 16
                },
                &Checkpoint::new()
            )
            .is_ok(),
            length <= 16
        );
    }
    let small = Limits {
        wire: HEADER + 1,
        ..LIMITS
    };
    assert!(encode_with(|w| w.write_all(&input), small, &Checkpoint::new()).is_err());
    let mut cancelled = Checkpoint::new();
    cancelled.cancel_at = Some(3);
    assert_eq!(
        decode_raw(&frame, LIMITS, &cancelled),
        Err(Failure::Cancelled)
    );
    let deadline = Checkpoint::new();
    deadline
        .deadline
        .set(Instant::now() - Duration::from_secs(1));
    assert_eq!(
        decode_raw(&frame, LIMITS, &deadline),
        Err(Failure::Deadline)
    );
    assert_eq!(
        encode_snapshot(&measurement_source("narrow"), &deadline),
        Err(Failure::Deadline)
    );
    let mut during_encode = Checkpoint::new();
    during_encode.cancel_at = Some(3);
    assert_eq!(
        encode_snapshot(&measurement_source("narrow"), &during_encode),
        Err(Failure::Cancelled)
    );
}

#[test]
fn compact_snapshot_incompressible_output_stays_bounded() {
    // Fixed pseudo-random fixture; no random input or dependency is needed.
    let mut state = 0x1234_5678u32;
    let input: Vec<u8> = (0..CHUNK * 3)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        })
        .collect();
    let frame = encoded_raw(&input);
    assert!(frame.len() > CHUNK);
    assert_eq!(
        decode_raw(&frame, LIMITS, &Checkpoint::new()).unwrap(),
        input
    );
    assert!(encode_with(
        |writer| writer.write_all(&input),
        Limits {
            wire: CHUNK,
            ..LIMITS
        },
        &Checkpoint::new()
    )
    .is_err());
}

#[test]
#[ignore = "explicit compact512 component measurement; no runtime or mobile qualification"]
fn measure_compact_snapshot_512_styled_component() {
    let source = measurement_source("wide512-styled").recovery_clone();
    let mut count = MeasurementByteCounter(1);
    serde_json::to_writer(&mut count, &source).unwrap();
    let started = Instant::now();
    let frame = encode_snapshot(&source, &Checkpoint::new()).unwrap();
    let encode_ms = started.elapsed().as_secs_f64() * 1000.0;
    let started = Instant::now();
    let mut stats = RecoveryDecodeMeasurement::default();
    let decoded = decode_snapshot(&frame, &mut stats, &Checkpoint::new()).unwrap();
    let decode_ms = started.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(decoded, source);
    eprintln!(
        "COMPACT_SNAPSHOT_PROOF {}",
        serde_json::json!({"case":"512styled-nohistory", "json_bytes":count.0, "wire_bytes":frame.len(), "wire_capacity":frame.capacity(), "encode_ms":encode_ms, "decode_ms":decode_ms, "decode":stats, "source_frame_and_model_overlap":true, "end_to_end_qualified":false})
    );
}

// This alternative uses the existing selected-host worker inline: no nested
// spawn_blocking, detached join handle, runtime or scheduler is introduced.
// IoRead's scratch/per-byte cost differs from from_slice and is NOT qualified
// by the earlier slice measurements. Production remains entirely unwired.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DecodePhase {
    Preflight,
    Model,
    Validation,
    Restore,
}

struct CheckedInput<'a> {
    input: &'a [u8],
    until_check: usize,
    guard: &'a Checkpoint,
    phase: DecodePhase,
    observe: &'a mut dyn FnMut(DecodePhase),
}
impl std::io::Read for CheckedInput<'_> {
    fn read(&mut self, output: &mut [u8]) -> std::io::Result<usize> {
        if self.until_check == 0 {
            (self.observe)(self.phase);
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

#[derive(Default, serde::Serialize)]
struct CompactDecodeFootprint {
    inflate_ms: f64,
    raw_bytes: usize,
    raw_capacity: usize,
}

fn decode_owned_inline(
    frame: Frame,
    stats: &mut RecoveryDecodeMeasurement,
    guard: &Checkpoint,
    observe: &mut dyn FnMut(DecodePhase),
) -> Result<(Terminal, Arc<festerm_host_protocol::SnapshotPermit>), Failure> {
    decode_owned_measured(
        frame,
        stats,
        guard,
        observe,
        &mut CompactDecodeFootprint::default(),
        false,
    )
}

// Same Frame/SnapshotPermit/inflate/validation/restore ownership for both
// inputs. This is a private measurement comparison, never a runtime selector.
fn decode_owned_measured(
    mut frame: Frame,
    stats: &mut RecoveryDecodeMeasurement,
    guard: &Checkpoint,
    observe: &mut dyn FnMut(DecodePhase),
    footprint: &mut CompactDecodeFootprint,
    slice: bool,
) -> Result<(Terminal, Arc<festerm_host_protocol::SnapshotPermit>), Failure> {
    // Frame owns bytes-before-permit in field drop order. All failure paths
    // retain that owner until inflate/reader/model temporaries have unwound.
    if frame.kind != SNAPSHOT || frame.snapshot.is_none() {
        return Err(Failure::Header);
    }
    let started = Instant::now();
    let inflated = decode_raw(&frame.bytes, LIMITS, guard);
    footprint.inflate_ms = started.elapsed().as_secs_f64() * 1000.0;
    let raw = inflated?;
    footprint.raw_bytes = raw.len();
    footprint.raw_capacity = raw.capacity();
    let (&semantics, json) = raw.split_first().ok_or(Failure::Header)?;
    let semantics =
        festerm_core::TerminalSemantics::from_wire_id(semantics).ok_or(Failure::Header)?;
    let reader_error = || guard.check().err().unwrap_or(Failure::Model);
    stats.preflight_started += 1;
    observe(DecodePhase::Preflight);
    guard.check()?;
    let started = Instant::now();
    let charge: Result<festerm_core::RecoveryAllocationCharges, Failure> = (|| {
        if slice {
            let mut decoder = serde_json::Deserializer::from_slice(json);
            let charge = festerm_core::preflight_recovery_snapshot_allocations(
                &mut decoder,
                festerm_core::RecoveryAllocationLimits::measurement_candidate(),
            )
            .map_err(|_| reader_error())?;
            decoder.end().map_err(|_| reader_error())?;
            Ok(charge)
        } else {
            let input = CheckedInput {
                input: json,
                until_check: 0,
                guard,
                phase: DecodePhase::Preflight,
                observe,
            };
            let mut decoder = serde_json::Deserializer::from_reader(input);
            let charge = festerm_core::preflight_recovery_snapshot_allocations(
                &mut decoder,
                festerm_core::RecoveryAllocationLimits::measurement_candidate(),
            )
            .map_err(|_| reader_error())?;
            decoder.end().map_err(|_| reader_error())?;
            Ok(charge)
        }
    })(); // Entire preflight input/deserializer scratch drops before model allocation.
    stats.preflight_ms = started.elapsed().as_secs_f64() * 1000.0;
    let charge = charge?;
    guard.check()?;
    stats.estimated_storage_bytes = charge.estimated_storage_bytes();
    stats.observed_history_storage_bytes = charge.observed_history_storage_bytes();
    stats.logical_history_charge_bytes = charge.logical_history_charge_bytes();
    stats.model_decode_started += 1;
    observe(DecodePhase::Model);
    guard.check()?;
    let started = Instant::now();
    let decoded = if slice {
        serde_json::from_slice::<Terminal>(json)
    } else {
        serde_json::from_reader::<_, Terminal>(CheckedInput {
            input: json,
            until_check: 0,
            guard,
            phase: DecodePhase::Model,
            observe,
        })
    }
    .map_err(|_| reader_error());
    stats.model_decode_ms = started.elapsed().as_secs_f64() * 1000.0;
    let mut terminal = decoded?;
    // A synchronous async-future poll can return Ready after cancellation was
    // checked earlier by select!, so explicitly fence each phase/result too.
    guard.check()?;
    terminal.set_semantics(semantics);
    observe(DecodePhase::Validation);
    guard.check()?;
    let started = Instant::now();
    let validated = terminal
        .validate_recovery_snapshot()
        .map_err(|_| Failure::Model);
    stats.semantic_validation_ms = started.elapsed().as_secs_f64() * 1000.0;
    validated?;
    guard.check()?;
    let size = terminal.dimensions();
    if size.columns() > 512
        || size.rows() > 128
        || terminal.scrollback_stats().charged_bytes() > MEASUREMENT_HISTORY_BYTES
        || terminal.scrollback_stats().limit_bytes() > 64 * 1024 * 1024
    {
        return Err(Failure::Model);
    }
    observe(DecodePhase::Restore);
    guard.check()?;
    stats.restore_started += 1;
    let started = Instant::now();
    terminal.restore_recovery_snapshot_allocations();
    stats.restore_ms = started.elapsed().as_secs_f64() * 1000.0;
    guard.check()?;
    let permit = frame.snapshot.take().ok_or(Failure::Header)?;
    // raw then compressed Frame bytes drop before the returned model/permit.
    Ok((terminal, permit))
}

fn owned_frame(bytes: Vec<u8>, permit: &ConnectionPermit) -> Frame {
    Frame {
        kind: SNAPSHOT,
        bytes,
        _terminal: None,
        snapshot: Some(Arc::new(permit.reserve_snapshot().unwrap())),
        _control: None,
    }
}

#[test]
fn compact_inline_reader_preserves_model_and_pending_permit() {
    let source = measurement_source("narrow");
    let permit = permit();
    let frame = owned_frame(
        encode_snapshot(&source, &Checkpoint::new()).unwrap(),
        &permit,
    );
    let mut stats = RecoveryDecodeMeasurement::default();
    let mut phases = Vec::new();
    let pending = decode_owned_inline(frame, &mut stats, &Checkpoint::new(), &mut |phase| {
        assert!(matches!(
            permit.reserve_snapshot(),
            Err(ContractError::Busy)
        ));
        phases.push(phase);
    })
    .unwrap();
    assert_eq!(pending.0, source);
    assert_eq!(stats.model_decode_started, 1);
    assert_eq!(stats.restore_started, 1);
    assert!(phases.contains(&DecodePhase::Preflight) && phases.contains(&DecodePhase::Model));
    assert!(matches!(
        permit.reserve_snapshot(),
        Err(ContractError::Busy)
    ));
    drop(pending);
    assert!(permit.reserve_snapshot().is_ok());
}

#[test]
#[cfg(all(feature = "relay", unix))]
fn compact_inline_reader_existing_worker_retirement_keeps_slot_until_unwind() {
    for phase in [DecodePhase::Preflight, DecodePhase::Model] {
        for retirement in ["cancel", "drop", "account"] {
            let source = measurement_source("narrow");
            let permit = permit();
            let frame = owned_frame(
                encode_snapshot(&source, &Checkpoint::new()).unwrap(),
                &permit,
            );
            let scope = crate::host_client::Scope {
                request: OperationId::new(),
                generation: 1,
                binding: binding(),
            };
            let (entered, entry) = std::sync::mpsc::sync_channel(1);
            let (release, wait) = std::sync::mpsc::sync_channel(1);
            let (finished, done) = std::sync::mpsc::sync_channel(1);
            let account_cancel = CancellationToken::new();
            let decoder_account = account_cancel.clone();
            let wake_lifetime = Arc::new(());
            let wake_retired = Arc::downgrade(&wake_lifetime);
            let wake = Arc::new(move || {
                std::hint::black_box(&wake_lifetime);
            });
            let mut worker = Some(
                crate::host_client::Worker::spawn(
                    scope.clone(),
                    wake,
                    move |_, cancel, _, _| async move {
                        let mut guard = Checkpoint::new();
                        guard.worker_cancel = Some(cancel);
                        guard.owner_cancel = Some(decoder_account);
                        let mut stats = RecoveryDecodeMeasurement::default();
                        let mut blocked = false;
                        let result =
                            decode_owned_inline(frame, &mut stats, &guard, &mut |current| {
                                if current == phase && !blocked {
                                    blocked = true;
                                    entered.send(()).unwrap();
                                    wait.recv_timeout(Duration::from_secs(2)).unwrap();
                                }
                            })
                            .map(|_| ()); // result/model/permit dropped before drain observation
                        finished
                            .send((result, stats.model_decode_started, stats.restore_started))
                            .unwrap();
                        // Deliberate late finite outcome; actual Worker cancellation
                        // must suppress it before any completion/adoption delivery.
                        Ok(crate::host_client::Outcome::Ended { target: target() })
                    },
                )
                .unwrap(),
            );
            entry.recv_timeout(Duration::from_secs(2)).unwrap();
            match retirement {
                "drop" => drop(worker.take()),
                "account" => account_cancel.cancel(),
                _ => worker.as_ref().unwrap().cancel(),
            }
            assert!(
                matches!(permit.reserve_snapshot(), Err(ContractError::Busy)),
                "retirement is not decoder completion"
            );
            release.send(()).unwrap();
            let (result, models, restored) = done.recv_timeout(Duration::from_secs(2)).unwrap();
            assert_eq!(result, Err(Failure::Cancelled));
            assert_eq!(models, usize::from(phase == DecodePhase::Model));
            assert_eq!(restored, 0);
            assert!(permit.reserve_snapshot().is_ok());
            let cutoff = Instant::now() + Duration::from_secs(2);
            while wake_retired.upgrade().is_some() {
                assert!(Instant::now() < cutoff, "existing worker task must drain");
                std::thread::yield_now();
            }
            if let Some(worker) = worker {
                assert!(worker.try_receive(&scope).is_none());
            }
        }
    }
}

#[test]
fn compact_inline_reader_deadline_and_phase_failures_never_restore_late_model() {
    for phase in [
        DecodePhase::Preflight,
        DecodePhase::Model,
        DecodePhase::Validation,
        DecodePhase::Restore,
    ] {
        for deadline in [false, true] {
            let source = measurement_source("narrow");
            let permit = permit();
            let frame = owned_frame(
                encode_snapshot(&source, &Checkpoint::new()).unwrap(),
                &permit,
            );
            let guard = Checkpoint::new();
            let mut stats = RecoveryDecodeMeasurement::default();
            let result = decode_owned_inline(frame, &mut stats, &guard, &mut |current| {
                if current == phase {
                    if deadline {
                        guard.deadline.set(Instant::now() - Duration::from_secs(1));
                    } else {
                        guard.cancelled.store(true, Ordering::Release);
                    }
                }
            });
            assert!(
                matches!(result, Err(reason) if reason == if deadline { Failure::Deadline } else { Failure::Cancelled })
            );
            assert_eq!(stats.restore_started, 0);
            assert!(permit.reserve_snapshot().is_ok());
        }
    }
    let source = measurement_source("narrow");
    let permit = permit();
    let frame = owned_frame(
        encode_snapshot(&source, &Checkpoint::new()).unwrap(),
        &permit,
    );
    let guard = Checkpoint::new();
    guard.deadline.set(Instant::now() - Duration::from_secs(1));
    let mut stats = RecoveryDecodeMeasurement::default();
    assert!(matches!(
        decode_owned_inline(frame, &mut stats, &guard, &mut |_| {}),
        Err(Failure::Deadline)
    ));
    assert_eq!(stats.model_decode_started, 0);
    assert!(permit.reserve_snapshot().is_ok());
}

#[test]
#[ignore = "one selected compact slice/reader component per process; no production qualification"]
fn measure_compact_owned_reader_against_slice() {
    const CASES: &[&str] = &[
        "wide384-styled-history",
        "wide512-styled",
        "wide512-history",
        "unknown-escaped",
        "unknown-key",
        "unknown-number",
        "unknown-deep",
        "invalid-action",
    ];
    let case = std::env::var("FESTERM_RECOVERY_MEASURE_CASE")
        .unwrap_or_else(|_| "wide384-styled-history".into());
    let input = std::env::var("FESTERM_RECOVERY_MEASURE_PHASE").unwrap_or_else(|_| "reader".into());
    assert!(
        CASES.contains(&case.as_str()),
        "select one closed compact measurement case"
    );
    assert!(
        ["slice", "reader"].contains(&input.as_str()),
        "select slice or reader input"
    );
    let fixture_started = Instant::now();
    let started = Instant::now();
    let source = if case == "wide384-styled-history" {
        compact_source_384_styled_history()
    } else {
        measurement_source(&case).recovery_clone()
    };
    let source_setup_ms = started.elapsed().as_secs_f64() * 1000.0;
    source.validate_recovery_snapshot().unwrap();
    let dimensions = source.dimensions();
    let history_bytes = source.scrollback_stats().charged_bytes();
    if case.ends_with("history") {
        assert!(history_bytes > 0);
    }
    let started = Instant::now();
    let mut source_json = MeasurementByteCounter(1);
    serde_json::to_writer(&mut source_json, &source).unwrap();
    let count_ms = started.elapsed().as_secs_f64() * 1000.0;
    let started = Instant::now();
    // Refuse oversized realistic sources before the existing allocating fixture
    // writer. Adversarial fixture_bytes intentionally fills only the admitted cap.
    let raw_fixture = (source_json.0 <= RAW_CAP).then(|| measurement_fixture_bytes(&source, &case));
    let fixture_raw_bytes = raw_fixture.as_ref().map(Vec::len);
    let fixture_raw_capacity = raw_fixture.as_ref().map(Vec::capacity);
    let fixture_bytes_ms = started.elapsed().as_secs_f64() * 1000.0;
    let started = Instant::now();
    let encoded = match raw_fixture {
        Some(bytes) => encode_with(
            |writer| writer.write_all(&bytes),
            LIMITS,
            &Checkpoint::new(),
        ),
        None => Err(Failure::Size),
    }; // Drop fixture raw JSON before decoding; processpeak still includes setup/allocator retention.
    let encode_ms = started.elapsed().as_secs_f64() * 1000.0;
    let mut stats = RecoveryDecodeMeasurement::default();
    let mut footprint = CompactDecodeFootprint::default();
    let mut phase_checks = [0usize; 4];
    let mut guard_checks = 0;
    let mut wire_bytes = None;
    let mut wire_capacity = None;
    let mut declared_raw = None;
    let mut decode_ms = 0.0;
    let mut same_snapshot_permit = None;
    let mut legacy_refusals = 0;
    let mut model_dimensions = None;
    let outcome = match encoded {
        Err(error) => format!("encode_refused:{error:?}"),
        Ok(bytes) => {
            wire_bytes = Some(bytes.len());
            wire_capacity = Some(bytes.capacity());
            declared_raw = Some(u32::from_le_bytes(bytes[2..HEADER].try_into().unwrap()));
            let legacy = crate::protocol::decode_snapshot(&bytes).unwrap_err();
            assert_eq!(legacy.kind(), std::io::ErrorKind::InvalidData);
            legacy_refusals = 1;
            let connection = permit();
            let frame = owned_frame(bytes, &connection);
            let original = Arc::downgrade(frame.snapshot.as_ref().unwrap());
            let guard = Checkpoint::new();
            let started = Instant::now();
            let pending = {
                let mut observe = |phase| {
                    let index = match phase {
                        DecodePhase::Preflight => 0,
                        DecodePhase::Model => 1,
                        DecodePhase::Validation => 2,
                        DecodePhase::Restore => 3,
                    };
                    phase_checks[index] += 1;
                    assert!(matches!(
                        connection.reserve_snapshot(),
                        Err(ContractError::Busy)
                    ));
                };
                decode_owned_measured(
                    frame,
                    &mut stats,
                    &guard,
                    &mut observe,
                    &mut footprint,
                    input == "slice",
                )
            };
            decode_ms = started.elapsed().as_secs_f64() * 1000.0;
            guard_checks = guard.checks.get();
            let outcome = match pending {
                Ok((terminal, snapshot)) => {
                    same_snapshot_permit = Some(original.as_ptr() == Arc::as_ptr(&snapshot));
                    assert_eq!(same_snapshot_permit, Some(true));
                    assert!(matches!(
                        connection.reserve_snapshot(),
                        Err(ContractError::Busy)
                    ));
                    assert_eq!(
                        terminal, source,
                        "unknown fields cannot alter the admitted model"
                    );
                    let size = terminal.dimensions();
                    model_dimensions = Some([size.columns(), size.rows()]);
                    assert_eq!(stats.model_decode_started, 1);
                    assert_eq!(stats.restore_started, 1);
                    drop((terminal, snapshot));
                    "accepted".to_owned()
                }
                Err(error) => format!("decode_refused:{error:?}"),
            };
            assert!(
                original.upgrade().is_none(),
                "all model/raw/reader work must unwind before slot release"
            );
            assert!(connection.reserve_snapshot().is_ok());
            outcome
        }
    };
    // This same source models a retained old frontend and proves liveness at
    // the comparison endpoint. It is not a renderer, native/mobile or relay test.
    std::hint::black_box(&source);
    let accepted = outcome == "accepted";
    assert!(stats.model_decode_started <= 1 && stats.restore_started <= 1);
    eprintln!(
        "COMPACT_SNAPSHOT_PROOF {}",
        serde_json::json!({
            "measurement_kind":"owned-compact-slice-versus-reader", "case":case, "input":input,
            "outcome":outcome, "accepted_count":usize::from(accepted),
            "bounded_refusal_count":usize::from(!accepted), "legacy_decoder_refusal_count":legacy_refusals,
            "source_grid":[dimensions.columns(), dimensions.rows()], "source_history_charged_bytes":history_bytes,
            "source_json_bytes":source_json.0, "fixture_raw_bytes":fixture_raw_bytes,
            "fixture_raw_capacity":fixture_raw_capacity, "wire_bytes":wire_bytes, "wire_capacity":wire_capacity,
            "declared_raw_bytes":declared_raw, "decode_footprint":footprint,
            "source_setup_ms":source_setup_ms, "source_json_count_ms":count_ms,
            "fixture_bytes_ms":fixture_bytes_ms, "encode_ms":encode_ms, "decode_ms":decode_ms,
            "fixture_total_ms":fixture_started.elapsed().as_secs_f64()*1000.0, "decode":stats,
            "phase_observations":{"preflight":phase_checks[0], "model":phase_checks[1],
                "validation":phase_checks[2], "restore":phase_checks[3]}, "checkpoint_checks":guard_checks,
            "encode_and_decode_deadline_seconds_each":15, "reader_checkpoint_chunk_bytes":CHUNK,
            "slice_checkpoints":"phase boundaries only; no preemptible parser claim",
            "same_snapshot_permit":same_snapshot_permit, "slot_released_after_unwind":true,
            "model_grid":model_dimensions,
            "overlap":"one retained source/old-frontend-model simulation + owned compressed Frame + raw Vec + decoder scratch/model during decode; no extra fixture raw copy retained",
            "preflight_scratch_drops_before_model":true, "raw_and_frame_drop_before_pending_return":true,
            "process_peak_includes_setup_and_allocator_retention":true,
            "decoder_scratch_bytes":"not directly instrumented; compare fresh-process RSS with setup caveat",
            "end_to_end_qualified":false,
            "production_limits_and_routes_unchanged":true
        })
    );
}
