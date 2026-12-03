use super::*;
use festerm_core::Dimensions;
use festerm_host_protocol::{
    Budgets, Capabilities, ContractError, GenerationId, HostId, LogicalSessionId, Refusal,
};
use tokio::io::duplex;

// Private compact-codec proof only; no production caller or policy change.
#[path = "host_terminal_compact_tests.rs"]
mod compact_tests;

fn binding() -> Binding {
    Binding::new(
        HostId::new(),
        "owned-account".into(),
        "owned-endpoint".into(),
    )
    .unwrap()
}
fn target() -> HostTarget {
    HostTarget {
        logical: LogicalSessionId::new(),
        generation: GenerationId::new(9).unwrap(),
    }
}
fn permit() -> ConnectionPermit {
    ConnectionPermit::reserve(&Budgets::default()).unwrap()
}

async fn handshake(
    peer: &mut tokio::io::DuplexStream,
    permit: &ConnectionPermit,
) -> Envelope<Request> {
    let hello = read_frame(peer, permit, true).await.unwrap();
    assert_eq!(hello.kind, HOST_REQUEST);
    let hello: Envelope<Request> = festerm_host_protocol::decode(&hello.bytes).unwrap();
    assert!(matches!(hello.body, Request::Capabilities {}));
    write_contract(
        peer,
        permit,
        HOST_REPLY,
        &Envelope::new(
            hello.host,
            hello.operation,
            Response::Capabilities {
                capabilities: Capabilities {
                    attach: true,
                    detach: true,
                    ..Capabilities::default()
                },
            },
        ),
    )
    .await
    .unwrap();
    let request = read_frame(peer, permit, true).await.unwrap();
    let request: Envelope<Request> = festerm_host_protocol::decode(&request.bytes).unwrap();
    assert!(matches!(request.body, Request::Attach { .. }));
    let mut terminal = Terminal::new(Dimensions::new(80, 24).unwrap()).unwrap();
    terminal.ingest(b"owned recovery");
    let bytes = encode_snapshot_bounded(&terminal.recovery_clone(), HOST_SNAPSHOT_LIMIT).unwrap();
    write(peer, SNAPSHOT, &bytes).await.unwrap();
    request
}

fn attached(request: &Envelope<Request>) -> Envelope<Response> {
    let Request::Attach {
        target, attachment, ..
    } = &request.body
    else {
        unreachable!()
    };
    Envelope::new(
        request.host.clone(),
        request.operation.clone(),
        Response::Attached {
            target: target.clone(),
            attachment: attachment.clone(),
            lease: None,
        },
    )
}

#[tokio::test]
async fn frontend_adoption_waits_for_confirmed_attachment_then_full_duplex_never_replays_input() {
    let (stream, mut peer) = duplex(4096);
    let server = tokio::spawn(async move {
        let permit = permit();
        let request = handshake(&mut peer, &permit).await;
        let adopted = read_frame(&mut peer, &permit, true).await.unwrap();
        assert_eq!(adopted.kind, ADOPTED);
        assert!(
            tokio::time::timeout(Duration::from_millis(20), peer.read_u8())
                .await
                .is_err()
        );
        write_contract(&mut peer, &permit, HOST_REPLY, &attached(&request))
            .await
            .unwrap();
        let input = read_frame(&mut peer, &permit, true).await.unwrap();
        assert_eq!(
            (input.kind, input.bytes.as_slice()),
            (INPUT, b"one input".as_slice())
        );
        write(&mut peer, OUTPUT, b"one output").await.unwrap();
        let request = read_frame(&mut peer, &permit, true).await.unwrap();
        let request: Envelope<Request> = festerm_host_protocol::decode(&request.bytes).unwrap();
        let Request::Detach { target, .. } = request.body else {
            panic!("exact detach")
        };
        write_contract(
            &mut peer,
            &permit,
            HOST_REPLY,
            &Envelope::new(
                request.host,
                request.operation,
                Response::Detached { target },
            ),
        )
        .await
        .unwrap();
    });
    let cancel = CancellationToken::new();
    let mut pending = establish(
        stream,
        permit(),
        binding(),
        OperationId::new(),
        target(),
        AttachmentId::new(),
        false,
        &cancel,
    )
    .await
    .unwrap();
    assert!(pending
        .take_snapshot()
        .unwrap()
        .row_text(0)
        .unwrap()
        .contains("owned recovery"));
    let mut live = pending.adopt(&cancel).await.unwrap();
    assert_eq!(
        live.resize(festerm_session::TerminalSize::new(292, 64).unwrap())
            .await,
        Err(Error::Contract(ContractError::Limit))
    );
    let mut terminal = live.spawn().unwrap();
    terminal.input(b"one input").unwrap();
    let frame = terminal.next_event().await.unwrap();
    assert_eq!(
        (frame.kind(), frame.payload()),
        (OUTPUT, b"one output".as_slice())
    );
    drop(frame);
    let operation = terminal.request_detach().unwrap();
    assert_eq!(terminal.input(b"not replayed"), Err(Error::Closed));
    let frame = terminal.next_event().await.unwrap();
    let response: Envelope<Response> = festerm_host_protocol::decode(frame.payload()).unwrap();
    assert_eq!(response.operation, operation);
    assert!(matches!(response.body, Response::Detached { .. }));
    server.await.unwrap();
}

#[tokio::test]
async fn attachment_confirmation_refuses_foreign_generation_and_typed_uncertainty() {
    for uncertain in [false, true] {
        let (stream, mut peer) = duplex(4096);
        let server = tokio::spawn(async move {
            let permit = permit();
            let request = handshake(&mut peer, &permit).await;
            assert_eq!(
                read_frame(&mut peer, &permit, true).await.unwrap().kind,
                ADOPTED
            );
            let mut response = attached(&request);
            if uncertain {
                response.body = Response::Refused {
                    reason: Refusal::OutcomeUncertain,
                };
            } else if let Response::Attached { target, .. } = &mut response.body {
                target.generation = GenerationId::new(10).unwrap();
            }
            write_contract(&mut peer, &permit, HOST_REPLY, &response)
                .await
                .unwrap();
        });
        let cancel = CancellationToken::new();
        let mut pending = establish(
            stream,
            permit(),
            binding(),
            OperationId::new(),
            target(),
            AttachmentId::new(),
            false,
            &cancel,
        )
        .await
        .unwrap();
        pending.take_snapshot().unwrap();
        let result = pending.adopt(&cancel).await;
        assert!(matches!(
            (uncertain, result),
            (true, Err(Error::Refused(Refusal::OutcomeUncertain)))
                | (false, Err(Error::Contract(ContractError::Stale)))
        ));
        server.await.unwrap();
    }
}

#[tokio::test]
async fn terminal_rejects_legacy_file_frames_and_oversized_lengths_before_body_allocation() {
    for (kind, length, client) in [
        (HELLO, 1, true),
        (FILE_READ, 1, true),
        (HOST_REPLY, 1, true),
        (SNAPSHOT, (HOST_SNAPSHOT_LIMIT + 1) as u32, false),
        (INPUT, u32::MAX, true),
        (ADOPTED, 1, true),
        (RESIZE, 0, true),
    ] {
        let budgets = Budgets::default();
        let permit = ConnectionPermit::reserve(&budgets).unwrap();
        let (mut output, mut input) = duplex(5);
        output.write_u8(kind).await.unwrap();
        output.write_u32(length).await.unwrap();
        assert!(read_frame(&mut input, &permit, client).await.is_err());
        assert!(budgets
            .reserve(
                Resource::TerminalBytes,
                festerm_host_protocol::MAX_QUEUED_BYTES
            )
            .is_ok());
    }
    assert!(validate_length(HOST_REQUEST, 10).is_err());
    assert!(validate_length(HOST_REPLY, 10).is_err());
}

#[tokio::test]
async fn idle_terminal_reads_allow_silence_but_partial_frames_expire_and_release_bytes() {
    let budgets = Budgets::default();
    let permit = ConnectionPermit::reserve(&budgets).unwrap();
    let (mut output, mut input) = duplex(5);
    tokio::time::pause();
    let reader = tokio::spawn(async move { read_frame(&mut input, &permit, false).await });
    tokio::time::advance(Duration::from_secs(30)).await;
    assert!(!reader.is_finished());
    output.write_u8(OUTPUT).await.unwrap();
    output.write_u32(32).await.unwrap();
    tokio::task::yield_now().await;
    tokio::time::advance(DEADLINE + Duration::from_secs(1)).await;
    assert!(matches!(reader.await.unwrap(), Err(Error::Deadline)));
    assert!(budgets
        .reserve(
            Resource::TerminalBytes,
            festerm_host_protocol::MAX_QUEUED_BYTES
        )
        .is_ok());
}

#[tokio::test]
async fn queued_terminal_frames_retain_per_client_and_aggregate_byte_charges() {
    let budgets = Budgets::default();
    let permit = ConnectionPermit::reserve(&budgets).unwrap();
    let mut held = Vec::new();
    for _ in 0..MAX_BYTES_PER_CLIENT / CHUNK_LIMIT {
        let (mut output, mut input) = duplex(CHUNK_LIMIT + 5);
        output.write_u8(OUTPUT).await.unwrap();
        output.write_u32(CHUNK_LIMIT as u32).await.unwrap();
        output.write_all(&vec![b'x'; CHUNK_LIMIT]).await.unwrap();
        held.push(read_frame(&mut input, &permit, false).await.unwrap());
    }
    assert!(matches!(
        permit.reserve_terminal_bytes(1),
        Err(ContractError::Busy)
    ));
    let (mut output, mut input) = duplex(5);
    output.write_u8(OUTPUT).await.unwrap();
    output.write_u32(1).await.unwrap();
    assert!(matches!(
        read_frame(&mut input, &permit, false).await,
        Err(Error::Contract(ContractError::Busy))
    ));
    drop(held);
    assert!(permit.reserve_terminal_bytes(MAX_BYTES_PER_CLIENT).is_ok());
}

