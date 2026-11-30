//! One detached Files upload attempt with its own observer and retained source.
use super::super::{local_download_queue::Destinations, local_upload::Sources, DEADLINE};
use crate::transfer_jobs::{LocalSource, LocalStage};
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
use std::{
    future::Future,
    io,
    path::{Path, PathBuf},
    pin::Pin,
    task::{Context, Poll},
    time::{Duration, UNIX_EPOCH},
};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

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

/// Downloads from byte zero into a new stage admitted by the retained local
/// publisher. The destination has create-only semantics, including after a
/// collision or a previously interrupted attempt.
pub(in crate::host_files) async fn download_checkpointed<S: AsyncRead + AsyncWrite + Unpin>(
    client: &mut Client<S>,
    destinations: &Destinations,
    request: CheckpointedDownload<'_>,
    checkpoint: &mut dyn DownloadCheckpoint,
    mut progress: Option<DownloadProgress<'_>>,
) -> Result<u64, CheckpointedDownloadError> {
    use CheckpointedDownloadError::{Authority, Cleanup, Destination, Files, PublicationUncertain};
    use DownloadCheckpointEvent::{
        BeforePublish, BeforeStage, Published, Refused, StageCreated, StageRemoved, Uncertain,
    };
    (request.current)().map_err(|_| Authority)?;
    let source = client
        .stat_readable_path(request.source)
        .await
        .map_err(Files)?
        .metadata;
    let size = rpc::decimal(&source.size).ok_or(Files(file_client::Error::Protocol))?;
    if request
        .expected_size
        .is_some_and(|expected| expected != size)
    {
        return Err(CheckpointedDownloadError::SourceChanged);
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
    if let Some(progress) = progress.as_mut() {
        progress(0, size).map_err(|error| Files(file_client::Error::LocalIo(error.kind())))?;
    }
    record_download(checkpoint, BeforeStage).await?;
    let (mut output, stage) = destinations
        .create_checkpointed(request.destination, size, request.expected_local)
        .map_err(Destination)?;
    let mut stage_recorded = false;
    let mut armed = false;
    let mut result = async {
        record_download(checkpoint, StageCreated(stage.clone())).await?;
        stage_recorded = true;
        let bytes = receive_download(client, &request, output.as_mut(), progress, size).await?;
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
    let cleanup = output.cleanup();
    let refused = matches!(
        &result,
        Err(Destination(SftpSessionError::DestinationExists { .. }))
    );
    if stage_recorded && result.is_err() && (!armed || refused) && cleanup.is_ok() {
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

async fn receive_download<S: AsyncRead + AsyncWrite + Unpin>(
    client: &mut Client<S>,
    request: &CheckpointedDownload<'_>,
    output: &mut dyn LocalDownloadFile,
    progress: Option<DownloadProgress<'_>>,
    size: u64,
) -> Result<u64, CheckpointedDownloadError> {
    use CheckpointedDownloadError::{Authority, Files};
    (request.current)().map_err(|_| Authority)?;
    let mut sink = DownloadWriter {
        output,
        progress,
        size,
        written: 0,
    };
    // The rooted client bounds each network exchange and each sink write.
    // Native job lifetime and authority govern the complete transfer.
    let bytes = client
        .download_readable_path_batched(request.source, &mut sink)
        .await
        .map_err(Files)?;
    tokio::time::timeout(DEADLINE, sink.shutdown())
        .await
        .map_err(|_| Files(file_client::Error::Deadline))?
        .map_err(|error| Files(file_client::Error::LocalIo(error.kind())))?;
    if bytes != size {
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

struct DownloadWriter<'a, 'b> {
    output: &'a mut dyn LocalDownloadFile,
    progress: Option<DownloadProgress<'b>>,
    size: u64,
    written: u64,
}
impl DownloadWriter<'_, '_> {
    fn report(&mut self) -> io::Result<()> {
        if let Some(progress) = &mut self.progress {
            progress(self.written, self.size)?;
        }
        Ok(())
    }
}
impl AsyncWrite for DownloadWriter<'_, '_> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.report()?;
        if bytes.len() as u64 > self.size.saturating_sub(self.written) {
            return Poll::Ready(Err(io::ErrorKind::FileTooLarge.into()));
        }
        let count = std::task::ready!(Pin::new(&mut *self.output).poll_write(cx, bytes))?;
        self.written += count as u64;
        Poll::Ready(Ok(count))
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.report()?;
        Pin::new(&mut *self.output).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.report()?;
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
        use std::os::unix::fs::PermissionsExt;
        use DownloadCheckpointEvent::{
            BeforePublish, BeforeStage, Published, Refused, StageCreated, StageRemoved,
        };

        struct DownloadJournal<'a> {
            destination: &'a Path,
            events: Vec<DownloadCheckpointEvent>,
            collide: bool,
            fail_settlement: bool,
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
                    }
                    if let StageRemoved(stage) = &event {
                        assert!(!self.destination.with_file_name(&stage.name).exists());
                    }
                    if event == BeforePublish {
                        assert!(!self.destination.exists());
                        if self.collide {
                            std::fs::write(self.destination, b"other").unwrap();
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
        }

        for (collide, fail_settlement, slow, source_changed) in [
            (false, false, false, false),
            (true, false, false, false),
            (false, true, false, false),
            (false, false, true, false),
            (false, false, false, true),
        ] {
            let size = if slow { 16 * 1024 * 1024 + 3 } else { 3 };
            let temp = tempfile::tempdir().unwrap();
            let root = Root::open(temp.path()).unwrap();
            let output = root.root().join("download");
            let current = Arc::new(|| Ok(()));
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
                collide,
                fail_settlement,
            };
            let started = tokio::time::Instant::now();
            let mut reported = Vec::new();
            let result = download_checkpointed(
                &mut client,
                &destinations,
                CheckpointedDownload {
                    source: "/download",
                    expected_size: source_changed.then_some(size + 1),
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
            assert_eq!(reported.first(), Some(&(0, size)));
            assert_eq!(reported.last(), Some(&(size, size)));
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
}
