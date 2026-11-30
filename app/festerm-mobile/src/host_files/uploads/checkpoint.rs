//! One detached Files upload attempt with its own observer and retained source.
use super::super::{
    local_download_queue::{Destinations, Output},
    local_upload::Sources,
    DEADLINE,
};
use crate::transfer_jobs::{DownloadCheckpoint as SavedDownload, LocalSource, LocalStage};
use festerm_sftp::SftpError;
use festerm_ssh::{
    LocalDownloadFile, LocalUploadSources, SftpEntryType, SftpPath, SftpPathMetadata,
    SftpSessionError,
};
use festerm_tunnel_bridge::{
    file_client::{
        self, Client, Handle, UploadCheckpoint, UploadCheckpointError, UploadCheckpointEvent,
        UploadCheckpointFuture,
    },
    file_protocol as rpc,
};
use sha2::{Digest, Sha256};
use std::{
    future::Future,
    io,
    path::{Path, PathBuf},
    pin::Pin,
    task::{Context, Poll},
    time::{Duration, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt},
    time::Instant,
};

const PREFIX_BYTES: u64 = 1024 * 1024;
const PREFIX_INTERVAL: Duration = Duration::from_secs(2);

type Progress<'a> = &'a mut (dyn FnMut(u64) -> io::Result<()> + Send);
type DownloadProgress<'a> = &'a mut (dyn FnMut(u64, u64) -> io::Result<()> + Send);

pub(in crate::host_files) struct CheckpointedUpload<'a> {
    pub relative: &'a str,
    pub destination: &'a str,
    pub expected: Option<&'a Handle>,
    pub expected_source: LocalSource,
}

#[derive(Debug)]
pub(in crate::host_files) enum CheckpointedUploadError {
    Source(SftpSessionError),
    Files(file_client::Error),
}

impl std::fmt::Display for CheckpointedUploadError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Source(error) => std::fmt::Display::fmt(error, formatter),
            Self::Files(error) => std::fmt::Display::fmt(error, formatter),
        }
    }
}

impl std::error::Error for CheckpointedUploadError {}

/// The owner supplies fresh Files authority, verifies the prepared filesystem
/// binding, and supplies the attempt's exact TimeLease/account check in
/// `sources`. Each call owns its source admission and observer exclusively.
/// Progress reports bytes already acknowledged by this channel.
pub(in crate::host_files) async fn upload_checkpointed<S: AsyncRead + AsyncWrite + Unpin>(
    client: &mut Client<S>,
    sources: &Sources,
    request: CheckpointedUpload<'_>,
    checkpoint: &mut dyn UploadCheckpoint,
    progress: Option<Progress<'_>>,
) -> Result<u64, CheckpointedUploadError> {
    use CheckpointedUploadError::{Files, Source};
    client.check_current().map_err(Files)?;
    let admitted = AdmittedSource {
        sources,
        path: sources.admit(request.relative).map_err(Source)?,
    };
    sources
        .verify_attempt_source(&admitted.path, &request.expected_source)
        .map_err(Source)?;
    let mut opened = sources.open(&admitted.path).map_err(Source)?;
    let mut guarded = SourceCheckpoint {
        source: &admitted,
        inner: checkpoint,
        source_error: None,
    };
    let result = client
        .upload_checkpointed_with_progress(
            request.destination,
            opened.size,
            request.expected,
            &mut opened.reader,
            &mut guarded,
            progress,
        )
        .await;
    match guarded.source_error {
        Some(error) => Err(Source(error)),
        None => result.map_err(Files),
    }
}

struct AdmittedSource<'a> {
    sources: &'a Sources,
    path: PathBuf,
}
impl Drop for AdmittedSource<'_> {
    fn drop(&mut self) {
        self.sources.release(&self.path);
    }
}

struct SourceCheckpoint<'a> {
    source: &'a AdmittedSource<'a>,
    inner: &'a mut dyn UploadCheckpoint,
    source_error: Option<SftpSessionError>,
}
impl SourceCheckpoint<'_> {
    fn check_source(&mut self) -> Result<(), UploadCheckpointError> {
        match self.source.sources.metadata(&self.source.path) {
            Ok(_) => Ok(()),
            Err(error) => {
                self.source_error = Some(error);
                Err(UploadCheckpointError)
            }
        }
    }
}
impl UploadCheckpoint for SourceCheckpoint<'_> {
    fn record(&mut self, event: UploadCheckpointEvent) -> UploadCheckpointFuture<'_> {
        Box::pin(async move {
            let intent = matches!(
                event,
                UploadCheckpointEvent::BeforeBegin | UploadCheckpointEvent::BeforeFinish
            );
            if intent {
                self.check_source()?;
            }
            self.inner.record(event).await?;
            if intent {
                self.check_source()?;
            }
            Ok(())
        })
    }
}

pub(in crate::host_files) struct CheckpointedDownload<'a> {
    pub source: &'a str,
    pub expected_size: Option<u64>,
    pub resume: Option<&'a SavedDownload>,
    pub destination: &'a Path,
    pub expected_local: (
        crate::transfer_jobs::LocalIdentity,
        crate::transfer_jobs::LocalIdentity,
    ),
    pub current: &'a (dyn Fn() -> Result<(), SftpError> + Send + Sync),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::host_files) enum DownloadCheckpointEvent {
    BeforeStage,
    StageCreated(LocalStage),
    StageAdopted(SavedDownload),
    StageRemoved(LocalStage),
    BeforePublish,
    Published { size: u64 },
    Refused,
    Uncertain,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::host_files) struct DownloadCheckpointError;