#[cfg(feature = "relay")]
#[tokio::test]
async fn abandoned_fair_turn_cannot_block_other_terminals() {
    use std::{future::Future, task::Poll};
    let scheduler = OutputScheduler::default();
    let cancel = CancellationToken::new();
    let first = ConnectionId::new();
    let second = ConnectionId::new();
    let mut abandoned = Box::pin(scheduler.turn(&first, &cancel));
    std::future::poll_fn(|cx| {
        assert!(abandoned.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    let next = scheduler.turn(&second, &cancel);
    tokio::pin!(next);
    std::future::poll_fn(|cx| {
        assert!(next.as_mut().poll(cx).is_pending());
        Poll::Ready(())
    })
    .await;
    drop(abandoned);
    tokio::time::timeout(Duration::from_secs(1), next)
        .await
        .unwrap()
        .unwrap();
    assert!(scheduler.0.ready.lock().unwrap().is_empty());
}

#[cfg(all(feature = "relay", unix))]
mod native_routes {
    use super::*;
    use crate::host_control::tests::{native_routes::NativeFixture, verified, Policy};
    use festerm_host_protocol::{Creation, Lifetime};
    use festerm_tunnel_client::host_control::ControlClient;
    use std::time::Instant;

    fn final_registry_empty(root: &std::path::Path) -> bool {
        match festerm_sessiond::list_running_sessions_in(root) {
            Ok(sessions) => sessions.is_empty(),
            Err(error)
                if error.to_string()
                    == format!(
                        "session registry unavailable (lock deadline 500 ms): {}",
                        fs2::lock_contended_error()
                    ) =>
            {
                false
            } // Unavailable is not absence; keep the original poll budget.
            Err(error) => panic!("native registry observation failed: {error}"),
        }
    }

    #[test]
    fn final_registry_observation_requires_empty_and_refuses_corruption() {
        use festerm_sessiond::private_storage as storage;
        let root = storage::private_test_directory();
        let directory = storage::private_directory(root.path(), false).unwrap();
        storage::write_new_private(
            &directory,
            std::path::Path::new("registry.json"),
            br#"{"sessions":{}}"#,
        )
        .unwrap();
        let held =
            storage::open_private_file(&directory, std::path::Path::new("registry.lock"), true)
                .unwrap();
        fs2::FileExt::try_lock_exclusive(&held).unwrap();
        assert!(
            !final_registry_empty(root.path()),
            "unavailable observation is not authoritative absence"
        );
        drop(held);
        assert!(final_registry_empty(root.path()));
        storage::replace_private(&directory, std::path::Path::new("registry.json"), b"broken")
            .unwrap();
        assert!(
            std::panic::catch_unwind(|| final_registry_empty(root.path())).is_err(),
            "non-contention errors must fail immediately rather than poll"
        );
    }

    async fn create<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
        fixture: &NativeFixture,
        control: &mut ControlClient<S>,
        creation: Creation,
    ) -> HostTarget {
        let operation = control.issue_operation().unwrap();
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let response = control
                .request_issued(
                    &operation,
                    Request::Ensure {
                        creation: creation.clone(),
                    },
                    &CancellationToken::new(),
                )
                .await
                .unwrap();
            match response.body {
                Response::Ensured { session, .. } => return session.target,
                Response::Refused {
                    reason: Refusal::Busy | Refusal::Unknown | Refusal::OutcomeUncertain,
                } if Instant::now() < deadline => {
                    tokio::time::sleep(Duration::from_millis(25)).await
                }
                _ => panic!("owned ensure {}: {response:?}", fixture.root.display()),
            }
        }
    }

    async fn pending(
        fixture: &NativeFixture,
        source: Arc<Policy>,
        target: HostTarget,
        takeover: bool,
        budgets: &Budgets,
        scheduler: &OutputScheduler,
    ) -> (
        Result<PendingTerminal<tokio::io::DuplexStream>, Error>,
        tokio::task::JoinHandle<Result<(), Error>>,
    ) {
        pending_using(
            fixture,
            source,
            target,
            AttachmentId::new(),
            takeover,
            budgets,
            scheduler,
        )
        .await
    }

    async fn wait_for_pending_clear(fixture: &NativeFixture, target: &HostTarget) {
        let lease_name = format!("host-daemon-{}.json", target.generation.get());
        tokio::time::timeout(Duration::from_secs(8), async {
            while !fixture.checkpoint(&lease_name, 4096)["pending"].is_null() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("native attachment cancellation did not clear pending lease");
    }

    async fn pending_using(
        fixture: &NativeFixture,
        source: Arc<Policy>,
        target: HostTarget,
        attachment: AttachmentId,
        takeover: bool,
        budgets: &Budgets,
        scheduler: &OutputScheduler,
    ) -> (
        Result<PendingTerminal<tokio::io::DuplexStream>, Error>,
        tokio::task::JoinHandle<Result<(), Error>>,
    ) {
        let request = Envelope::new(
            fixture.policy.host.host.clone(),
            OperationId::new(),
            Request::Attach {
                target,
                attachment,
                takeover,
            },
        );
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let (pending, server) =
                pending_once(fixture, source.clone(), &request, budgets, scheduler).await;
            if matches!(pending, Err(Error::Refused(Refusal::Busy))) && Instant::now() < deadline {
                assert!(server.await.unwrap().is_err());
                tokio::time::sleep(Duration::from_millis(25)).await;
            } else {
                return (pending, server);
            }
        }
    }

    async fn pending_once(
        fixture: &NativeFixture,
        source: Arc<Policy>,
        request: &Envelope<Request>,
        budgets: &Budgets,
        scheduler: &OutputScheduler,
    ) -> (
        Result<PendingTerminal<tokio::io::DuplexStream>, Error>,
        tokio::task::JoinHandle<Result<(), Error>>,
    ) {
        pending_once_with_backend(
            fixture,
            request,
            budgets,
            scheduler,
            Arc::new(native::NativeTerminal::new(fixture.control(), source)),
        )
        .await
    }

    async fn pending_once_with_backend(
        fixture: &NativeFixture,
        request: &Envelope<Request>,
        budgets: &Budgets,
        scheduler: &OutputScheduler,
        backend: Arc<native::NativeTerminal<Policy>>,
    ) -> (
        Result<PendingTerminal<tokio::io::DuplexStream>, Error>,
        tokio::task::JoinHandle<Result<(), Error>>,
    ) {
        pending_once_with_backend_and_client_budgets(
            fixture,
            request,
            budgets,
            &Budgets::default(),
            scheduler,
            backend,
        )
        .await
    }

    async fn pending_once_with_backend_and_client_budgets(
        fixture: &NativeFixture,
        request: &Envelope<Request>,
        budgets: &Budgets,
        client_budgets: &Budgets,
        scheduler: &OutputScheduler,
        backend: Arc<native::NativeTerminal<Policy>>,
    ) -> (
        Result<PendingTerminal<tokio::io::DuplexStream>, Error>,
        tokio::task::JoinHandle<Result<(), Error>>,
    ) {
        let Request::Attach {
            target,
            attachment,
            takeover,
        } = &request.body
        else {
            panic!("owned attachment request")
        };
        let (owner, guard, _) = verified(&fixture.policy);
        let (stream, peer) = duplex(4096);
        let server = tokio::spawn(native::serve_terminal(
            peer,
            ConnectionPermit::reserve(budgets).unwrap(),
            owner,
            guard,
            backend,
            scheduler.clone(),
            CancellationToken::new(),
        ));
        let binding = Binding::new(
            fixture.policy.host.host.clone(),
            "owned-account".into(),
            "owned-endpoint".into(),
        )
        .unwrap();
        let pending = establish(
            stream,
            ConnectionPermit::reserve(client_budgets).unwrap(),
            binding,
            request.operation.clone(),
            target.clone(),
            attachment.clone(),
            *takeover,
            &CancellationToken::new(),
        )
        .await;
        (pending, server)
    }

    async fn live(
        fixture: &NativeFixture,
        source: Arc<Policy>,
        target: HostTarget,
        takeover: bool,
        budgets: &Budgets,
        scheduler: &OutputScheduler,
    ) -> (
        TerminalHandle,
        tokio::task::JoinHandle<Result<(), Error>>,
        Terminal,
    ) {
        let (pending, server) =
            pending(fixture, source, target, takeover, budgets, scheduler).await;
        let mut pending = pending.unwrap();
        let snapshot = pending.take_snapshot().unwrap();
        let terminal = match pending.adopt(&CancellationToken::new()).await {
            Ok(terminal) => terminal.spawn().unwrap(),
            Err(error) => {
                let result = tokio::time::timeout(Duration::from_secs(2), server).await;
                panic!("owned adoption {error:?}; server={result:?}");
            }
        };
        (terminal, server, snapshot)
    }

    async fn until(terminal: &mut TerminalHandle, expected: &[u8]) -> Vec<u8> {
        let mut observed = Vec::new();
        let result = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let frame = terminal.next_event().await.unwrap();
                if frame.kind == OUTPUT {
                    observed.extend_from_slice(&frame.bytes);
                    assert!(observed.len() < MAX_BYTES_PER_CLIENT);
                    if observed
                        .windows(expected.len())
                        .any(|bytes| bytes == expected)
                    {
                        return;
                    }
                }
            }
        })
        .await;
        assert!(
            result.is_ok(),
            "expected {:?}, received {:?}",
            String::from_utf8_lossy(expected),
            String::from_utf8_lossy(&observed)
        );
        observed
    }

    async fn detached(terminal: &mut TerminalHandle) {
        let operation = terminal.request_detach().unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let frame = terminal.next_event().await.unwrap();
                if frame.kind == HOST_REPLY {
                    let response: Envelope<Response> =
                        festerm_host_protocol::decode(&frame.bytes).unwrap();
                    assert_eq!(response.operation, operation);
                    assert!(matches!(response.body, Response::Detached { .. }));
                    return;
                }
            }
        })
        .await
        .unwrap();
    }

    async fn fresh_inventory(control: &mut ControlClient<tokio::io::DuplexStream>) -> Response {
        let operation = OperationId::new();
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let response = control
                    .request(
                        operation.clone(),
                        Request::List { cursor: None },
                        &CancellationToken::new(),
                    )
                    .await
                    .unwrap();
                match response.body {
                    Response::Inventory { .. } => return response.body,
                    // The fixture policy source is a try-lock shared with the
                    // live terminal worker, which holds it for every output
                    // action. Busy is refused before execution; contention at
                    // the post-execution host check is reported as
                    // OutcomeUncertain (host_control.rs). List is read-only, so
                    // both mean "no answer yet" and the same request is retried.
                    Response::Refused {
                        reason: Refusal::Busy | Refusal::OutcomeUncertain,
                    } => tokio::time::sleep(Duration::from_millis(25)).await,
                    _ => panic!("inventory: {:?}", response.body),
                }
            }
        })
        .await
        .expect("control must progress independently of terminal traffic")
    }

    #[tokio::test]
    #[ignore = "requires explicitly built owned native helper and fixture child"]
    async fn native_adopted_terminal_rejects_oversized_history_sync_without_disconnect() {
        let mut fixture = NativeFixture::new(true);
        fixture.policy.capabilities.detach = true;
        let (backend, source) = fixture.backend();
        let budgets = Budgets::default();
        let scheduler = OutputScheduler::default();
        let (mut control, control_server) =
            fixture.connect(backend, source.clone(), &budgets).await;
        let target = create(&fixture, &mut control, fixture.creation()).await;
        let (mut terminal, server, _) =
            live(&fixture, source, target, false, &budgets, &scheduler).await;
        let history_limit = 1024 * 1024;
        assert!(history_limit > MAX_BYTES_PER_CLIENT);
        assert!(history_limit <= HOST_SNAPSHOT_LIMIT);
        assert!(history_limit <= HOST_DECLARED_HISTORY_LIMIT);
        // ADR 0084 keeps live SyncScrollback at 512KiB independently of the
        // larger recovery snapshot/declaration limits. Refuse locally without
        // enqueueing a frame that would make the server close the attachment.
        let sync_result = terminal.sync(&Sync::Scrollback(history_limit));
        let size = festerm_session::TerminalSize::with_pixels(91, 27, 0, 0).unwrap();
        terminal.resize(size).unwrap();
        // No INPUT is sent. A later resize receipt proves that the same
        // adopted connection survived synchronization and remained usable.
        let resized = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let frame = terminal.next_event().await?;
                if frame.kind == RESIZED && crate::wire::decode_size(&frame.bytes)? == size {
                    return Ok::<(), Error>(());
                }
            }
        })
        .await;
        if matches!(resized, Ok(Ok(()))) {
            detached(&mut terminal).await;
        }
        let server_result = tokio::time::timeout(Duration::from_secs(2), server).await;
        let surviving_daemons = festerm_sessiond::list_running_sessions_in(&fixture.root)
            .ok()
            .map(|sessions| sessions.len());
        drop(terminal);
        drop(control);
        assert!(control_server.await.unwrap().is_err());
        let root = fixture.root.clone();
        drop(fixture);
        assert!(!root.exists(), "owned native fixture cleanup must complete");
        assert!(
            matches!(sync_result, Err(Error::Contract(ContractError::Limit))),
            "oversized live history change must be refused before enqueue: sync={sync_result:?}; client={resized:?}; server={server_result:?}; surviving_daemons={surviving_daemons:?}; owned_cleanup=confirmed"
        );
        assert!(
            matches!(resized, Ok(Ok(()))),
            "refused history change must preserve adopted transport without input: client={resized:?}; server={server_result:?}; surviving_daemons={surviving_daemons:?}; owned_cleanup=confirmed"
        );
        assert!(matches!(server_result, Ok(Ok(Ok(())))));
    }

    #[tokio::test]
    #[ignore = "requires explicitly built owned native helper and fixture child"]
    async fn native_adopted_terminal_rejects_oversized_resize_without_disconnect() {
        let mut fixture = NativeFixture::new(true);
        fixture.policy.capabilities.detach = true;
        let (backend, source) = fixture.backend();
        let budgets = Budgets::default();
        let scheduler = OutputScheduler::default();
        let (mut control, control_server) =
            fixture.connect(backend, source.clone(), &budgets).await;
        let target = create(&fixture, &mut control, fixture.creation()).await;
        let (mut terminal, server, _) =
            live(&fixture, source, target, false, &budgets, &scheduler).await;
        // This public TerminalSize is valid for local terminals but exceeds
        // the HOST wire decoder's 256-column bound. Refuse before enqueueing
        // instead of allowing the peer to close the adopted attachment.
        let oversized = festerm_session::TerminalSize::with_pixels(292, 64, 0, 0).unwrap();
        let resize_result = terminal.resize(oversized);
        let size = festerm_session::TerminalSize::with_pixels(91, 27, 0, 0).unwrap();
        terminal.resize(size).unwrap();
        // No INPUT is sent. A later resize receipt proves that the same
        // adopted connection survived the refused resize and remained usable.
        let resized = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let frame = terminal.next_event().await?;
                if frame.kind == RESIZED && crate::wire::decode_size(&frame.bytes)? == size {
                    return Ok::<(), Error>(());
                }
            }
        })
        .await;
        if matches!(resized, Ok(Ok(()))) {
            detached(&mut terminal).await;
        }
        let server_result = tokio::time::timeout(Duration::from_secs(2), server).await;
        let surviving_daemons = festerm_sessiond::list_running_sessions_in(&fixture.root)
            .ok()
            .map(|sessions| sessions.len());
        drop(terminal);
        drop(control);
        assert!(control_server.await.unwrap().is_err());
        let root = fixture.root.clone();
        drop(fixture);
        assert!(!root.exists(), "owned native fixture cleanup must complete");
        assert!(
            resize_result.is_err(),
            "oversized resize must be refused before enqueue: resize={resize_result:?}; client={resized:?}; server={server_result:?}; surviving_daemons={surviving_daemons:?}; owned_cleanup=confirmed"
        );
        assert!(
            matches!(resized, Ok(Ok(()))),
            "refused resize must preserve adopted transport without input: client={resized:?}; server={server_result:?}; surviving_daemons={surviving_daemons:?}; owned_cleanup=confirmed"
        );
        assert!(matches!(server_result, Ok(Ok(Ok(())))));
    }

    #[tokio::test]
    #[ignore = "requires explicitly built owned native helper and fixture child"]
    async fn native_two_adopted_terminals_route_exact_bytes_without_inventory_frontends() {
        let mut fixture = NativeFixture::new(true);
        fixture.policy.capabilities.detach = true;
        let (backend, source) = fixture.backend();
        let budgets = Budgets::default();
        let scheduler = OutputScheduler::default();
        let (mut control, control_server) =
            fixture.connect(backend, source.clone(), &budgets).await;
        let mut a = fixture.creation();
        a.recipe.args = vec![
            "emit:ready-A".into(),
            "read-line".into(),
            "echo:A".into(),
            "spin".into(),
        ];
        let mut b = fixture.creation();
        b.recipe.args = vec![
            "emit:ready-B".into(),
            "read-line".into(),
            "echo:B".into(),
            "spin".into(),
        ];
        let a = create(&fixture, &mut control, a).await;
        let b = create(&fixture, &mut control, b).await;
        let inventory = control
            .request(
                OperationId::new(),
                Request::List { cursor: None },
                &CancellationToken::new(),
            )
            .await
            .unwrap();
        let Response::Inventory { page } = inventory.body else {
            panic!("inventory")
        };
        assert!(page.sessions.iter().all(|session| !session.attached));
        let (mut a_client, a_server, a_snapshot) =
            live(&fixture, source.clone(), a, false, &budgets, &scheduler).await;
        let (mut b_client, b_server, b_snapshot) =
            live(&fixture, source, b, false, &budgets, &scheduler).await;
        assert!(a_snapshot.row_text(0).unwrap().contains("ready-A"));
        assert!(b_snapshot.row_text(0).unwrap().contains("ready-B"));
        a_client.input(b"alpha\n").unwrap();
        b_client.input(b"beta\n").unwrap();
        let a_output = until(&mut a_client, b"A:alpha").await;
        let b_output = until(&mut b_client, b"B:beta").await;
        assert!(!a_output.windows(4).any(|bytes| bytes == b"beta"));
        assert!(!b_output.windows(5).any(|bytes| bytes == b"alpha"));
        assert!(matches!(
            fresh_inventory(&mut control).await,
            Response::Inventory { .. }
        ));
        detached(&mut a_client).await;
        detached(&mut b_client).await;
        assert!(a_server.await.unwrap().is_ok());
        assert!(b_server.await.unwrap().is_ok());
        assert_eq!(
            festerm_sessiond::list_running_sessions_in(&fixture.root)
                .unwrap()
                .len(),
            2
        );
        drop(control);
        assert!(control_server.await.unwrap().is_err());
    }

    #[tokio::test]
    #[ignore = "requires explicitly built owned native helper and fixture child"]
    async fn native_takeover_waits_for_adoption_and_stale_generation_cannot_attach() {
        let mut fixture = NativeFixture::new(true);
        fixture.policy.capabilities.detach = true;
        let (backend, source) = fixture.backend();
        let budgets = Budgets::default();
        let scheduler = OutputScheduler::default();
        let (mut control, control_server) =
            fixture.connect(backend, source.clone(), &budgets).await;
        let mut creation = fixture.creation();
        creation.recipe.args = vec![
            "emit:ready".into(),
            "read-line".into(),
            "echo:active".into(),
            "read-line".into(),
            "echo:before".into(),
            "read-line".into(),
            "echo:after".into(),
            "spin".into(),
        ];
        let target = create(&fixture, &mut control, creation).await;
        let mut stale = target.clone();
        stale.generation = GenerationId::new(target.generation.get() + 1).unwrap();
        let (refused, refused_server) =
            pending(&fixture, source.clone(), stale, false, &budgets, &scheduler).await;
        assert!(matches!(refused, Err(Error::Refused(Refusal::Stale))));
        assert!(refused_server.await.unwrap().is_err());
        let (mut old, old_server, _) = live(
            &fixture,
            source.clone(),
            target.clone(),
            false,
            &budgets,
            &scheduler,
        )
        .await;
        old.input(b"old-active\n").unwrap();
        until(&mut old, b"active:old-active").await;
        let lease_name = format!("host-daemon-{}.json", target.generation.get());
        let old_lease = fixture.checkpoint(&lease_name, 4096);
        let (new, new_server) = pending(
            &fixture,
            source.clone(),
            target.clone(),
            true,
            &budgets,
            &scheduler,
        )
        .await;
        let mut new = new.unwrap();
        new.take_snapshot().unwrap();
        let pending_lease = fixture.checkpoint(&lease_name, 4096);
        assert_eq!(pending_lease["writer_epoch"], old_lease["writer_epoch"]);
        assert_eq!(
            pending_lease["last_attachment"],
            old_lease["last_attachment"]
        );
        assert!(!pending_lease["pending"].is_null());
        let before_refusal = fixture.checkpoint("host-sessions.json", 4 * 1024 * 1024);
        let request = Envelope::new(
            fixture.policy.host.host.clone(),
            OperationId::new(),
            Request::Attach {
                target,
                attachment: AttachmentId::new(),
                takeover: false,
            },
        );
        let (refused, refused_server) =
            pending_once(&fixture, source, &request, &budgets, &scheduler).await;
        assert!(
            matches!(refused, Err(Error::Refused(Refusal::Busy))),
            "refusal: {:?}",
            refused.as_ref().err()
        );
        assert!(refused_server.await.unwrap().is_err());
        assert_eq!(fixture.checkpoint(&lease_name, 4096), pending_lease);
        assert_eq!(
            fixture.checkpoint("host-sessions.json", 4 * 1024 * 1024),
            before_refusal
        );
        old.input(b"old-before\n").unwrap();
        until(&mut old, b"before:old-before").await;
        let mut new = new
            .adopt(&CancellationToken::new())
            .await
            .unwrap()
            .spawn()
            .unwrap();
        let committed_lease = fixture.checkpoint(&lease_name, 4096);
        assert!(committed_lease["pending"].is_null());
        assert_eq!(
            committed_lease["writer_epoch"].as_u64().unwrap(),
            old_lease["writer_epoch"].as_u64().unwrap() + 1
        );
        assert_eq!(
            committed_lease["last_attachment"],
            pending_lease["pending"]["ticket"]
        );
        assert_eq!(committed_lease["native_pid"], old_lease["native_pid"]);
        assert_eq!(committed_lease["generation"], old_lease["generation"]);
        assert_eq!(committed_lease["grant"], old_lease["grant"]);
        let _ = old.input(b"must-not-replay");
        new.input(b"new-after\n").unwrap();
        let output = until(&mut new, b"after:new-after").await;
        assert!(!output.windows(15).any(|bytes| bytes == b"must-not-replay"));
        detached(&mut new).await;
        assert!(new_server.await.unwrap().is_ok());
        drop(old);
        let _ = old_server.await.unwrap();
        drop(control);
        assert!(control_server.await.unwrap().is_err());
    }

    // Compact ANSI REP output keeps the public recipe below its unchanged
    // per-argument/count/total limits while the child emits a real wide grid.
    fn wide_grid_output() -> Vec<u8> {
        let mut bytes = Vec::new();
        for alternate in [false, true] {
            bytes.extend_from_slice(if alternate {
                b"\x1b[?1049h"
            } else {
                b"\x1b[2J\x1b[H"
            });
            bytes.extend_from_slice(b"\x1b[1;3;4;38;2;123;45;67;48;2;9;87;65m");
            for row in 1..=90 {
                bytes.extend_from_slice(format!("\x1b[{row};1HX\x1b[383b").as_bytes());
            }
        }
        bytes.extend_from_slice(b"\x1b]0;owned-wide-ready\x07");
        bytes
    }

    fn wide_fixture_model() -> Terminal {
        let mut terminal =
            Terminal::with_scrollback_limit(Dimensions::new(384, 90).unwrap(), 512 * 1024).unwrap();
        terminal.ingest("history-".repeat(8192).as_bytes());
        terminal.ingest(&wide_grid_output());
        terminal.recovery_clone()
    }

    fn native_wide_output() -> Vec<u8> {
        let mut bytes = Vec::new();
        for index in 0..256 {
            bytes.extend_from_slice(format!("FRAME:{index:02}\r\n").as_bytes());
        }
        bytes.extend(wide_grid_output());
        bytes
    }

    fn native_wide_fixture_model() -> Terminal {
        native_wide_fixture_model_with_history(4096)
    }

    fn native_wide_frame_count(history_limit: usize) -> usize {
        match history_limit {
            4096 => 256,
            524288 => 4096,
            8388608 => 16384,
            _ => panic!("unsupported owned history fixture"),
        }
    }

    fn native_wide_fixture_model_with_history(history_limit: usize) -> Terminal {
        let mut terminal =
            Terminal::with_scrollback_limit(Dimensions::new(384, 90).unwrap(), history_limit)
                .unwrap();
        if history_limit == 4096 {
            terminal.ingest(&native_wide_output());
        } else {
            // Matches the existing bounded emit-frames action after normal
            // PTY newline translation, not injected native history.
            for index in 0..native_wide_frame_count(history_limit) {
                terminal.ingest(format!("FRAME:{index:02}\r\n").as_bytes());
            }
            terminal.ingest(&wide_grid_output());
        }
        terminal.recovery_clone()
    }

    fn assert_native_wide_history(terminal: &Terminal) {
        assert_native_wide_history_with_limit(terminal, 4096);
    }

    fn assert_native_wide_history_with_limit(terminal: &Terminal, history_limit: usize) {
        let stats = terminal.scrollback_stats();
        eprintln!(
            "owned actual-wide history limit={} charged={} logical_lines={} physical_rows={}",
            stats.limit_bytes(),
            stats.charged_bytes(),
            stats.logical_lines(),
            stats.physical_rows()
        );
        assert_eq!(
            stats.limit_bytes(),
            history_limit,
            "exact selected native history policy"
        );
        assert!(stats.charged_bytes() > 0 && stats.charged_bytes() <= stats.limit_bytes());
        assert!(stats.logical_lines() > 0);
        if history_limit >= 512 * 1024 {
            assert!(
                stats.charged_bytes() >= history_limit * 3 / 4,
                "selected history must be substantially filled, not only configured"
            );
            assert!(
                stats.logical_lines() >= 256,
                "substantial retained history line count"
            );
            if history_limit == 8 * 1024 * 1024 {
                assert!(
                    stats.logical_lines() >= 4096,
                    "substantial8MiB retained line count"
                );
            }
        }
        let mut previous = None;
        for line in terminal.scrollback_lines() {
            let text: String = line.cells().iter().map(|cell| cell.text()).collect();
            let index: u16 = text
                .strip_prefix("FRAME:")
                .expect("retained short child history")
                .parse()
                .unwrap();
            if let Some(before) = previous {
                assert_eq!(index, before + 1, "ordered child history");
            }
            assert!(
                line.has_hard_break(),
                "short child history retains hard boundaries"
            );
            previous = Some(index);
        }
    }

    #[test]
    fn native_compact_native_history_fixture_retains_short_lines_at_unchanged_4k_limit() {
        let mut old =
            Terminal::with_scrollback_limit(Dimensions::new(384, 90).unwrap(), 4096).unwrap();
        old.ingest("history-".repeat(8192).as_bytes());
        old.ingest(&wide_grid_output());
        assert_eq!(
            old.scrollback_stats().charged_bytes(),
            0,
            "prior long wrapped fixture cannot retain a row under4KiB"
        );
        let native = native_wide_fixture_model();
        assert_native_wide_history(&native);
        drop(assert_wide_resource_shape(&native));
    }

    fn assert_wide_resource_shape(terminal: &Terminal) -> Vec<u8> {
        use festerm_core::{preflight_recovery_snapshot_allocations, RecoveryAllocationLimits};
        assert_eq!(terminal.dimensions(), Dimensions::new(384, 90).unwrap());
        assert!(terminal.alternate_screen().is_some());
        assert!(terminal.scrollback_stats().charged_bytes() > 0);
        let native =
            festerm_sessiond::encode_recovery_snapshot_with_limit(terminal, HOST_SNAPSHOT_LIMIT)
                .expect("actual bincode must fit unchanged native8MiB cap");
        // The native prelude is outside its payload cap. Its encoder already
        // enforces that cap; record full native bytes separately from HOST JSON.
        let json = serde_json::to_vec(terminal).unwrap();
        assert!(json.len() + 1 > HOST_SNAPSHOT_LIMIT);
        assert!(
            json.len() < 32 * 1024 * 1024,
            "unchanged HOST raw32MiB envelope"
        );
        let mut decoder = serde_json::Deserializer::from_slice(&json);
        let charges = preflight_recovery_snapshot_allocations(
            &mut decoder,
            RecoveryAllocationLimits::host_compact(),
        )
        .unwrap();
        decoder.end().unwrap();
        assert!(charges.estimated_storage_bytes() <= 64 * 1024 * 1024);
        // Capacity/encoding proof, including the portable unoptimized suite:
        // this finite fixture budget is not a production latency promise.
        // Actual native attachment still uses its unchanged 15-second deadlines
        // and is checked by CI's optimized helper/client/server graph.
        const CAPACITY_PROOF_DEADLINE: Duration = Duration::from_secs(60);
        let guard =
            snapshot::Guard::new(std::time::Instant::now() + CAPACITY_PROOF_DEADLINE, &|| {
                false
            });
        let frame = snapshot::encode(
            terminal,
            festerm_host_protocol::SnapshotRecoveryProfile::Compact32,
            &guard,
        )
        .unwrap();
        assert_eq!(frame[0], 0xff);
        assert!(frame.len() <= HOST_SNAPSHOT_LIMIT);
        eprintln!("owned wide resource shape native_bincode_with_prelude={} host_json_with_semantics={} compact_wire={} estimated_storage={}",
            native.len(), json.len() + 1, frame.len(), charges.estimated_storage_bytes());
        frame
    }

    #[test]
    fn native_compact_static_policy_copies_preserve_exact_authority_without_shared_mutex_contention(
    ) {
        use crate::host_control::{PolicyGuard, ProtectedPolicySource};
        use crate::owner_auth::{OwnerPolicy, PinnedHost};
        use festerm_host_protocol::Epoch;
        let policy = OwnerPolicy {
            host: PinnedHost {
                host: HostId::new(),
                host_key_fingerprint: format!("SHA256:{}", "a".repeat(43)),
            },
            principal: festerm_host_protocol::PrincipalId::new(),
            host_epoch: Epoch::new(1).unwrap(),
            grant_epoch: Epoch::new(1).unwrap(),
            remote_access: true,
            capabilities: Capabilities {
                inventory: true,
                issuance_epoch: Some(Epoch::new(1).unwrap()),
                ..Capabilities::default()
            },
        };
        let (owner, _connection_guard, old) = verified(&policy);
        let (_, _, candidate) = verified(&policy);
        assert!(!Arc::ptr_eq(&old, &candidate));
        let old_guard = old.current_policy().unwrap();
        assert!(matches!(old.current_policy(), Err(ContractError::Busy)));
        let candidate_guard = candidate.current_policy().unwrap();
        let current = candidate_guard.view();
        assert_eq!(
            current.owner().unwrap().policy(),
            old_guard.view().owner().unwrap().policy()
        );
        assert_eq!(current.owner().unwrap().policy(), &policy);
        let request = Envelope::new(
            policy.host.host.clone(),
            OperationId::new(),
            Request::Capabilities {},
        );
        owner
            .authorize(
                current.owner().unwrap(),
                &request,
                Epoch::new(1).unwrap(),
                None,
            )
            .unwrap();
        // This is a static codec fixture arrangement, not cross-connection
        // mutable-policy contention/revocation qualification or production advice.
    }

    #[test]
    fn native_compact_resize_ack_normalization_preserves_native_wide_and_host_live_limits() {
        use festerm_session::TerminalSize;
        for (columns, rows) in [(384, 90), (120, 40)] {
            let unspecified = TerminalSize::new(columns, rows).unwrap();
            let canonical = TerminalSize::with_pixels(columns, rows, 0, 0).unwrap();
            assert_ne!(unspecified, canonical);
            let payload = crate::wire::encode_size(unspecified);
            assert_eq!(payload, crate::wire::encode_size(canonical));
            let mut parser = festerm_sessiond::ServerFrameParser::default();
            parser
                .push(&festerm_sessiond::encode_server_resize_applied_frame(
                    &payload,
                ))
                .unwrap();
            match parser.next_event().unwrap() {
                Some(festerm_sessiond::ServerFrameEvent::ResizeApplied(applied)) => {
                    assert_eq!(applied, canonical);
                    assert_ne!(applied, unspecified);
                }
                _ => panic!("native acknowledgement must decode exact normalized size"),
            }
            if columns == 120 {
                assert_eq!(crate::wire::decode_size(&payload).unwrap(), canonical);
            } else {
                assert!(
                    crate::wire::decode_size(&payload).is_err(),
                    "HOST live Resize remains capped below384"
                );
            }
        }
    }

    #[test]
    fn native_compact_wide_fixture_admits_bincode8_and_requires_host_compact() {
        drop(assert_wide_resource_shape(&wide_fixture_model()));
    }

    #[test]
    fn native_compact_local_512k_history_fixture_is_filled_and_fits_unchanged_recovery_caps() {
        let model = native_wide_fixture_model_with_history(512 * 1024);
        assert_native_wide_history_with_limit(&model, 512 * 1024);
        drop(assert_wide_resource_shape(&model));
    }

    #[test]
    fn native_compact_local_8m_history_fixture_is_filled_and_fits_unchanged_recovery_caps() {
        let model = native_wide_fixture_model_with_history(8 * 1024 * 1024);
        assert_native_wide_history_with_limit(&model, 8 * 1024 * 1024);
        drop(assert_wide_resource_shape(&model));
    }

    #[tokio::test]
    #[ignore = "requires explicitly built owned native helper and fixture child"]
    async fn native_compact_actual_wide_same_generation_installs_snapshot_before_adopt_and_resize()
    {
        native_compact_actual_wide_handoff(4096).await;
    }

    #[tokio::test]
    #[ignore = "requires explicitly built owned native helper and fixture child"]
    async fn native_compact_actual_local_512k_history_same_generation_handoff() {
        native_compact_actual_wide_handoff(512 * 1024).await;
    }

    #[tokio::test]
    #[ignore = "requires explicitly built owned native helper and fixture child"]
    async fn native_compact_actual_local_8m_history_same_generation_handoff() {
        native_compact_actual_wide_handoff(8 * 1024 * 1024).await;
    }

    async fn native_compact_actual_wide_handoff(history_limit: usize) {
        assert!(matches!(history_limit, 4096 | 524288 | 8388608));
        use festerm_host_protocol::SnapshotRecoveryProfile;
        use festerm_session::{Session, SessionEvent, SessionTryReceiveError, TerminalSize};
        use festerm_sessiond::PersistentSession;

        // Portable shape proof happens before creating any native fixture.
        let native_shape = native_wide_fixture_model_with_history(history_limit);
        assert_native_wide_history_with_limit(&native_shape, history_limit);
        drop(assert_wide_resource_shape(&native_shape));
        drop(native_shape);
        let mut fixture = NativeFixture::new(true);
        fixture.policy.capabilities.detach = true;
        let client_budgets = Budgets::with_recovery_profile(SnapshotRecoveryProfile::Compact32);
        let runtime = crate::host_runtime::tests::NativeWideRuntime::new(&mut fixture);
        let binding = Binding::new(
            fixture.policy.host.host.clone(),
            "github:runtime-test".into(),
            "owned-endpoint".into(),
        )
        .unwrap();
        let mut creation = fixture.creation();
        creation.recipe.args = vec!["emit:ready".into(), "read-line".into()];
        let output = if history_limit == 4096 {
            native_wide_output()
        } else {
            creation.recipe.args.push(format!(
                "emit-frames:{}:0",
                native_wide_frame_count(history_limit)
            ));
            wide_grid_output()
        };
        for chunk in output.chunks(400) {
            let hex: String = chunk.iter().map(|byte| format!("{byte:02x}")).collect();
            creation.recipe.args.push(format!("emit-bytes-hex:{hex}"));
        }
        creation
            .recipe
            .args
            .extend(["read-line".into(), "echo:wide-after".into(), "spin".into()]);
        creation.recipe.validate().unwrap();
        let target = if history_limit == 4096 {
            // Preserve the remote control baseline's unchanged4KiB policy.
            let (stream, permit, control_server, control_ssh) = runtime
                .connect(crate::host_runtime::StreamRole::Control, &client_budgets)
                .await;
            let mut control =
                ControlClient::on_authenticated_stream(stream, binding.clone(), permit);
            let caps = control.handshake(&CancellationToken::new()).await.unwrap();
            assert!(caps.inventory && caps.create && caps.ensure && caps.attach && caps.detach);
            let target = create(&fixture, &mut control, creation).await;
            // Same runtime/domain, sequential roles; no mutable-policy
            // contention claim or idle control lease held during attachment.
            drop(control);
            assert!(control_server.await.unwrap().is_err());
            control_ssh.abort();
            let _ = control_ssh.await;
            target
        } else {
            // Public OS-local profile creation only. No remote Create history
            // field, journal override, injected model or changed native cap.
            runtime
                .create_local_profile(&fixture, creation, history_limit)
                .await
        };
        let running = festerm_sessiond::list_running_sessions_in(&fixture.root).unwrap();
        assert_eq!(running.len(), 1);
        let selected = running[0].session.clone();
        let native_pid = selected.pid;
        assert_eq!(selected.created_at_unix_ms, target.generation.get());
        eprintln!(
            "owned actual wide created root={} pid={} generation={}",
            fixture.root.display(),
            native_pid,
            target.generation.get()
        );
        let local = PersistentSession::resume_unattached_in(
            &selected,
            &fixture.root,
            festerm_session::noop_session_event_notifier(),
        )
        .unwrap();
        let mut presented = tokio::time::timeout(DEADLINE, async {
            loop {
                if let Some(model) = local.take_recovered_terminal() {
                    break model;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let size = TerminalSize::with_pixels(384, 90, 0, 0).unwrap();
        local.try_resize(size).unwrap();
        let mut last_resize = None;
        tokio::time::timeout(DEADLINE, async {
            loop {
                match local.try_recv_event() {
                    Ok(SessionEvent::ResizeApplied(applied)) => {
                        last_resize = Some(applied);
                        eprintln!("owned local resize ack columns={} rows={} pixel_width={:?} pixel_height={:?}", applied.columns(), applied.rows(), applied.pixel_width(), applied.pixel_height());
                        assert_eq!(applied, size, "exact canonical local resize acknowledgement");
                        presented.resize(Dimensions::new(384, 90).unwrap()).unwrap();
                        break;
                    }
                    Ok(SessionEvent::Output(bytes)) => {
                        presented.ingest(&bytes);
                    }
                    Ok(SessionEvent::Error(error)) => panic!("owned local resize error_kind={:?}", error.kind()),
                    Ok(SessionEvent::Lifecycle(festerm_session::SessionLifecycle::Disconnected(error) | festerm_session::SessionLifecycle::Failed(error))) => panic!("owned local resize lost lifecycle error_kind={:?}", error.kind()),
                    Ok(_) | Err(SessionTryReceiveError::Empty) => {
                        tokio::time::sleep(Duration::from_millis(10)).await
                    }
                    Err(error) => panic!("owned local resize events: {error:?}"),
                }
            }
        })
        .await
        .unwrap_or_else(|_| {
            let state = match local.lifecycle() {
                festerm_session::SessionLifecycle::Starting => "starting",
                festerm_session::SessionLifecycle::Running => "running",
                festerm_session::SessionLifecycle::Stopping => "stopping",
                festerm_session::SessionLifecycle::Disconnected(_) => "disconnected",
                festerm_session::SessionLifecycle::Exited(_) => "exited",
                festerm_session::SessionLifecycle::Failed(_) => "failed",
                festerm_session::SessionLifecycle::Stopped => "stopped",
            };
            panic!("owned local resize deadline; lifecycle={state} last_ack={last_resize:?}");
        });
        local.try_send_input(b"paint-wide\n").unwrap();
        tokio::time::timeout(DEADLINE, async {
            loop {
                match local.try_recv_event() {
                    Ok(SessionEvent::Output(bytes)) => {
                        presented.ingest(&bytes);
                        if presented.title() == "owned-wide-ready" {
                            break;
                        }
                    }
                    Ok(SessionEvent::Error(error)) => panic!("owned local paint: {error:?}"),
                    Ok(_) | Err(SessionTryReceiveError::Empty) => {
                        tokio::time::sleep(Duration::from_millis(10)).await
                    }
                    Err(error) => panic!("owned local paint events: {error:?}"),
                }
            }
        })
        .await
        .unwrap();
        let expected = presented.recovery_clone();
        assert_native_wide_history_with_limit(&expected, history_limit);
        drop(assert_wide_resource_shape(&expected));
        let lease_name = format!("host-daemon-{}.json", target.generation.get());
        let before = fixture.checkpoint(&lease_name, 4096);
        assert!(before["pending"].is_null());
        let requested_attachment = AttachmentId::new();
        let original_input_bytes = local.metrics().input_bytes;
        let request = Envelope::new(
            fixture.policy.host.host.clone(),
            OperationId::new(),
            Request::Attach {
                target: target.clone(),
                attachment: requested_attachment.clone(),
                takeover: true,
            },
        );
        let (stream, permit, server, terminal_ssh) = runtime
            .connect(crate::host_runtime::StreamRole::Terminal, &client_budgets)
            .await;
        let pending = establish(
            stream,
            permit,
            binding,
            request.operation.clone(),
            target.clone(),
            requested_attachment.clone(),
            true,
            &CancellationToken::new(),
        )
        .await;
        let mut pending = pending.unwrap();
        let reserved = fixture.checkpoint(&lease_name, 4096);
        assert!(!reserved["pending"].is_null());
        assert_eq!(
            reserved["pending"]["attachment"],
            serde_json::to_value(&requested_attachment).unwrap()
        );
        // last_attachment names the internal reservation OperationId ticket,
        // not the public AttachmentId. The pending row binds both exactly.
        let expected_ticket = reserved["pending"]["ticket"].clone();
        assert!(expected_ticket.is_string());

        for field in [
            "native_pid",
            "generation",
            "grant",
            "writer_epoch",
            "last_attachment",
        ] {
            assert_eq!(reserved[field], before[field], "before adopt {field}");
        }
        assert!(matches!(
            local.lifecycle(),
            festerm_session::SessionLifecycle::Running
        ));
        // The pending client still owns the recovered model/permit. The
        // server may already have retired PreparedSnapshot bytes and its
        // codec permit after wire completion; frontend ADOPT is not its fence.
        assert!(matches!(
            client_budgets.reserve(Resource::Snapshot, 1),
            Err(ContractError::Busy)
        ));

        // Install the actual native recovery, then assert BEFORE the only
        // ADOPT call and before any HOST Resize. No snapshot encoder injection.
        presented = pending.take_snapshot().unwrap();
        assert_eq!(presented.dimensions(), Dimensions::new(384, 90).unwrap());
        assert_eq!(presented.title(), "owned-wide-ready");
        assert!(
            presented.primary_screen() == expected.primary_screen(),
            "primary screen contents/metadata must survive"
        );
        assert!(
            presented.alternate_screen() == expected.alternate_screen(),
            "alternate screen contents/metadata must survive"
        );
        assert_eq!(
            presented.scrollback_stats().charged_bytes(),
            expected.scrollback_stats().charged_bytes()
        );
        // LogicalLine equality includes ordered cells, wrapping/line metadata
        // and charged accounting, rather than equating equal byte totals.
        assert!(
            presented.scrollback_lines().eq(expected.scrollback_lines()),
            "retained logical history content/order/metadata must survive losslessly"
        );
        let still_running = festerm_sessiond::list_running_sessions_in(&fixture.root).unwrap();
        assert_eq!(still_running.len(), 1);
        assert_eq!(still_running[0].session.pid, native_pid);
        assert_eq!(
            still_running[0].session.created_at_unix_ms,
            target.generation.get()
        );
        eprintln!(
            "owned actual wide fixture root={} pid={} generation={} installed_before_adopt=384x90",
            fixture.root.display(),
            native_pid,
            target.generation.get()
        );
        let mut terminal = pending
            .adopt(&CancellationToken::new())
            .await
            .unwrap()
            .spawn()
            .unwrap();
        let adopted = fixture.checkpoint(&lease_name, 4096);
        assert!(adopted["pending"].is_null());
        for field in ["native_pid", "generation", "grant"] {
            assert_eq!(adopted[field], before[field], "after adopt {field}");
        }
        assert_eq!(
            adopted["writer_epoch"].as_u64().unwrap(),
            before["writer_epoch"]
                .as_u64()
                .unwrap()
                .checked_add(1)
                .unwrap(),
            "one confirmed writer transition"
        );
        assert_eq!(
            adopted["last_attachment"], expected_ticket,
            "exact reserved ticket committed"
        );
        tokio::time::timeout(DEADLINE, async {
            loop {
                if let festerm_session::SessionLifecycle::Disconnected(error) = local.lifecycle() {
                    assert_eq!(error.message(), festerm_sessiond::DISPLACED_REASON);
                    break;
                }
                // Preserve the bounded existing event delivery path; no input,
                // reconnect, replacement or output replay during observation.
                match local.try_recv_event() {
                    Ok(_) | Err(SessionTryReceiveError::Empty) => {}
                    Err(SessionTryReceiveError::Closed) => {
                        panic!("local event channel closed without displacement")
                    }
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("original local connection must observe confirmed displacement");
        assert!(matches!(
            local.try_send_input(b"must-not-replay\n"),
            Err(festerm_session::SessionSendError::Closed { .. })
        ));
        assert_eq!(
            local.metrics().input_bytes,
            original_input_bytes,
            "displaced input is never sent or replayed"
        );
        terminal.input(b"same-wide-generation\n").unwrap();
        until(&mut terminal, b"wide-after:same-wide-generation").await;
        terminal
            .resize(TerminalSize::with_pixels(120, 40, 0, 0).unwrap())
            .unwrap();
        tokio::time::timeout(DEADLINE, async {
            loop {
                let frame = terminal.next_event().await.unwrap();
                if frame.kind == RESIZED {
                    assert_eq!(
                        crate::wire::decode_size(&frame.bytes).unwrap(),
                        TerminalSize::with_pixels(120, 40, 0, 0).unwrap()
                    );
                    break;
                }
            }
        })
        .await
        .unwrap();
        detached(&mut terminal).await;
        assert!(server.await.unwrap().is_ok());
        terminal_ssh.abort();
        let _ = terminal_ssh.await;
        drop((local, terminal, runtime));
        let owned_root = fixture.root.clone();
        drop(fixture); // Existing bounded RAII end + registry/lifecycle absence.
        assert!(!owned_root.exists(), "owned fixture root must retire");
        assert!(
            !festerm_sessiond::process_alive(native_pid),
            "owned native actor must retire"
        );
        eprintln!(
            "owned actual wide cleanup root={} pid={} root_absent=true pid_absent=true",
            owned_root.display(),
            native_pid
        );
    }

    #[tokio::test]
    #[ignore = "requires explicitly built owned native helper and fixture child"]
    async fn native_compact_old_client_refusal_cancels_pending_takeover_and_preserves_writer() {
        incompatible_snapshot_retains_original_writer(false).await;
    }

    #[tokio::test]
    #[ignore = "requires explicitly built owned native helper and fixture child"]
    async fn native_sparse_wide_old_client_refusal_cancels_pending_takeover_and_preserves_writer() {
        incompatible_snapshot_retains_original_writer(true).await;
    }

    // Payload injection qualifies refusal/real reservation cancellation only,
    // not a wide native frontend/geometry handoff.
    async fn incompatible_snapshot_retains_original_writer(sparse_wide: bool) {
        use festerm_sessiond::private_storage as storage;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let mut fixture = NativeFixture::new(true);
        fixture.policy.capabilities.detach = true;
        let (backend, source) = fixture.backend();
        let budgets = Budgets::default();
        let scheduler = OutputScheduler::default();
        let (mut control, control_server) =
            fixture.connect(backend, source.clone(), &budgets).await;
        let mut creation = fixture.creation();
        creation.recipe.args = vec![
            "emit:ready".into(),
            "read-line".into(),
            "echo:before".into(),
            "read-line".into(),
            "echo:after".into(),
            "spin".into(),
        ];
        // Existing bounded fixture setup only. The refusal attempt below uses
        // pending_once_with_backend, never an Ensure/Attach retry or fallback.
        let target = create(&fixture, &mut control, creation).await;
        let (mut original, original_server, _) = live(
            &fixture,
            source.clone(),
            target.clone(),
            false,
            &budgets,
            &scheduler,
        )
        .await;
        original.input(b"old-before\n").unwrap();
        until(&mut original, b"before:old-before").await;
        let lease_name = format!("host-daemon-{}.json", target.generation.get());
        let before = fixture.checkpoint(&lease_name, 4096);
        assert!(before["pending"].is_null());
        let catalog_before = fixture.checkpoint("host-sessions.json", 4 * 1024 * 1024);
        let sessions = catalog_before["sessions"].as_object().unwrap();
        assert_eq!(sessions.len(), 1);
        let selected = sessions.get(&target.logical.to_string()).unwrap();
        let native_pid = before["native_pid"].as_u64().unwrap();
        assert!(native_pid > 0);
        let lease_generation: festerm_host_protocol::GenerationId =
            serde_json::from_value(before["generation"].clone()).unwrap();
        assert_eq!(lease_generation, target.generation);
        assert!(before["writer_epoch"].as_u64().unwrap() > 0);
        assert!(!before["last_attachment"].as_str().unwrap().is_empty());
        assert!(before["grant"].is_object());
        assert_eq!(selected["identity"]["pid"].as_u64().unwrap(), native_pid);
        let catalog_generation: festerm_host_protocol::GenerationId =
            serde_json::from_value(selected["generation"].clone()).unwrap();
        assert_eq!(catalog_generation, target.generation);
        // Catalog Identity stores PID/endpoint; its generation is the native
        // created_at_unix_ms. Verify the actual registry spelling as well.
        let running = festerm_sessiond::list_running_sessions_in(&fixture.root).unwrap();
        assert_eq!(running.len(), 1);
        assert!(running[0].session.pid > 0);
        assert_eq!(u64::from(running[0].session.pid), native_pid);
        assert!(running[0].session.created_at_unix_ms > 0);
        assert_eq!(
            running[0].session.created_at_unix_ms,
            target.generation.get()
        );
        eprintln!(
            "owned compact refusal fixture root={} pid={native_pid} generation={} writer_epoch={}",
            fixture.root.display(),
            target.generation.get(),
            before["writer_epoch"]
        );
        let prepares = Arc::new(AtomicUsize::new(0));
        let observed = prepares.clone();
        let root = fixture.root.clone();
        let original_lease = before.clone();
        let observed_lease = lease_name.clone();
        let observed_budgets = budgets.clone();
        // The old live/control route keeps its original policy source. This
        // static candidate uses an exact independently verified copy, rather
        // than racing the fixture's exclusive test mutex or retrying Attach.
        let (_, _, codec_policy) = verified(&fixture.policy);
        let terminal_backend = native::NativeTerminal::new(fixture.control(), codec_policy)
            .with_snapshot_encoder(move |_terminal| {
                assert_eq!(observed.fetch_add(1, Ordering::SeqCst), 0);
                let directory = storage::private_directory(&root, false).unwrap();
                let bytes =
                    storage::read_private(&directory, std::path::Path::new(&observed_lease), 4096)
                        .unwrap();
                let pending: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                assert!(!pending["pending"].is_null(), "actual native reservation");
                for field in [
                    "writer_epoch",
                    "last_attachment",
                    "native_pid",
                    "generation",
                    "grant",
                ] {
                    assert_eq!(pending[field], original_lease[field], "pending {field}");
                }
                assert!(
                    matches!(
                        observed_budgets.reserve(Resource::Snapshot, 1),
                        Err(ContractError::Busy)
                    ),
                    "actual native snapshot permit is still retained"
                );
                let frame = if sparse_wide {
                    let wide = Terminal::new(Dimensions::new(384, 2).unwrap())
                        .unwrap()
                        .recovery_clone();
                    let guard = snapshot::Guard::new(
                        std::time::Instant::now() + Duration::from_secs(15),
                        &|| false,
                    );
                    snapshot::encode(
                        &wide,
                        festerm_host_protocol::SnapshotRecoveryProfile::Compact32,
                        &guard,
                    )
                    .map_err(|_| std::io::Error::other("wide fixture encoding refused"))?
                } else {
                    assert_wide_resource_shape(&wide_fixture_model())
                };
                assert!(frame.len() <= HOST_SNAPSHOT_LIMIT);
                assert_eq!(
                    festerm_core::TerminalSemantics::from_wire_id(frame[0]).is_some(),
                    sparse_wide
                );
                Ok(frame)
            });
        let request = Envelope::new(
            fixture.policy.host.host.clone(),
            OperationId::new(),
            Request::Attach {
                target: target.clone(),
                attachment: AttachmentId::new(),
                takeover: true,
            },
        );
        // Legacy8 calls the unchanged old decoder. FF fails before model;
        // sparse wide legacy fails its existing geometry validation. Neither
        // returns PendingTerminal, so neither can send ADOPTED.
        let (refused, refused_server) = pending_once_with_backend(
            &fixture,
            &request,
            &budgets,
            &scheduler,
            Arc::new(terminal_backend),
        )
        .await;
        match refused {
            Err(Error::Io(std::io::ErrorKind::InvalidData)) => {}
            Err(error) => {
                panic!("old decoder must refuse codec payload with InvalidData; actual={error:?}")
            }
            Ok(_) => panic!("old decoder unexpectedly accepted incompatible codec payload"),
        }
        assert!(tokio::time::timeout(DEADLINE, refused_server)
            .await
            .expect("refused old client must retire native route")
            .unwrap()
            .is_err());
        wait_for_pending_clear(&fixture, &target).await;
        assert_eq!(
            prepares.load(Ordering::SeqCst),
            1,
            "one attachment preparation"
        );
        let cancelled = fixture.checkpoint(&lease_name, 4096);
        assert!(cancelled["pending"].is_null());
        for field in [
            "writer_epoch",
            "last_attachment",
            "native_pid",
            "generation",
            "grant",
        ] {
            assert_eq!(cancelled[field], before[field], "cancelled {field}");
        }
        // Use the same existing writer, never reconnect or acquire a new one.
        original.input(b"old-after\n").unwrap();
        until(&mut original, b"after:old-after").await;
        let after = fixture.checkpoint(&lease_name, 4096);
        for field in [
            "writer_epoch",
            "last_attachment",
            "native_pid",
            "generation",
            "grant",
        ] {
            assert_eq!(after[field], before[field], "continuing original {field}");
        }
        let catalog_after = fixture.checkpoint("host-sessions.json", 4 * 1024 * 1024);
        assert_eq!(catalog_after["sessions"], catalog_before["sessions"]);
        assert_eq!(
            catalog_after["last_generation"],
            catalog_before["last_generation"]
        );
        // The async route can return before its blocking actor has unwound.
        // Observe retirement, without reissuing any Attach/Ensure operation.
        tokio::time::timeout(DEADLINE, async {
            loop {
                match budgets.reserve(Resource::Snapshot, 1) {
                    Ok(slot) => {
                        drop(slot);
                        break;
                    }
                    Err(ContractError::Busy) => {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                    Err(error) => panic!("snapshot retirement observation: {error:?}"),
                }
            }
        })
        .await
        .expect("native cancellation must retire its actual snapshot permit");
        detached(&mut original).await;
        assert!(tokio::time::timeout(DEADLINE, original_server)
            .await
            .expect("owned original server must close after detach")
            .unwrap()
            .is_ok());
        drop(original);
        drop(control);
        assert!(tokio::time::timeout(DEADLINE, control_server)
            .await
            .expect("owned control server must close")
            .unwrap()
            .is_err());
        let root = fixture.root.clone();
        drop(fixture);
        assert!(!root.exists(), "owned native fixture must positively close");
        eprintln!(
            "compact old-client refusal retained original writer; owned fixture cleanup confirmed"
        );
    }

    #[tokio::test]
    #[ignore = "requires explicitly built owned native helper and fixture child"]
    async fn native_committed_observation_rechecks_contended_lease_without_readoption() {
        use festerm_sessiond::private_storage as storage;
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Mutex,
        };
        let mut fixture = NativeFixture::new(true);
        fixture.policy.capabilities.detach = true;
        let (backend, source) = fixture.backend();
        let budgets = Budgets::default();
        let scheduler = OutputScheduler::default();
        let (mut control, control_server) =
            fixture.connect(backend, source.clone(), &budgets).await;
        let mut creation = fixture.creation();
        creation.recipe.args = vec![
            "emit:ready".into(),
            "read-line".into(),
            "echo:observed".into(),
            "spin".into(),
        ];
        let target = create(&fixture, &mut control, creation).await;
        let lease_name = format!("host-daemon-{}.json", target.generation.get());
        let original_epoch = fixture.checkpoint(&lease_name, 4096)["writer_epoch"]
            .as_u64()
            .unwrap();
        let reads = Arc::new(AtomicUsize::new(0));
        let forced_busy = Arc::new(AtomicUsize::new(0));
        // The backend-owned File is the release-on-drop guard, even if the
        // assertion or worker fails. No channel/barrier can strand the actor.
        let held = Arc::new(Mutex::new(None::<std::fs::File>));
        let observed_reads = reads.clone();
        let observed_busy = forced_busy.clone();
        let observed_held = held.clone();
        let root = fixture.root.clone();
        let lock_name = format!("host-daemon-{}.lock", target.generation.get());
        let terminal_backend = native::NativeTerminal::new(fixture.control(), source)
            .with_committed_read_observer(move |stage| match stage {
                native::CommittedReadStage::Before => {
                    if observed_reads.fetch_add(1, Ordering::SeqCst) == 0 {
                        let directory = storage::private_directory(&root, false).unwrap();
                        let file = storage::open_private_file(
                            &directory,
                            std::path::Path::new(&lock_name),
                            false,
                        )
                        .unwrap();
                        let deadline = Instant::now() + Duration::from_secs(1);
                        loop {
                            match fs2::FileExt::try_lock_exclusive(&file) {
                                Ok(()) => break,
                                Err(error)
                                    if error.kind() == std::io::ErrorKind::WouldBlock
                                        && Instant::now() < deadline =>
                                {
                                    std::thread::sleep(Duration::from_millis(5));
                                }
                                Err(error) => panic!("owned outcome lock: {error:?}"),
                            }
                        }
                        *observed_held.lock().unwrap() = Some(file);
                    }
                }
                native::CommittedReadStage::Busy => {
                    if observed_held.lock().unwrap().take().is_some() {
                        observed_busy.fetch_add(1, Ordering::SeqCst);
                    }
                }
            });
        let request = Envelope::new(
            fixture.policy.host.host.clone(),
            OperationId::new(),
            Request::Attach {
                target: target.clone(),
                attachment: AttachmentId::new(),
                takeover: false,
            },
        );
        // Ensure does not promise a quiescent daemon lease. Force one refusal
        // before reservation, then reuse this exact request and observer backend
        // for the same bounded readiness wait used by the other native fixtures.
        let directory = storage::private_directory(&fixture.root, false).unwrap();
        let file = storage::open_private_file(
            &directory,
            std::path::Path::new(&format!("host-daemon-{}.lock", target.generation.get())),
            false,
        )
        .unwrap();
        let lock_deadline = Instant::now() + Duration::from_secs(1);
        loop {
            match fs2::FileExt::try_lock_exclusive(&file) {
                Ok(()) => break,
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        && Instant::now() < lock_deadline =>
                {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                Err(error) => panic!("owned initial admission lock: {error:?}"),
            }
        }
        let mut initial_busy = Some(file);
        let terminal_backend = Arc::new(terminal_backend);
        let deadline = Instant::now() + Duration::from_secs(8);
        let (mut pending, server) = loop {
            let (pending, server) = pending_once_with_backend(
                &fixture,
                &request,
                &budgets,
                &scheduler,
                terminal_backend.clone(),
            )
            .await;
            if matches!(pending, Err(Error::Refused(Refusal::Busy))) && Instant::now() < deadline {
                assert!(server.await.unwrap().is_err());
                if let Some(file) = initial_busy.take() {
                    assert_eq!(reads.load(Ordering::SeqCst), 0);
                    assert_eq!(forced_busy.load(Ordering::SeqCst), 0);
                    let unreserved = fixture.checkpoint(&lease_name, 4096);
                    assert!(unreserved["pending"].is_null());
                    assert_eq!(unreserved["writer_epoch"].as_u64().unwrap(), original_epoch);
                    drop(file);
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            } else {
                break (pending.unwrap(), server);
            }
        };
        assert!(initial_busy.is_none(), "initial contention was exercised");
        pending.take_snapshot().unwrap();
        let adopted = pending.adopt(&CancellationToken::new()).await;
        let mut terminal = match adopted {
            Ok(terminal) => terminal.spawn().unwrap(),
            Err(error) => {
                let server_result = tokio::time::timeout(Duration::from_secs(2), server).await;
                assert!(held.lock().unwrap().is_none());
                drop(control);
                assert!(control_server.await.unwrap().is_err());
                let root = fixture.root.clone();
                drop(fixture);
                assert!(
                    !root.exists(),
                    "owned fixture must positively close before reporting regression"
                );
                eprintln!("owned committed-read fixture cleanup confirmed");
                panic!("same adoption must survive read-only contention: actual={error:?}; server={server_result:?}; forced_busy={}", forced_busy.load(Ordering::SeqCst));
            }
        };
        assert_eq!(forced_busy.load(Ordering::SeqCst), 1);
        assert!(reads.load(Ordering::SeqCst) >= 2);
        let committed = fixture.checkpoint(&lease_name, 4096);
        assert!(committed["pending"].is_null());
        assert_eq!(
            committed["writer_epoch"].as_u64().unwrap(),
            original_epoch + 1,
            "one original adoption, no second Attach/Adopt"
        );
        terminal.input(b"once\n").unwrap();
        until(&mut terminal, b"observed:once").await;
        detached(&mut terminal).await;
        assert!(server.await.unwrap().is_ok());
        drop(control);
        assert!(control_server.await.unwrap().is_err());
        assert!(held.lock().unwrap().is_none());
        let root = fixture.root.clone();
        drop(fixture);
        assert!(!root.exists());
        eprintln!("owned committed-read fixture cleanup confirmed");
    }

    #[tokio::test]
    #[ignore = "requires explicitly built owned native helper and fixture child"]
    async fn native_active_writer_refuses_non_takeover_before_pending_takeover_and_retains_adoption_fences(
    ) {
        let mut fixture = NativeFixture::new(true);
        fixture.policy.capabilities.detach = true;
        let (backend, source) = fixture.backend();
        let budgets = Budgets::default();
        let scheduler = OutputScheduler::default();
        let (mut control, control_server) =
            fixture.connect(backend, source.clone(), &budgets).await;
        let mut creation = fixture.creation();
        creation.recipe.args = vec![
            "emit:ready".into(),
            "read-line".into(),
            "echo:before".into(),
            "read-line".into(),
            "echo:after".into(),
            "spin".into(),
        ];
        let target = create(&fixture, &mut control, creation).await;
        let mut stale = target.clone();
        stale.generation = GenerationId::new(target.generation.get() + 1).unwrap();
        let (refused, refused_server) =
            pending(&fixture, source.clone(), stale, false, &budgets, &scheduler).await;
        assert!(matches!(refused, Err(Error::Refused(Refusal::Stale))));
        assert!(refused_server.await.unwrap().is_err());
        let (mut old, old_server, _) = live(
            &fixture,
            source.clone(),
            target.clone(),
            false,
            &budgets,
            &scheduler,
        )
        .await;
        let lease_name = format!("host-daemon-{}.json", target.generation.get());
        let before_lease = fixture.checkpoint(&lease_name, 4096);
        assert!(before_lease["pending"].is_null());
        let before_record = fixture.checkpoint("host-sessions.json", 4 * 1024 * 1024);
        let request = Envelope::new(
            fixture.policy.host.host.clone(),
            OperationId::new(),
            Request::Attach {
                target: target.clone(),
                attachment: AttachmentId::new(),
                takeover: false,
            },
        );
        let (refused, refused_server) =
            pending_once(&fixture, source.clone(), &request, &budgets, &scheduler).await;
        assert!(
            matches!(refused, Err(Error::Refused(Refusal::Busy))),
            "refusal: {:?}",
            refused.as_ref().err()
        );
        assert!(refused_server.await.unwrap().is_err());
        assert_eq!(fixture.checkpoint(&lease_name, 4096), before_lease);
        assert_eq!(
            fixture.checkpoint("host-sessions.json", 4 * 1024 * 1024),
            before_record
        );
        let (new, new_server) = pending(&fixture, source, target, true, &budgets, &scheduler).await;
        let mut new = new.unwrap();
        new.take_snapshot().unwrap();
        old.input(b"old-before\n").unwrap();
        until(&mut old, b"before:old-before").await;
        let mut new = new
            .adopt(&CancellationToken::new())
            .await
            .unwrap()
            .spawn()
            .unwrap();
        let _ = old.input(b"must-not-replay");
        new.input(b"new-after\n").unwrap();
        let output = until(&mut new, b"after:new-after").await;
        assert!(!output.windows(15).any(|bytes| bytes == b"must-not-replay"));
        detached(&mut new).await;
        assert!(new_server.await.unwrap().is_ok());
        drop(old);
        let _ = old_server.await.unwrap();
        drop(control);
        assert!(control_server.await.unwrap().is_err());
    }

    #[tokio::test]
    #[ignore = "requires explicitly built owned native helper and fixture child"]
    async fn native_temporary_detach_and_pending_cancellation_keep_lease_meanings_distinct() {
        let mut fixture = NativeFixture::new(true);
        fixture.policy.capabilities.temporary = true;
        fixture.policy.capabilities.detach = true;
        let (backend, source) = fixture.backend();
        let budgets = Budgets::default();
        let scheduler = OutputScheduler::default();
        let (mut control, control_server) =
            fixture.connect(backend, source.clone(), &budgets).await;
        let mut creation = fixture.creation();
        creation.lifetime = Lifetime::Temporary {
            reconnect_grace_seconds: 60,
        };
        let initial_attachment = creation.attachment.clone();
        let target = create(&fixture, &mut control, creation).await;
        let (unadopted, pending_server) = pending_using(
            &fixture,
            source.clone(),
            target.clone(),
            initial_attachment.clone(),
            false,
            &budgets,
            &scheduler,
        )
        .await;
        let held_policy = source.0.clone().lock_owned().await;
        drop(unadopted.unwrap());
        assert!(pending_server.await.unwrap().is_err());
        drop(held_policy);
        wait_for_pending_clear(&fixture, &target).await;
        assert_eq!(
            festerm_sessiond::list_running_sessions_in(&fixture.root)
                .unwrap()
                .len(),
            1
        );
        let (old, old_server) = pending_using(
            &fixture,
            source.clone(),
            target.clone(),
            initial_attachment,
            false,
            &budgets,
            &scheduler,
        )
        .await;
        let mut old = old.unwrap();
        old.take_snapshot().unwrap();
        let old = old
            .adopt(&CancellationToken::new())
            .await
            .unwrap()
            .spawn()
            .unwrap();
        let old_lease = old.binding().lease.clone().unwrap();
        let (cancelled, cancelled_server) = pending(
            &fixture,
            source.clone(),
            target.clone(),
            true,
            &budgets,
            &scheduler,
        )
        .await;
        drop(cancelled.unwrap());
        assert!(cancelled_server.await.unwrap().is_err());
        wait_for_pending_clear(&fixture, &target).await;
        let (pending, server) = pending(&fixture, source, target, true, &budgets, &scheduler).await;
        let mut pending = pending.unwrap_or_else(|error| {
            panic!("HOST terminal stage=temporary-cancel/final-takeover actual={error:?}")
        });
        let snapshot = pending.take_snapshot().unwrap();
        let mut terminal = match pending.adopt(&CancellationToken::new()).await {
            Ok(terminal) => terminal.spawn().unwrap(),
            Err(error) => {
                let result = tokio::time::timeout(Duration::from_secs(2), server).await;
                panic!("owned adoption {error:?}; server={result:?}");
            }
        };
        drop(snapshot);
        let actual = terminal.binding().lease.as_ref().unwrap();
        assert_eq!(actual.epoch, old_lease.epoch.next().unwrap());
        assert_ne!(actual.attachment, old_lease.attachment);
        drop(old);
        let _ = old_server.await.unwrap();
        assert_eq!(
            festerm_sessiond::list_running_sessions_in(&fixture.root)
                .unwrap()
                .len(),
            1
        );
        detached(&mut terminal).await;
        assert!(server.await.unwrap().is_ok());
        tokio::time::timeout(Duration::from_secs(5), async {
            while !final_registry_empty(&fixture.root) {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .unwrap();
        drop(control);
        assert!(control_server.await.unwrap().is_err());
    }

    #[tokio::test]
    #[ignore = "requires explicitly built owned native helper and fixture child"]
    async fn native_revocation_tears_down_slow_output_without_stopping_persistent_shell() {
        let fixture = NativeFixture::new(true);
        let (backend, source) = fixture.backend();
        let budgets = Budgets::default();
        let scheduler = OutputScheduler::default();
        let (mut control, control_server) =
            fixture.connect(backend, source.clone(), &budgets).await;
        let mut creation = fixture.creation();
        creation.recipe.args = vec![
            "read-line".into(),
            "emit-repeat:100000:output-flood".into(),
            "spin".into(),
        ];
        let target = create(&fixture, &mut control, creation).await;
        let (terminal, server, _) = live(
            &fixture,
            source.clone(),
            target,
            false,
            &budgets,
            &scheduler,
        )
        .await;
        terminal.input(b"start\n").unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(
            !server.is_finished(),
            "slow output must remain live before revocation"
        );
        assert!(matches!(
            fresh_inventory(&mut control).await,
            Response::Inventory { .. }
        ));
        let mut policy = fixture.policy.clone();
        policy.remote_access = false;
        policy.grant_epoch = policy.grant_epoch.next().unwrap();
        tokio::time::timeout(Duration::from_secs(3), source.0.lock())
            .await
            .expect("timed out acquiring fixture policy lock for revocation")
            .replace(
                policy,
                &[crate::owner_auth::OwnerSigningKey::from_seed(&[17; 32]).public_key()],
            )
            .unwrap();
        assert!(tokio::time::timeout(Duration::from_secs(3), server)
            .await
            .unwrap()
            .unwrap()
            .is_err());
        assert_eq!(
            festerm_sessiond::list_running_sessions_in(&fixture.root)
                .unwrap()
                .len(),
            1
        );
        drop((terminal, control));
        assert!(control_server.await.unwrap().is_err());
    }
}

#[tokio::test]
async fn closed_initial_resize_retains_real_actor_eof_without_reclassifying_send_refusal() {
    let (stream, mut peer) = duplex(128 * 1024);
    let server = tokio::spawn(async move {
        let permit = permit();
        let request = handshake(&mut peer, &permit).await;
        assert_eq!(
            read_frame(&mut peer, &permit, true).await.unwrap().kind(),
            ADOPTED
        );
        write_contract(&mut peer, &permit, HOST_REPLY, &attached(&request))
            .await
            .unwrap();
    });
    let cancel = CancellationToken::new();
    let mut pending = establish(
        stream,
        permit(),
        binding(),
        OperationId::new(),
        target(),
        AttachmentId::new(),
        false,
        &cancel,
    )
    .await
    .unwrap();
    assert!(pending.take_snapshot().is_some());
    let mut terminal = pending.adopt(&cancel).await.unwrap().spawn().unwrap();
    server.await.unwrap();
    let cause = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Err(error) = terminal.try_next_event() {
                break error;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(cause, Error::Io(std::io::ErrorKind::UnexpectedEof));
    let send = terminal
        .resize(festerm_session::TerminalSize::new(80, 24).unwrap())
        .unwrap_err();
    assert_eq!(send, Error::Closed, "queue admission semantics stay closed");
    assert_eq!(terminal.failure_cause(send), cause);
    let busy = Error::Contract(ContractError::Busy);
    assert_eq!(
        terminal.failure_cause(busy),
        busy,
        "unrelated refusal is never replaced"
    );
}

#[test]
fn styled_native_grid_snapshot_exceeds_live_queue_and_roundtrips_losslessly() {
    let mut terminal = Terminal::new(Dimensions::new(119, 16).unwrap()).unwrap();
    terminal.ingest(b"\x1b[38;2;123;45;67m\x1b[48;2;9;87;65mstyled recovery\x1b[?2004h");
    for screen in 0..2 {
        if screen == 1 {
            terminal.ingest(b"\x1b[?1049h");
        }
        for row in 1..=16 {
            terminal.ingest(
                format!(
                    "\x1b[{row};1H\x1b[1;3;4;38;2;123;45;67;48;2;9;87;65m{}",
                    "X".repeat(119)
                )
                .as_bytes(),
            );
        }
    }
    let recovered = terminal.recovery_clone();
    let bytes = encode_snapshot_bounded(&recovered, HOST_SNAPSHOT_LIMIT).unwrap();
    assert!(
        bytes.len() > festerm_host_protocol::MAX_BYTES_PER_CLIENT,
        "encoded {}",
        bytes.len()
    );
    assert!(bytes.len() <= HOST_SNAPSHOT_LIMIT);
    assert_eq!(
        recovered.scrollback_stats().limit_bytes(),
        HOST_DECLARED_HISTORY_LIMIT
    );
    let decoded =
        crate::protocol::decode_snapshot_with_history_limit(&bytes, HOST_DECLARED_HISTORY_LIMIT)
            .unwrap();
    assert_eq!(
        serde_json::to_value(&decoded).unwrap(),
        serde_json::to_value(&recovered).unwrap()
    );
    assert!(
        encode_snapshot_bounded(&recovered, festerm_host_protocol::MAX_BYTES_PER_CLIENT).is_err()
    );
    validate(SNAPSHOT, HOST_SNAPSHOT_LIMIT, false).unwrap();
    assert!(validate(SNAPSHOT, HOST_SNAPSHOT_LIMIT + 1, false).is_err());
}

#[tokio::test]
async fn snapshot_prefix_refuses_oversize_before_body_and_releases_slot_on_partial_eof() {
    let budgets = Budgets::default();
    let permit = ConnectionPermit::reserve(&budgets).unwrap();
    let (mut stream, mut peer) = duplex(32);
    peer.write_u8(SNAPSHOT).await.unwrap();
    peer.write_u32((HOST_SNAPSHOT_LIMIT + 1) as u32)
        .await
        .unwrap();
    assert!(read_frame(&mut stream, &permit, false).await.is_err());
    assert!(permit.reserve_snapshot().is_ok());
    let (mut stream, mut peer) = duplex(32);
    peer.write_u8(SNAPSHOT).await.unwrap();
    peer.write_u32(HOST_SNAPSHOT_LIMIT as u32).await.unwrap();
    drop(peer);
    assert!(read_frame(&mut stream, &permit, false).await.is_err());
    assert!(permit.reserve_snapshot().is_ok());
}

#[tokio::test]
async fn snapshot_frame_slot_is_owned_by_frame_and_live_bytes_remain_independent() {
    let budgets = Budgets::default();
    let permit = ConnectionPermit::reserve(&budgets).unwrap();
    let (mut stream, mut peer) = duplex(64);
    peer.write_u8(SNAPSHOT).await.unwrap();
    peer.write_u32(1).await.unwrap();
    peer.write_u8(1).await.unwrap();
    let frame = read_frame(&mut stream, &permit, false).await.unwrap();
    assert!(matches!(
        permit.reserve_snapshot(),
        Err(ContractError::Busy)
    ));
    let live = permit
        .reserve_terminal_bytes(festerm_host_protocol::MAX_BYTES_PER_CLIENT)
        .unwrap();
    drop(frame);
    assert!(permit.reserve_snapshot().is_ok());
    drop(live);
}

/// Measurement only: this does not enlarge the production codec or execute a helper.
#[test]
#[ignore = "explicit bounded recovery-grid resource measurements"]
fn measure_wide_recovery_snapshot_sizes_without_changing_protocol_limits() {
    if let Some(case) = std::env::var_os("FESTERM_RECOVERY_MEASURE_CASE") {
        let case = case.to_str().expect("measurement case must be UTF-8");
        let phase = std::env::var("FESTERM_RECOVERY_MEASURE_PHASE")
            .unwrap_or_else(|_| "receiver".to_owned());
        measure_allocation_preflight_case(case, &phase);
        return;
    }
    for (columns, rows) in [(292, 64), (384, 90), (512, 64), (512, 128)] {
        for styled in [false, true] {
            for history in [false, true] {
                let mut terminal = Terminal::with_scrollback_limit(
                    Dimensions::new(columns, rows).unwrap(),
                    512 * 1024,
                )
                .unwrap();
                if history {
                    // Enough ordinary output to exercise bounded retained history.
                    for _ in 0..2048 {
                        terminal.ingest(format!("{}\r\n", "history-".repeat(32)).as_bytes());
                    }
                }
                for screen in 0..2 {
                    if screen == 1 {
                        terminal.ingest(b"\x1b[?1049h");
                    }
                    for row in 1..=rows {
                        let style = if styled {
                            "\x1b[1;3;4;38;2;123;45;67;48;2;9;87;65m"
                        } else {
                            "\x1b[0m"
                        };
                        terminal.ingest(
                            format!("\x1b[{row};1H{style}{}", "X".repeat(columns)).as_bytes(),
                        );
                    }
                }
                let recovered = terminal.recovery_clone();
                let mut count = MeasurementByteCounter(1); // TerminalSemantics wire byte.
                serde_json::to_writer(&mut count, &recovered).unwrap();
                let fits = count.0 <= HOST_SNAPSHOT_LIMIT;
                let native_bytes = festerm_sessiond::encode_recovery_snapshot_with_limit(
                    &recovered,
                    HOST_SNAPSHOT_LIMIT,
                )
                .ok()
                .map(|bytes| bytes.len());
                // Every candidate here is wider than the current codec. The
                // production refusal stays unchanged even when bytes fit.
                assert!(encode_snapshot_bounded(&recovered, HOST_SNAPSHOT_LIMIT).is_err());
                eprintln!(
                    "WIDE_SNAPSHOT_MEASUREMENT {}",
                    serde_json::json!({
                        "columns": columns, "rows": rows, "both_screens": true, "styled": styled,
                        "bounded_history": history, "grid_cells_per_screen": columns * rows,
                        "cell_struct_bytes": std::mem::size_of::<festerm_core::Cell>(),
                        "two_screen_cell_storage_lower_bound_bytes": 2 * columns * rows * std::mem::size_of::<festerm_core::Cell>(),
                        "native_bincode_prelude_bytes_with_8mib_payload_cap": native_bytes,
                        "json_bytes": count.0, "wire_limit_bytes": HOST_SNAPSHOT_LIMIT, "fits_wire_bytes": fits,
                        "history_charged_bytes": recovered.scrollback_stats().charged_bytes(),
                        "history_limit_bytes": recovered.scrollback_stats().limit_bytes(),
                        "current_codec_refused": true
                    })
                );
            }
        }
    }
}

struct MeasurementByteCounter(usize);
impl std::io::Write for MeasurementByteCounter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 = self
            .0
            .checked_add(bytes.len())
            .ok_or_else(|| std::io::Error::other("measurement overflow"))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// Measurement-only policy. No frame reader, native caller or production limit
// uses these values. One selected case/phase runs per existing test process.
const MEASUREMENT_SNAPSHOT_BYTES: usize = 32 * 1024 * 1024;
const MEASUREMENT_HISTORY_BYTES: usize = 8 * 1024 * 1024;

#[derive(Default, serde::Serialize)]
struct RecoveryDecodeMeasurement {
    preflight_ms: f64,
    model_decode_ms: f64,
    semantic_validation_ms: f64,
    restore_ms: f64,
    preflight_started: usize,
    model_decode_started: usize,
    restore_started: usize,
    estimated_storage_bytes: usize,
    observed_history_storage_bytes: usize,
    logical_history_charge_bytes: usize,
}

fn measurement_preflight(
    bytes: &[u8],
    stats: &mut RecoveryDecodeMeasurement,
) -> Result<festerm_core::TerminalSemantics, &'static str> {
    if bytes.len() > MEASUREMENT_SNAPSHOT_BYTES {
        return Err("frame_budget");
    }
    let (&semantics, json) = bytes.split_first().ok_or("semantics")?;
    let semantics = festerm_core::TerminalSemantics::from_wire_id(semantics).ok_or("semantics")?;
    let started = std::time::Instant::now();
    stats.preflight_started += 1;
    let result: Result<festerm_core::RecoveryAllocationCharges, &'static str> = (|| {
        // Scope ends BEFORE model allocation: no retained preflight scratch.
        let mut decoder = serde_json::Deserializer::from_slice(json);
        let charge = festerm_core::preflight_recovery_snapshot_allocations(
            &mut decoder,
            festerm_core::RecoveryAllocationLimits::measurement_candidate(),
        )
        .map_err(|_| "preflight")?;
        decoder.end().map_err(|_| "trailing")?;
        Ok(charge)
    })();
    stats.preflight_ms = started.elapsed().as_secs_f64() * 1000.0;
    let charge = result?;
    stats.estimated_storage_bytes = charge.estimated_storage_bytes();
    stats.observed_history_storage_bytes = charge.observed_history_storage_bytes();
    stats.logical_history_charge_bytes = charge.logical_history_charge_bytes();
    Ok(semantics)
}

fn measurement_decode_snapshot(
    bytes: &[u8],
    stats: &mut RecoveryDecodeMeasurement,
) -> Result<Terminal, &'static str> {
    let semantics = measurement_preflight(bytes, stats)?;
    let started = std::time::Instant::now();
    stats.model_decode_started += 1;
    let result = serde_json::from_slice::<Terminal>(&bytes[1..]).map_err(|_| "model_decode");
    stats.model_decode_ms = started.elapsed().as_secs_f64() * 1000.0;
    let mut terminal = result?;
    terminal.set_semantics(semantics);
    let started = std::time::Instant::now();
    let result = terminal
        .validate_recovery_snapshot()
        .map_err(|_| "semantic_validation");
    stats.semantic_validation_ms = started.elapsed().as_secs_f64() * 1000.0;
    result?;
    let size = terminal.dimensions();
    if size.columns() > 512
        || size.rows() > 128
        || terminal.scrollback_stats().charged_bytes() > MEASUREMENT_HISTORY_BYTES
        || terminal.scrollback_stats().limit_bytes() > 64 * 1024 * 1024
    {
        return Err("measurement_resource_policy");
    }
    let started = std::time::Instant::now();
    stats.restore_started += 1;
    terminal.restore_recovery_snapshot_allocations();
    stats.restore_ms = started.elapsed().as_secs_f64() * 1000.0;
    Ok(terminal)
}

fn measurement_source(case: &str) -> Terminal {
    let (columns, rows) = match case {
        "narrow" | "near-history" | "links" => (80, 24),
        "wide292" => (292, 64),
        "wide384" => (384, 90),
        "wide512" | "wide512-styled" | "wide512-history" | "wide512-over" => (512, 128),
        _ => (8, 3),
    };
    let history_limit = if matches!(case, "near-history" | "wide512-over") {
        MEASUREMENT_HISTORY_BYTES
    } else {
        512 * 1024
    };
    let mut terminal =
        Terminal::with_scrollback_limit(Dimensions::new(columns, rows).unwrap(), history_limit)
            .unwrap();
    if matches!(case, "near-history" | "wide512-history" | "wide512-over") {
        let line = format!("{}\r\n", "history-".repeat(32));
        for _ in 0..2048 {
            terminal.ingest(line.as_bytes());
        }
        if matches!(case, "near-history" | "wide512-over") {
            assert!(terminal.scrollback_stats().charged_bytes() > 7 * 1024 * 1024);
        }
    }
    let link = if matches!(case, "links" | "links-fit") {
        let prefix = "https://example.org/";
        Some(prefix.to_owned() + &"\"".repeat(2048 - prefix.len()))
    } else {
        None
    };
    for screen in 0..2 {
        if screen == 1 {
            terminal.ingest(b"\x1b[?1049h");
        }
        if let Some(link) = &link {
            terminal.ingest(format!("\x1b]8;;{link}\x07").as_bytes());
        }
        for row in 1..=rows {
            let style = if matches!(case, "wide512-styled" | "wide512-history" | "wide512-over") {
                "\x1b[1;3;4;38;2;123;45;67;48;2;9;87;65m"
            } else {
                "\x1b[0m"
            };
            terminal.ingest(format!("\x1b[{row};1H{style}").as_bytes());
            if case == "grapheme" {
                let cluster = "é".to_owned() + &"\u{0301}".repeat(127);
                assert_eq!(cluster.len(), 256);
                for _ in 0..columns {
                    terminal.ingest(cluster.as_bytes());
                }
            } else {
                terminal.ingest("X".repeat(columns).as_bytes());
            }
        }
    }
    if case == "title" {
        terminal.ingest(format!("\x1b]0;{}\x07", "🙂".repeat(256)).as_bytes());
    }
    if case == "partial" {
        terminal.ingest(b"\x1b]0;unfinished");
    }
    terminal
}

fn measurement_fixture_bytes(source: &Terminal, case: &str) -> Vec<u8> {
    let mut bytes = encode_snapshot_for_measurement(source, MEASUREMENT_SNAPSHOT_BYTES).unwrap();
    match case {
        "frame32" | "frame32plus" => {
            let size = MEASUREMENT_SNAPSHOT_BYTES + usize::from(case == "frame32plus");
            bytes.reserve_exact(size - bytes.len());
            bytes.resize(size, b' ');
        }
        "invalid-capacity" | "invalid-queue" | "invalid-action" | "invalid-cells"
        | "invalid-lines" => {
            // Dev-only bounded fixture mutation. No model/Value tree is decoded.
            let text = std::str::from_utf8(&bytes[1..]).unwrap();
            let (needle, replacement) = match case {
                "invalid-capacity" => (
                    "\"text_capacity_bytes\":24".to_owned(),
                    format!("\"text_capacity_bytes\":{}", usize::MAX),
                ),
                "invalid-queue" => (
                    "\"input_queue\":[]".to_owned(),
                    "\"input_queue\":[1]".to_owned(),
                ),
                "invalid-action" => (
                    "\"osc_action\":null".to_owned(),
                    format!("\"osc_action\":{{\"SetTitle\":\"{}\"}}", "x".repeat(1025)),
                ),
                "invalid-cells" => {
                    // Duplicate projected field refuses before any model, even
                    // though its arbitrary element payload is much larger.
                    (
                        "\"cells\":[".to_owned(),
                        "\"cells\":[],\"cells\":[".to_owned(),
                    )
                }
                "invalid-lines" => (
                    "\"lines\":[]".to_owned(),
                    format!("\"lines\":[{}]", vec!["{}"; 100_000].join(",")),
                ),
                _ => unreachable!(),
            };
            assert!(text.contains(&needle), "fixture path must exist");
            let changed = text.replacen(&needle, &replacement, 1);
            let mut output = vec![bytes[0]];
            output.extend_from_slice(changed.as_bytes());
            bytes = output;
        }
        "unknown-string" | "unknown-escaped" | "unknown-key" | "unknown-deep"
        | "unknown-number" => {
            assert_eq!(bytes.pop(), Some(b'}'));
            let remaining = MEASUREMENT_SNAPSHOT_BYTES - bytes.len() - 64;
            match case {
                "unknown-key" => {
                    bytes.extend_from_slice(b",\"");
                    for _ in 0..remaining / 6 {
                        bytes.extend_from_slice(b"\\u0061");
                    }
                    bytes.extend_from_slice(b"\":null}");
                }
                "unknown-deep" => {
                    bytes.extend_from_slice(b",\"measurement_unknown\":");
                    let depth = remaining / 2;
                    bytes.extend(std::iter::repeat_n(b'[', depth));
                    bytes.extend_from_slice(b"null");
                    bytes.extend(std::iter::repeat_n(b']', depth));
                    bytes.push(b'}');
                }
                "unknown-number" => {
                    bytes.extend_from_slice(b",\"measurement_unknown\":1e");
                    bytes.extend(std::iter::repeat_n(b'9', remaining));
                    bytes.push(b'}');
                }
                _ => {
                    bytes.extend_from_slice(b",\"measurement_unknown\":\"");
                    if case == "unknown-escaped" {
                        for _ in 0..remaining / 6 {
                            bytes.extend_from_slice(b"\\u0061");
                        }
                    } else {
                        bytes.extend(std::iter::repeat_n(b'a', remaining));
                    }
                    bytes.extend_from_slice(b"\"}");
                }
            }
            assert!(bytes.len() <= MEASUREMENT_SNAPSHOT_BYTES);
        }
        _ => {}
    }
    bytes
}

fn measure_allocation_preflight_case(case: &str, phase: &str) {
    assert!(
        [
            "narrow",
            "wide292",
            "wide384",
            "wide512",
            "wide512-styled",
            "wide512-history",
            "wide512-over",
            "near-history",
            "grapheme",
            "links",
            "links-fit",
            "title",
            "partial",
            "unknown-string",
            "unknown-escaped",
            "unknown-key",
            "unknown-deep",
            "unknown-number",
            "frame32",
            "frame32plus",
            "invalid-capacity",
            "invalid-queue",
            "invalid-action",
            "invalid-cells",
            "invalid-lines",
        ]
        .contains(&case),
        "select one closed measurement case"
    );
    assert!(
        [
            "sender-native",
            "native-read",
            "sender-json",
            "preflight",
            "receiver",
            "pending-adoption"
        ]
        .contains(&phase),
        "select one closed phase"
    );
    let started = std::time::Instant::now();
    let source = measurement_source(case);
    let source_setup_ms = started.elapsed().as_secs_f64() * 1000.0;
    let size = source.dimensions();
    let history_charge = source.scrollback_stats().charged_bytes();
    let counted = std::time::Instant::now();
    let mut count = MeasurementByteCounter(1);
    serde_json::to_writer(&mut count, &source).unwrap();
    let json_size = count.0;
    let json_count_ms = counted.elapsed().as_secs_f64() * 1000.0;
    let mut stats = RecoveryDecodeMeasurement::default();
    let mut native_bytes = None;
    let mut candidate_bytes = None;
    let mut candidate_capacity = None;
    let mut native_capacity = None;
    let mut native_failure_category = None;
    let mut native_encode_ms = 0.0;
    let mut native_read_ms = 0.0;
    let mut json_encode_ms = 0.0;
    let result;
    if matches!(phase, "sender-native" | "native-read") {
        // Actual encoder internally clones. Do NOT retain another recovery_clone.
        let encoded_at = std::time::Instant::now();
        let encoded =
            festerm_sessiond::encode_recovery_snapshot_with_limit(&source, HOST_SNAPSHOT_LIMIT);
        native_encode_ms = encoded_at.elapsed().as_secs_f64() * 1000.0;
        match encoded {
            Ok(encoded) if phase == "sender-native" => {
                native_bytes = Some(encoded.len());
                native_capacity = Some(encoded.capacity());
                std::hint::black_box((&source, &encoded));
                result = Ok(());
            }
            Ok(encoded) => {
                native_bytes = Some(encoded.len());
                native_capacity = Some(encoded.capacity());
                drop(source);
                let read_at = std::time::Instant::now();
                let mut reader = std::io::Cursor::new(&encoded);
                // Real owned native read component; its general768MiB reader is
                // NOT an8MiB HOST admission test. Input was already capped above.
                let decoded = festerm_sessiond::read_attach_recovery_terminal(
                    &mut reader,
                    festerm_sessiond::PROTOCOL_VERSION,
                    festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                    std::time::Instant::now() + Duration::from_secs(15),
                )
                .expect("owned native fixture decode")
                .expect("snapshot present");
                native_read_ms = read_at.elapsed().as_secs_f64() * 1000.0;
                assert_eq!(decoded.dimensions(), size);
                std::hint::black_box(&decoded);
                result = Ok(());
            }
            Err(error) => {
                native_failure_category = Some(error.recovery_failure_category());
                result = Err("native_refusal");
            }
        }
    } else if json_size > MEASUREMENT_SNAPSHOT_BYTES {
        // Count first; bounded writer refuses before a completed oversized frame.
        let encoded_at = std::time::Instant::now();
        assert!(encode_snapshot_for_measurement(&source, MEASUREMENT_SNAPSHOT_BYTES).is_err());
        json_encode_ms = encoded_at.elapsed().as_secs_f64() * 1000.0;
        result = Err("json_byte_budget");
    } else {
        let encoded_at = std::time::Instant::now();
        let bytes = measurement_fixture_bytes(&source, case);
        json_encode_ms = encoded_at.elapsed().as_secs_f64() * 1000.0;
        candidate_bytes = Some(bytes.len());
        candidate_capacity = Some(bytes.capacity());
        // Source retained only for sender's real source+frame+validation-model
        // overlap. Receiver/pending phases discard the setup source first.
        let sender_source = if phase == "sender-json" {
            Some(source)
        } else {
            drop(source);
            None
        };
        let old_frontend = if phase == "pending-adoption" {
            Some(Terminal::with_scrollback_limit(size, MEASUREMENT_HISTORY_BYTES).unwrap())
        } else {
            None
        };
        if phase == "preflight" {
            result = measurement_preflight(&bytes, &mut stats).map(drop);
        } else {
            result = measurement_decode_snapshot(&bytes, &mut stats).map(|decoded| {
                std::hint::black_box((&decoded, &old_frontend, &sender_source, &bytes));
            });
        }
    }
    eprintln!(
        "WIDE_ALLOCATION_MEASUREMENT {}",
        serde_json::json!({
            "case": case, "phase": phase, "outcome": result.err().unwrap_or("component_pass"),
            "columns": size.columns(), "rows": size.rows(), "both_screens": true,
            "json_size_counted": json_size, "candidate_frame_bytes": candidate_bytes,
            "candidate_frame_capacity_bytes": candidate_capacity,
            "native_bincode_bytes_admitted_at8mib": native_bytes, "native_buffer_capacity_bytes": native_capacity, "history_charged_bytes": history_charge,
            "candidate_measurement_cap": MEASUREMENT_SNAPSHOT_BYTES, "production_cap_unchanged": HOST_SNAPSHOT_LIMIT,
            "decode": &stats, "source_setup_ms": source_setup_ms, "json_count_ms": json_count_ms,
            "native_encode_ms": native_encode_ms, "native_read_ms": native_read_ms, "json_encode_or_fixture_setup_ms": json_encode_ms,
            "native_failure_category": native_failure_category,
            "total_including_setup_ms": started.elapsed().as_secs_f64()*1000.0,
            "deadline_seconds_unchanged": 15, "end_to_end_qualified": false,
            "process_peak_includes_setup": true, "old_frontend_is_model_simulation": phase=="pending-adoption",
            "native_reader_retains_test_Cursor_backing": phase=="native-read",
            "normalizer_and_completed_actions_policy_provisional": true,
            "production_refusal_assertions_retained_in_default16case_fixture": true,
        })
    );
    // Emit the actual finite result BEFORE enforcing case expectations so a
    // first unexpected refusal remains attributable in raw measurement output.
    if matches!(
        case,
        "invalid-capacity"
            | "invalid-queue"
            | "invalid-action"
            | "invalid-cells"
            | "invalid-lines"
            | "frame32plus"
    ) && !matches!(phase, "sender-native" | "native-read")
    {
        assert!(result.is_err());
        assert_eq!(stats.model_decode_started, 0);
        assert_eq!(stats.restore_started, 0);
    } else if !matches!(phase, "sender-native" | "native-read")
        && json_size <= MEASUREMENT_SNAPSHOT_BYTES
    {
        assert_eq!(
            result,
            Ok(()),
            "fitting valid component unexpectedly refused"
        );
    }
}

#[test]
fn measurement_preflight_precedes_model_and_semantics_precede_restore() {
    let source = measurement_source("narrow");
    for case in [
        "invalid-capacity",
        "invalid-queue",
        "invalid-action",
        "invalid-cells",
        "invalid-lines",
    ] {
        let bytes = measurement_fixture_bytes(&source, case);
        let mut stats = RecoveryDecodeMeasurement::default();
        assert!(measurement_decode_snapshot(&bytes, &mut stats).is_err());
        assert_eq!(stats.model_decode_started, 0);
        assert_eq!(stats.restore_started, 0);
    }
    let valid = measurement_fixture_bytes(&source, "narrow");
    let mut trailing = valid.clone();
    trailing.extend_from_slice(b" null");
    let mut stats = RecoveryDecodeMeasurement::default();
    assert_eq!(
        measurement_decode_snapshot(&trailing, &mut stats).err(),
        Some("trailing")
    );
    assert_eq!(stats.model_decode_started, 0);
    assert_eq!(stats.restore_started, 0);
    let text = std::str::from_utf8(&valid[1..]).unwrap();
    assert!(text.contains("\"limit_bytes\":524288"));
    let changed = text.replacen("\"limit_bytes\":524288", "\"limit_bytes\":67108865", 1);
    let mut over_policy = vec![valid[0]];
    over_policy.extend_from_slice(changed.as_bytes());
    let mut stats = RecoveryDecodeMeasurement::default();
    assert_eq!(
        measurement_decode_snapshot(&over_policy, &mut stats).err(),
        Some("measurement_resource_policy")
    );
    assert_eq!(stats.model_decode_started, 1);
    assert_eq!(stats.restore_started, 0);
    let source = measurement_source("title");
    let bytes = measurement_fixture_bytes(&source, "title");
    let mut value: serde_json::Value = serde_json::from_slice(&bytes[1..]).unwrap();
    value["title"] = serde_json::json!("x".repeat(257));
    let mut invalid = vec![bytes[0]];
    invalid.extend_from_slice(&serde_json::to_vec(&value).unwrap());
    let mut stats = RecoveryDecodeMeasurement::default();
    assert_eq!(
        measurement_decode_snapshot(&invalid, &mut stats).err(),
        Some("semantic_validation")
    );
    assert_eq!(stats.model_decode_started, 1);
    assert_eq!(stats.restore_started, 0);
}

#[test]
fn measurement_valid_snapshot_uses_one_model_decode_and_restore() {
    let source = measurement_source("narrow");
    let bytes = measurement_fixture_bytes(&source, "narrow");
    let mut stats = RecoveryDecodeMeasurement::default();
    let decoded = measurement_decode_snapshot(&bytes, &mut stats).unwrap();
    assert_eq!(decoded, source);
    assert_eq!(stats.model_decode_started, 1);
    assert_eq!(stats.restore_started, 1);
}