pub(in crate::host_files) type DownloadCheckpointFuture<'a> =
    Pin<Box<dyn Future<Output = Result<(), DownloadCheckpointError>> + Send + 'a>>;

/// `BeforeStage` and `BeforePublish` make allocation and publication intent durable.
pub(in crate::host_files) trait DownloadCheckpoint: Send {
    fn record(&mut self, event: DownloadCheckpointEvent) -> DownloadCheckpointFuture<'_>;

    fn tracks_prefix(&self) -> bool {
        true
    }

    /// Called after the exact stage and completed writes are synced.
    fn record_prefix(&mut self, prefix: SavedDownload) -> Result<(), DownloadCheckpointError>;

    fn retain_partial(&self, stage: &LocalStage) -> bool;
}

#[derive(Debug)]
pub(in crate::host_files) enum CheckpointedDownloadError {
    Files(file_client::Error),
    SourceChanged,
    Destination(SftpSessionError),
    Authority,
    Checkpoint(DownloadCheckpointError),
    PublicationUncertain,
    Cleanup {
        operation: Option<Box<CheckpointedDownloadError>>,
    },
}

/// Downloads into a new stage, or resumes the exact verified local and remote
/// prefixes on one freshly opened read handle. Publication is always
/// create-only.
pub(in crate::host_files) async fn download_checkpointed<S: AsyncRead + AsyncWrite + Unpin>(
    client: &mut Client<S>,
    destinations: &Destinations,
    request: CheckpointedDownload<'_>,
    checkpoint: &mut dyn DownloadCheckpoint,
    mut progress: Option<DownloadProgress<'_>>,
) -> Result<u64, CheckpointedDownloadError> {
    use CheckpointedDownloadError::{
        Authority, Cleanup, Destination, Files, PublicationUncertain, SourceChanged,
    };
    use DownloadCheckpointEvent::{
        BeforePublish, BeforeStage, Published, Refused, StageAdopted, StageCreated, StageRemoved,
        Uncertain,
    };
    (request.current)().map_err(|_| Authority)?;
    let tracks_prefix = checkpoint.tracks_prefix();
    if request.resume.is_some() && !tracks_prefix {
        return Err(SourceChanged);
    }
    let source = client
        .stat_readable_path(request.source)
        .await
        .map_err(Files)?
        .metadata;
    let (size, modified) = source_facts(&source)?;
    if request
        .expected_size
        .is_some_and(|expected| expected != size)
        || request
            .resume
            .is_some_and(|saved| saved.total != size || saved.modified != modified)
    {
        return Err(SourceChanged);
    }
    let source = SftpPathMetadata {
        path: SftpPath::remote(request.source),
        file_type: match source.kind {
            rpc::Kind::File => SftpEntryType::File,
            rpc::Kind::Directory => SftpEntryType::Directory,
            rpc::Kind::Unsupported => SftpEntryType::Other,
        },
        size: Some(size),
        modified_at: source
            .modified_ms
            .as_deref()
            .and_then(rpc::decimal)
            .and_then(|milliseconds| UNIX_EPOCH.checked_add(Duration::from_millis(milliseconds))),
        permissions: None,
    };
    destinations
        .validate_checkpointed_source(&source)
        .map_err(Destination)?;
    // Publish the vetted source size before allocation or the first data byte.
    let offset = request.resume.map_or(0, |saved| saved.offset);
    // Only an adopted prefix may be shown as completed again.
    if request.resume.is_none() {
        if let Some(progress) = progress.as_mut() {
            progress(0, size).map_err(|error| Files(file_client::Error::LocalIo(error.kind())))?;
        }
    }
    let (handle, opened) = client
        .open_readable_file(request.source)
        .await
        .map_err(Files)?;
    let prepared = async {
        if !matches!(opened.kind, rpc::Kind::File) || source_facts(&opened)? != (size, modified) {
            return Err(SourceChanged);
        }
        (request.current)().map_err(|_| Authority)?;
        if let Some(saved) = request.resume {
            client
                .verify_read_prefix(&handle, saved.offset, saved.prefix_sha256)
                .await
                .map_err(Files)?;
            let stage = destinations
                .reopen_checkpointed(request.destination, request.expected_local, saved)
                .map_err(Destination)?;
            record_download(checkpoint, StageAdopted(saved.clone())).await?;
            let (output, hash) = destinations
                .resume_checkpointed(stage, request.destination, saved)
                .map_err(Destination)?;
            Ok((output, saved.stage.clone(), hash))
        } else {
            record_download(checkpoint, BeforeStage).await?;
            (request.current)().map_err(|_| Authority)?;
            let (output, stage) = destinations
                .create_checkpointed(request.destination, size, request.expected_local)
                .map_err(Destination)?;
            record_download(checkpoint, StageCreated(stage.clone())).await?;
            Ok((output, stage, Sha256::new()))
        }
    }
    .await;
    let (mut output, stage, hash) = match prepared {
        Ok(prepared) => prepared,
        Err(error) => {
            if (request.current)().is_ok() && client.check_current().is_ok() {
                let _ = client.close(&handle).await;
            }
            return Err(error);
        }
    };
    let mut arming = false;
    let mut armed = false;
    let mut prefix_persistence_failed = false;
    let mut result = async {
        (request.current)().map_err(|_| Authority)?;
        let mut sink = DownloadWriter {
            output: &mut output,
            progress,
            prefix: SavedDownload {
                stage: stage.clone(),
                offset,
                total: size,
                modified,
                prefix_sha256: [0; 32],
            },
            written: offset,
            tracks_prefix,
            last_checkpoint: Instant::now(),
            hash,
            checkpoint: &mut *checkpoint,
            persistence_failed: &mut prefix_persistence_failed,
        };
        let bytes = receive_download(client, handle, &request, &mut sink).await?;
        arming = true;
        record_download(checkpoint, BeforePublish).await?;
        armed = true;
        // The stage syncs its bytes and durable parent, then uses the existing
        // held-root/parent/leaf fences and atomic no-clobber publication.
        client.check_current().map_err(Files)?;
        (request.current)().map_err(|_| Authority)?;
        output.publish().map_err(Destination)?;
        Ok(bytes)
    }
    .await;
    let refused = matches!(
        &result,
        Err(Destination(SftpSessionError::DestinationExists { .. }))
    );
    let retire = result.is_err()
        && (refused
            || (!arming && !prefix_persistence_failed && !checkpoint.retain_partial(&stage)))
        && (request.current)().is_ok();
    let cleanup = if retire {
        output.retire_checkpointed()
    } else {
        Ok(())
    };
    if retire && cleanup.is_ok() {
        if let Err(error) = record_download(checkpoint, StageRemoved(stage)).await {
            result = Err(error);
        }
    }
    if armed {
        let event = match &result {
            Ok(size) => Published { size: *size },
            Err(Destination(SftpSessionError::DestinationExists { .. })) => Refused,
            Err(_) => Uncertain,
        };
        let uncertain = event == Uncertain;
        let settled = record_download(checkpoint, event).await;
        result = if uncertain {
            Err(PublicationUncertain)
        } else {
            settled.map_err(|_| PublicationUncertain).and(result)
        };
    }
    match cleanup {
        Ok(()) => result,
        Err(_) => Err(Cleanup {
            operation: result.err().map(Box::new),
        }),
    }
}

fn source_facts(source: &rpc::Metadata) -> Result<(u64, Option<i64>), CheckpointedDownloadError> {
    let bad_metadata = || CheckpointedDownloadError::Files(file_client::Error::Protocol);
    let size = rpc::decimal(&source.size).ok_or_else(bad_metadata)?;
    let modified = source
        .modified_ms
        .as_deref()
        .map(|value| {
            rpc::decimal(value)
                .and_then(|value| i64::try_from(value).ok())
                .ok_or_else(bad_metadata)
        })
        .transpose()?;
    Ok((size, modified))
}

async fn receive_download<S: AsyncRead + AsyncWrite + Unpin>(
    client: &mut Client<S>,
    handle: Handle,
    request: &CheckpointedDownload<'_>,
    sink: &mut DownloadWriter<'_, '_, '_>,
) -> Result<u64, CheckpointedDownloadError> {
    use CheckpointedDownloadError::{Authority, Files};
    (request.current)().map_err(|_| Authority)?;
    // The rooted client bounds each network exchange and each sink write.
    // Native job lifetime and authority govern the complete transfer.
    let bytes = client
        .download_readable_handle_from(handle, sink.written, sink)
        .await
        .map_err(Files)?;
    tokio::time::timeout(DEADLINE, sink.shutdown())
        .await
        .map_err(|_| Files(file_client::Error::Deadline))?
        .map_err(|error| Files(file_client::Error::LocalIo(error.kind())))?;
    if bytes != sink.prefix.total || sink.written != bytes {
        return Err(CheckpointedDownloadError::SourceChanged);
    }
    client.check_current().map_err(Files)?;
    (request.current)().map_err(|_| Authority)?;
    Ok(bytes)
}

async fn record_download(
    checkpoint: &mut dyn DownloadCheckpoint,
    event: DownloadCheckpointEvent,
) -> Result<(), CheckpointedDownloadError> {
    use CheckpointedDownloadError::Checkpoint;
    tokio::time::timeout(DEADLINE, async { checkpoint.record(event).await })
        .await
        .map_err(|_| Checkpoint(DownloadCheckpointError))?
        .map_err(Checkpoint)
}

struct DownloadWriter<'a, 'b, 'c> {
    output: &'a mut Output,
    progress: Option<DownloadProgress<'b>>,
    prefix: SavedDownload,
    written: u64,
    tracks_prefix: bool,
    last_checkpoint: Instant,
    hash: Sha256,
    checkpoint: &'c mut dyn DownloadCheckpoint,
    persistence_failed: &'a mut bool,
}
impl DownloadWriter<'_, '_, '_> {
    fn report(&mut self) -> io::Result<()> {
        if let Some(progress) = &mut self.progress {
            progress(self.written, self.prefix.total)?;
        }
        Ok(())
    }

    fn checkpoint(&mut self, finish: bool) -> io::Result<()> {
        if !self.tracks_prefix || self.written == self.prefix.offset {
            return Ok(());
        }
        let due = finish
            || self.prefix.offset == 0
            || self.written - self.prefix.offset >= PREFIX_BYTES
            || self.last_checkpoint.elapsed() >= PREFIX_INTERVAL;
        if !due {
            return Ok(());
        }
        self.output.sync_prefix(self.written)?;
        self.prefix.offset = self.written;
        self.prefix.prefix_sha256 = self.hash.clone().finalize().into();
        if self.checkpoint.record_prefix(self.prefix.clone()).is_err() {
            *self.persistence_failed = true;
            return Err(io::ErrorKind::Other.into());
        }
        self.last_checkpoint = Instant::now();
        Ok(())
    }
}
impl AsyncWrite for DownloadWriter<'_, '_, '_> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.report()?;
        if bytes.len() as u64 > self.prefix.total.saturating_sub(self.written) {
            return Poll::Ready(Err(io::ErrorKind::FileTooLarge.into()));
        }
        let count = std::task::ready!(Pin::new(&mut *self.output).poll_write(cx, bytes))?;
        if self.tracks_prefix {
            self.hash.update(&bytes[..count]);
        }
        self.written += count as u64;
        // Do not release a due write to the network loop before its prefix is
        // synced and recorded. No second chunk is needed for the first prefix.
        self.checkpoint(false)?;
        Poll::Ready(Ok(count))
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.report()?;
        self.checkpoint(true)?;
        Pin::new(&mut *self.output).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.report()?;
        self.checkpoint(true)?;
        Pin::new(&mut *self.output).poll_shutdown(cx)
    }
}
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::host_files::{local_download_queue::Destinations, local_root::Root};
    use festerm_tunnel_bridge::{file_protocol as rpc, protocol::Target, wire};
    use std::{
        path::Path,
        sync::{Arc, Mutex},
    };
    use tokio::io::DuplexStream;
    use tokio_util::sync::CancellationToken;

    async fn reply(stream: &mut DuplexStream, id: u32, result: rpc::Result) {
        let bytes = serde_json::to_vec(&rpc::Response {
            id,
            result: Some(result),
            error: None,
            recovery_path: None,
        })
        .unwrap();
        wire::write_frame(stream, rpc::RESPONSE, &bytes)
            .await
            .unwrap();
    }

    async fn request(stream: &mut DuplexStream) -> rpc::Request {
        let (kind, bytes) = wire::read_frame(stream).await.unwrap();
        assert_eq!(kind, rpc::REQUEST);
        serde_json::from_slice(&bytes).unwrap()
    }

    struct Journal<'a> {
        replace: Option<&'a Path>,
        events: Vec<UploadCheckpointEvent>,
    }
    impl UploadCheckpoint for Journal<'_> {
        fn record(&mut self, event: UploadCheckpointEvent) -> UploadCheckpointFuture<'_> {
            Box::pin(async move {
                self.events.push(event);
                if event == UploadCheckpointEvent::BeforeFinish {
                    if let Some(path) = self.replace {
                        std::fs::rename(path, path.with_extension("original")).unwrap();
                        std::fs::write(path, b"new").unwrap();
                    }
                }
                Ok(())
            })
        }
    }

    #[tokio::test]
    async fn detached_upload_reports_acknowledged_bytes_and_fences_changed_source_before_finish() {
        for replace in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let path = root.path().join("source");
            std::fs::write(&path, b"old").unwrap();
            let expected_source =
                LocalSource::capture(&std::fs::File::open(&path).unwrap()).unwrap();
            let sources = Sources::new(Root::open(root.path()).unwrap(), Arc::new(|| Ok(())));
            let (stream, mut peer) = tokio::io::duplex(8192);
            let progress = Arc::new(Mutex::new(Vec::new()));
            let observed = progress.clone();
            let server = tokio::spawn(async move {
                assert_eq!(wire::read_frame(&mut peer).await.unwrap().0, rpc::OPEN);
                reply(
                    &mut peer,
                    0,
                    rpc::Result::Ready {
                        capabilities: rpc::Capabilities {
                            version: rpc::VERSION,
                            write: true,
                            chunk_limit: rpc::CHUNK_LIMIT,
                            page_limit: rpc::PAGE_LIMIT,
                            handle_limit: rpc::HANDLE_LIMIT,
                        },
                    },
                )
                .await;
                let begin = request(&mut peer).await;
                assert!(
                    matches!(begin.operation, rpc::Operation::BeginUpload { path, size, expected: None } if path == "/destination" && size == "3")
                );
                reply(&mut peer, begin.id, rpc::Result::Upload { handle: 1 }).await;
                let write = request(&mut peer).await;
                assert!(
                    matches!(write.operation, rpc::Operation::Write { handle: 1, offset, length: 3 } if offset == "0")
                );
                let (kind, data) = wire::read_frame(&mut peer).await.unwrap();
                assert_eq!(kind, rpc::DATA);
                assert_eq!(&data[..4], &write.id.to_be_bytes());
                assert_eq!(&data[4..], b"old");
                assert_eq!(*observed.lock().unwrap(), [0]);
                reply(
                    &mut peer,
                    write.id,
                    rpc::Result::Written { offset: "3".into() },
                )
                .await;
                if replace {
                    assert!(
                        wire::read_frame(&mut peer).await.is_err(),
                        "a changed source must never send Finish"
                    );
                } else {
                    let finish = request(&mut peer).await;
                    assert!(matches!(
                        finish.operation,
                        rpc::Operation::FinishUpload { handle: 1 }
                    ));
                    reply(
                        &mut peer,
                        finish.id,
                        rpc::Result::Finished { size: "3".into() },
                    )
                    .await;
                }
            });
            let mut client = Client::open(
                stream,
                Target {
                    name: "mobile-upload-checkpoints".into(),
                    pid: std::process::id(),
                    generation: "1".into(),
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
            let mut journal = Journal {
                replace: replace.then_some(path.as_path()),
                events: Vec::new(),
            };
            let result = upload_checkpointed(
                &mut client,
                &sources,
                CheckpointedUpload {
                    relative: "source",
                    destination: "/destination",
                    expected: None,
                    expected_source,
                },
                &mut journal,
                Some(&mut |bytes| {
                    progress.lock().unwrap().push(bytes);
                    Ok(())
                }),
            )
            .await;
            assert_eq!(*progress.lock().unwrap(), [0, 3]);
            if replace {
                assert!(matches!(
                    result,
                    Err(CheckpointedUploadError::Source(
                        SftpSessionError::LocalUploadSourceUnavailable { .. }
                    ))
                ));
                assert_eq!(
                    journal.events.last(),
                    Some(&UploadCheckpointEvent::BeforeFinish)
                );
            } else {
                assert_eq!(result.unwrap(), 3);
                assert_eq!(
                    journal.events.last(),
                    Some(&UploadCheckpointEvent::FinishAcknowledged { size: 3 })
                );
            }
            let admitted = sources.admit("source").unwrap();
            sources.release(&admitted);
            server.await.unwrap();
        }
    }

    #[tokio::test(start_paused = true)]
    async fn detached_download_checkpoints_no_clobber_and_crosses_foreground_limits() {
        use std::{
            os::unix::fs::PermissionsExt,
            sync::atomic::{AtomicBool, Ordering},
        };
        use DownloadCheckpointEvent::{
            BeforePublish, BeforeStage, Published, Refused, StageCreated, StageRemoved, Uncertain,
        };

        #[derive(Clone, Copy, PartialEq)]
        enum Cut {
            Registration,
            Publication,
        }

        struct DownloadJournal<'a> {
            destination: &'a Path,
            events: Vec<DownloadCheckpointEvent>,
            prefixes: Vec<SavedDownload>,
            tracks_prefix: bool,
            collide: bool,
            fail_settlement: bool,
            cut: Option<Cut>,
            current: &'a AtomicBool,
        }
        impl DownloadCheckpoint for DownloadJournal<'_> {
            fn record(&mut self, event: DownloadCheckpointEvent) -> DownloadCheckpointFuture<'_> {
                Box::pin(async move {
                    if event == BeforeStage {
                        assert_eq!(
                            std::fs::read_dir(self.destination.parent().unwrap())
                                .unwrap()
                                .count(),
                            0
                        );
                    }
                    if let StageCreated(stage) = &event {
                        let metadata =
                            std::fs::metadata(self.destination.with_file_name(&stage.name))
                                .unwrap();
                        assert_eq!(metadata.len(), 0);
                        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
                        if self.cut == Some(Cut::Registration) {
                            self.current.store(false, Ordering::Release);
                            self.events.push(event);
                            return Err(DownloadCheckpointError);
                        }
                    }
                    if let StageRemoved(stage) = &event {
                        assert!(!self.destination.with_file_name(&stage.name).exists());
                    }
                    if event == BeforePublish {
                        assert!(!self.destination.exists());
                        if self.collide {
                            std::fs::write(self.destination, b"other").unwrap();
                        }
                        if self.cut == Some(Cut::Publication) {
                            self.current.store(false, Ordering::Release);
                        }
                    }
                    if self.fail_settlement && matches!(event, Published { .. }) {
                        self.events.push(event);
                        return Err(DownloadCheckpointError);
                    }
                    self.events.push(event);
                    Ok(())
                })
            }

            fn tracks_prefix(&self) -> bool {
                self.tracks_prefix
            }

            fn record_prefix(
                &mut self,
                prefix: SavedDownload,
            ) -> Result<(), DownloadCheckpointError> {
                assert_eq!(
                    std::fs::metadata(self.destination.with_file_name(&prefix.stage.name))
                        .unwrap()
                        .len(),
                    prefix.offset
                );
                self.prefixes.push(prefix);
                Ok(())
            }

            fn retain_partial(&self, _: &LocalStage) -> bool {
                !self.prefixes.is_empty()
            }
        }

        for (collide, fail_settlement, slow, source_changed, disconnect, tracks_prefix, cut) in [
            (false, false, false, false, false, true, None),
            (true, false, false, false, false, true, None),
            (false, true, false, false, false, true, None),
            (false, false, true, false, false, true, None),
            (false, false, false, true, false, true, None),
            (false, false, true, false, true, true, None),
            (false, false, false, false, false, false, None),
            (
                false,
                false,
                false,
                false,
                false,
                false,
                Some(Cut::Registration),
            ),
            (
                false,
                false,
                false,
                false,
                false,
                false,
                Some(Cut::Publication),
            ),
        ] {
            let size = if slow { 16 * 1024 * 1024 + 3 } else { 3 };
            let temp = tempfile::tempdir().unwrap();
            let root = Root::open(temp.path()).unwrap();
            let output = root.root().join("download");
            let authorized = Arc::new(AtomicBool::new(true));
            let current = Arc::new({
                let authorized = authorized.clone();
                move || {
                    if authorized.load(Ordering::Acquire) {
                        Ok(())
                    } else {
                        Err(SftpError::Cancelled)
                    }
                }
            });
            let destinations =
                Destinations::new(root.clone(), current.clone(), CancellationToken::new());
            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                assert_eq!(wire::read_frame(&mut peer).await.unwrap().0, rpc::OPEN);
                reply(
                    &mut peer,
                    0,
                    rpc::Result::Ready {
                        capabilities: rpc::Capabilities {
                            version: rpc::VERSION,
                            write: false,
                            chunk_limit: rpc::CHUNK_LIMIT,
                            page_limit: rpc::PAGE_LIMIT,
                            handle_limit: rpc::HANDLE_LIMIT,
                        },
                    },
                )
                .await;
                let metadata = rpc::Metadata {
                    kind: rpc::Kind::File,
                    size: size.to_string(),
                    modified_ms: None,
                };
                let stat = request(&mut peer).await;
                assert!(
                    matches!(stat.operation, rpc::Operation::Stat { path } if path == "/download")
                );
                reply(
                    &mut peer,
                    stat.id,
                    rpc::Result::Stat {
                        metadata: metadata.clone(),
                    },
                )
                .await;
                if source_changed {
                    assert!(
                        wire::read_frame(&mut peer).await.is_err(),
                        "a changed source must never be opened"
                    );
                    return;
                }
                let read = request(&mut peer).await;
                assert!(
                    matches!(read.operation, rpc::Operation::OpenRead { path } if path == "/download")
                );
                reply(
                    &mut peer,
                    read.id,
                    rpc::Result::File {
                        handle: 1,
                        metadata,
                    },
                )
                .await;
                if cut == Some(Cut::Registration) {
                    assert!(wire::read_frame(&mut peer).await.is_err());
                    return;
                }
                let mut offset = 0;
                while offset < size {
                    let chunk = request(&mut peer).await;
                    assert!(
                        matches!(chunk.operation, rpc::Operation::Read { handle: 1, offset: ref got, length } if got == &offset.to_string() && length as usize == rpc::CHUNK_LIMIT)
                    );
                    if slow && offset < 2 * rpc::CHUNK_LIMIT as u64 {
                        // Each read receives a reply inside its own deadline.
                        tokio::time::advance(Duration::from_secs(20)).await;
                    }
                    let length = (size - offset).min(rpc::CHUNK_LIMIT as u64);
                    reply(
                        &mut peer,
                        chunk.id,
                        rpc::Result::Read {
                            offset: offset.to_string(),
                            length: length as u32,
                            eof: offset + length == size,
                        },
                    )
                    .await;
                    let mut data = chunk.id.to_be_bytes().to_vec();
                    if slow {
                        data.resize(data.len() + length as usize, b'x');
                    } else {
                        data.extend_from_slice(b"new");
                    }
                    wire::write_frame(&mut peer, rpc::DATA, &data)
                        .await
                        .unwrap();
                    if disconnect {
                        return;
                    }
                    offset += length;
                }
                let close = request(&mut peer).await;
                assert!(matches!(
                    close.operation,
                    rpc::Operation::Close { handle: 1 }
                ));
                reply(&mut peer, close.id, rpc::Result::Closed).await;
            });
            let mut client = Client::open(
                stream,
                Target {
                    name: "mobile-download-checkpoints".into(),
                    pid: std::process::id(),
                    generation: "1".into(),
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
            let mut journal = DownloadJournal {
                destination: &output,
                events: Vec::new(),
                prefixes: Vec::new(),
                tracks_prefix,
                collide,
                fail_settlement,
                cut,
                current: &authorized,
            };
            let started = tokio::time::Instant::now();
            let mut reported = Vec::new();
            let result = download_checkpointed(
                &mut client,
                &destinations,
                CheckpointedDownload {
                    source: "/download",
                    expected_size: source_changed.then_some(size + 1),
                    resume: None,
                    destination: &output,
                    expected_local: {
                        let identity = crate::transfer_jobs::LocalIdentity::capture(
                            &root.directory().unwrap(),
                        )
                        .unwrap();
                        (identity, identity)
                    },
                    current: &*current,
                },
                &mut journal,
                Some(&mut |done, total| {
                    reported.push((done, total));
                    Ok(())
                }),
            )
            .await;
            if let Some(cut) = cut {
                let (stage, expected_contents) = match cut {
                    Cut::Registration => {
                        assert!(matches!(
                            result,
                            Err(CheckpointedDownloadError::Checkpoint(_))
                        ));
                        let [BeforeStage, StageCreated(stage)] = journal.events.as_slice() else {
                            panic!("registration cut must leave stage custody unsettled");
                        };
                        (stage, b"".as_slice())
                    }
                    Cut::Publication => {
                        assert!(matches!(
                            result,
                            Err(CheckpointedDownloadError::PublicationUncertain)
                        ));
                        let [BeforeStage, StageCreated(stage), BeforePublish, Uncertain] =
                            journal.events.as_slice()
                        else {
                            panic!("publication cut must leave uncertainty and stage custody");
                        };
                        (stage, b"new".as_slice())
                    }
                };
                let partial = output.with_file_name(&stage.name);
                assert_eq!(std::fs::read(&partial).unwrap(), expected_contents);
                assert_eq!(
                    crate::transfer_jobs::LocalIdentity::capture(
                        &std::fs::File::open(partial).unwrap()
                    )
                    .unwrap(),
                    stage.identity
                );
                assert!(!output.exists());
                drop(client);
                server.await.unwrap();
                continue;
            }
            if source_changed {
                assert!(reported.is_empty());
                assert!(matches!(
                    result,
                    Err(CheckpointedDownloadError::SourceChanged)
                ));
                assert!(journal.events.is_empty());
                assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 0);
                drop(client);
                server.await.unwrap();
                continue;
            }
            if disconnect {
                assert!(matches!(result, Err(CheckpointedDownloadError::Files(_))));
                assert!(!output.exists());
                let [prefix] = journal.prefixes.as_slice() else {
                    panic!("the first chunk should be durable even without a second chunk");
                };
                assert_eq!(prefix.offset, rpc::CHUNK_LIMIT as u64);
                let partial = output.with_file_name(&prefix.stage.name);
                let partial_file = std::fs::File::open(&partial).unwrap();
                assert_eq!(
                    crate::transfer_jobs::LocalIdentity::capture(&partial_file).unwrap(),
                    prefix.stage.identity
                );
                assert_eq!(
                    std::fs::read(partial).unwrap(),
                    vec![b'x'; rpc::CHUNK_LIMIT]
                );
                assert!(matches!(
                    journal.events.as_slice(),
                    [BeforeStage, StageCreated(stage)] if stage == &prefix.stage
                ));
                server.await.unwrap();
                continue;
            }
            assert_eq!(reported.first(), Some(&(0, size)));
            assert_eq!(reported.last(), Some(&(size, size)));
            if tracks_prefix {
                assert_eq!(journal.prefixes.last().unwrap().offset, size);
                assert!(journal
                    .prefixes
                    .windows(2)
                    .all(|w| w[0].offset < w[1].offset));
            } else {
                assert!(journal.prefixes.is_empty());
            }
            let contents = std::fs::read(&output).unwrap();
            if collide {
                assert!(matches!(
                    result,
                    Err(CheckpointedDownloadError::Destination(
                        SftpSessionError::DestinationExists { .. }
                    ))
                ));
                assert!(
                    matches!(journal.events.as_slice(), [BeforeStage, StageCreated(created), BeforePublish, StageRemoved(removed), Refused] if created == removed)
                );
                assert_eq!(contents, b"other");
            } else {
                if fail_settlement {
                    assert!(matches!(
                        result,
                        Err(CheckpointedDownloadError::PublicationUncertain)
                    ));
                } else {
                    assert_eq!(result.unwrap(), size);
                }
                assert!(matches!(
                    journal.events.as_slice(),
                    [BeforeStage, StageCreated(_), BeforePublish, Published { size: published }] if *published == size
                ));
                if slow {
                    assert!(started.elapsed() >= Duration::from_secs(40));
                    assert_eq!(contents.len() as u64, size);
                    assert!(contents.iter().all(|&byte| byte == b'x'));
                } else {
                    assert_eq!(contents, b"new");
                }
                assert_eq!(
                    std::fs::metadata(&output).unwrap().permissions().mode() & 0o777,
                    0o600
                );
            }
            assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 1);
            server.await.unwrap();
        }
    }

    #[tokio::test]
    async fn resume_keeps_exact_stage_appends_suffix_and_never_resets_on_prefix_mismatch() {
        #[derive(Default)]
        struct Journal {
            events: Vec<DownloadCheckpointEvent>,
            prefixes: Vec<SavedDownload>,
        }
        impl DownloadCheckpoint for Journal {
            fn record(&mut self, event: DownloadCheckpointEvent) -> DownloadCheckpointFuture<'_> {
                self.events.push(event);
                Box::pin(std::future::ready(Ok(())))
            }
            fn record_prefix(
                &mut self,
                prefix: SavedDownload,
            ) -> Result<(), DownloadCheckpointError> {
                self.prefixes.push(prefix);
                Ok(())
            }
            fn retain_partial(&self, _: &LocalStage) -> bool {
                true
            }
        }

        let payload = b"g3f8ttV2m";
        let prefix_len = 4;
        for remote_matches in [true, false] {
            let temp = tempfile::tempdir().unwrap();
            let root = Root::open(temp.path()).unwrap();
            let output = root.root().join("download");
            let current = Arc::new(|| Ok(()));
            let destinations =
                Destinations::new(root.clone(), current.clone(), CancellationToken::new());
            let root_file = root.directory().unwrap();
            let identity = crate::transfer_jobs::LocalIdentity::capture(&root_file).unwrap();
            let name = format!(
                ".festerm-{}.part",
                festerm_mobile_profiles::ProfileId::generate()
            );
            let path = root.root().join(&name);
            let mut file =
                festerm_unix_security::open_private_file(&root_file, Path::new(&name), true)
                    .unwrap();
            std::io::Write::write_all(&mut file, b"g3f8xx").unwrap();
            file.sync_all().unwrap();
            let stage = LocalStage {
                name,
                identity: crate::transfer_jobs::LocalIdentity::capture(&file).unwrap(),
            };
            let saved = SavedDownload {
                stage: stage.clone(),
                offset: prefix_len,
                total: payload.len() as u64,
                modified: Some(51),
                prefix_sha256: Sha256::digest(&payload[..prefix_len as usize]).into(),
            };

            let (stream, mut peer) = tokio::io::duplex(8192);
            let server = tokio::spawn(async move {
                assert_eq!(wire::read_frame(&mut peer).await.unwrap().0, rpc::OPEN);
                reply(
                    &mut peer,
                    0,
                    rpc::Result::Ready {
                        capabilities: rpc::Capabilities {
                            version: rpc::VERSION,
                            write: false,
                            chunk_limit: rpc::CHUNK_LIMIT,
                            page_limit: rpc::PAGE_LIMIT,
                            handle_limit: rpc::HANDLE_LIMIT,
                        },
                    },
                )
                .await;
                let metadata = rpc::Metadata {
                    kind: rpc::Kind::File,
                    size: payload.len().to_string(),
                    modified_ms: Some("51".into()),
                };
                let stat = request(&mut peer).await;
                assert!(matches!(stat.operation, rpc::Operation::Stat { .. }));
                reply(
                    &mut peer,
                    stat.id,
                    rpc::Result::Stat {
                        metadata: metadata.clone(),
                    },
                )
                .await;
                let open = request(&mut peer).await;
                assert!(matches!(open.operation, rpc::Operation::OpenRead { .. }));
                reply(
                    &mut peer,
                    open.id,
                    rpc::Result::File {
                        handle: 7,
                        metadata,
                    },
                )
                .await;

                let verify = request(&mut peer).await;
                assert!(matches!(
                    verify.operation,
                    rpc::Operation::Read { handle: 7, ref offset, length }
                        if offset == "0" && length == prefix_len as u32
                ));
                send_chunk(
                    &mut peer,
                    verify.id,
                    0,
                    if remote_matches {
                        &payload[..prefix_len as usize]
                    } else {
                        b"lost"
                    },
                    false,
                )
                .await;
                if remote_matches {
                    let suffix = request(&mut peer).await;
                    assert!(
                        matches!(suffix.operation, rpc::Operation::Read { handle: 7, ref offset, .. } if offset == "4")
                    );
                    send_chunk(
                        &mut peer,
                        suffix.id,
                        prefix_len,
                        &payload[prefix_len as usize..],
                        true,
                    )
                    .await;
                }
                let close = request(&mut peer).await;
                assert!(matches!(
                    close.operation,
                    rpc::Operation::Close { handle: 7 }
                ));
                reply(&mut peer, close.id, rpc::Result::Closed).await;
            });
            let mut client = Client::open(
                stream,
                Target {
                    name: "held-resume".into(),
                    pid: std::process::id(),
                    generation: "1".into(),
                },
                CancellationToken::new(),
            )
            .await
            .unwrap();
            let mut journal = Journal::default();
            let mut progress = Vec::new();
            let result = download_checkpointed(
                &mut client,
                &destinations,
                CheckpointedDownload {
                    source: "/download",
                    expected_size: Some(payload.len() as u64),
                    resume: Some(&saved),
                    destination: &output,
                    expected_local: (identity, identity),
                    current: &*current,
                },
                &mut journal,
                Some(&mut |done, total| {
                    progress.push((done, total));
                    Ok(())
                }),
            )
            .await;
            if remote_matches {
                assert_eq!(result.unwrap(), payload.len() as u64);
                assert_eq!(std::fs::read(&output).unwrap(), payload);
                assert_eq!(
                    crate::transfer_jobs::LocalIdentity::capture(
                        &std::fs::File::open(&output).unwrap()
                    )
                    .unwrap(),
                    stage.identity
                );
                assert!(!path.exists());
                assert_eq!(progress.first(), Some(&(prefix_len, payload.len() as u64)));
                assert!(
                    matches!(journal.events.as_slice(), [DownloadCheckpointEvent::StageAdopted(adopted), DownloadCheckpointEvent::BeforePublish, DownloadCheckpointEvent::Published { size }] if adopted == &saved && *size == payload.len() as u64)
                );
                let end = journal.prefixes.last().unwrap();
                assert_eq!(end.offset, payload.len() as u64);
                assert_eq!(end.prefix_sha256, <[u8; 32]>::from(Sha256::digest(payload)));
            } else {
                assert!(matches!(
                    result,
                    Err(CheckpointedDownloadError::Files(
                        file_client::Error::Remote {
                            code: rpc::ErrorCode::Conflict,
                            ..
                        }
                    ))
                ));
                assert!(journal.events.is_empty());
                assert!(journal.prefixes.is_empty());
                assert!(progress.is_empty());
                assert!(!output.exists());
                assert_eq!(std::fs::read(&path).unwrap(), b"g3f8xx");
            }
            server.await.unwrap();
        }
    }

    async fn send_chunk(peer: &mut DuplexStream, id: u32, offset: u64, data: &[u8], eof: bool) {
        reply(
            peer,
            id,
            rpc::Result::Read {
                offset: offset.to_string(),
                length: data.len() as u32,
                eof,
            },
        )
        .await;
        let mut bytes = id.to_be_bytes().to_vec();
        bytes.extend_from_slice(data);
        wire::write_frame(peer, rpc::DATA, &bytes).await.unwrap();
    }
}
