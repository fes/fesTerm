use super::*;
use festerm_core::Dimensions;
use festerm_host_protocol::{
    Cursor, Envelope, Epoch, GenerationId, HostId, Lifetime, LogicalSessionId, Refusal,
};
use festerm_tunnel_client::host_control::{read_frame, write_frame};
use tokio::io::DuplexStream;

fn binding() -> Binding {
    Binding::new(HostId::new(), "github:1234".into(), "host-endpoint".into()).unwrap()
}

fn scope() -> Scope {
    Scope {
        request: OperationId::new(),
        generation: 1,
        binding: binding(),
    }
}

fn terminal() -> Terminal {
    Terminal::new(Dimensions::new(80, 24).unwrap()).unwrap()
}

fn summary() -> SessionSummary {
    SessionSummary {
        target: Target {
            logical: LogicalSessionId::new(),
            generation: GenerationId::new(42).unwrap(),
        },
        name: "Existing shared shell".into(),
        lifetime: Lifetime::Persistent {},
        attached: false,
    }
}

async fn reply(peer: &mut DuplexStream, budgets: &Budgets, body: Response) -> Envelope<Request> {
    let request: Envelope<Request> = read_frame(peer, budgets).await.unwrap().decode().unwrap();
    write_frame(
        peer,
        budgets,
        &Envelope::new(request.host.clone(), request.operation.clone(), body),
    )
    .await
    .unwrap();
    request
}

async fn hello(peer: &mut DuplexStream, budgets: &Budgets, inventory: bool) {
    let request = reply(
        peer,
        budgets,
        Response::Capabilities {
            capabilities: Capabilities {
                inventory,
                ..Capabilities::default()
            },
        },
    )
    .await;
    assert!(matches!(request.body, Request::Capabilities {}));
}

fn client(stream: DuplexStream) -> ControlClient<DuplexStream> {
    ControlClient::on_authenticated_stream(
        stream,
        binding(),
        ConnectionPermit::reserve(&Budgets::default()).unwrap(),
    )
}

#[test]
fn selected_host_worker_refuses_foreign_scope_before_vault_or_network_and_releases_budget() {
    use crate::owner_auth::PinnedHost;
    use festerm_host_protocol::PrincipalId;
    use russh::keys::{Algorithm, HashAlg, PrivateKey};
    let key = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519).unwrap();
    let public = key.public_key().to_openssh().unwrap();
    let public = public.split_whitespace().nth(1).unwrap();
    let approved = OwnerBinding {
        installation: HostId::new().to_string(),
        host: PinnedHost {
            host: HostId::new(),
            host_key_fingerprint: key.public_key().fingerprint(HashAlg::Sha256).to_string(),
        },
        account: "github:1234".into(),
        principal: PrincipalId::new(),
    };
    let destination = Binding::new(
        approved.host.host.clone(),
        approved.account.clone(),
        "owned-endpoint".into(),
    )
    .unwrap();
    let endpoint: TunnelEndpoint = serde_json::from_value(serde_json::json!({
        "connectionMode": "TunnelRelay", "hostId": "owned-relay-host",
        "hostPublicKeys": [public], "clientRelayUri": "wss://example.invalid/client"
    }))
    .unwrap();
    let context = ApprovedContext::from_protected_approval(
        approved,
        SecretReference::generate(),
        endpoint,
        22,
        Zeroizing::new("fixture-token".into()),
        destination,
    )
    .unwrap();
    let budgets = Budgets::default();
    let result = Worker::start(
        context,
        scope(),
        Operation::Inventory,
        &budgets,
        Arc::new(|| {
            panic!("a refused worker cannot notify or execute");
        }),
    );
    assert!(matches!(result, Err(Failure::BindingMismatch)));
    let permits: Vec<_> = (0..festerm_host_protocol::MAX_CLIENTS)
        .map(|_| ConnectionPermit::reserve(&budgets).unwrap())
        .collect();
    assert!(ConnectionPermit::reserve(&budgets).is_err());
    drop(permits);
    assert!(ConnectionPermit::reserve(&budgets).is_ok());
}

#[test]
fn selected_host_worker_account_request_generation_and_lock_fence_late_results() {
    for change in 0..4 {
        let scope = scope();
        let (sender, events) = flume::bounded(2);
        let intent = Arc::new(EndIntent::new(
            &super::creation_tests::context(),
            summary().target,
        ));
        let worker = Worker {
            end_intent: Some(Arc::new(ending::EndAttempt::new(intent))),
            scope: scope.clone(),
            cancel: CancellationToken::new(),
            ordinary_guard: None,
            events,
        };
        sender
            .try_send(Completion {
                scope: scope.clone(),
                outcome: Outcome::Failed(Failure::MissingApproval),
            })
            .unwrap_or_else(|_| panic!("bounded event slot"));
        let finite = worker
            .end_failure_diagnostic(
                &scope,
                Failure::Control(Error::from(std::io::Error::other(
                    "https://secret.invalid/private ghp_secret target=private",
                ))),
            )
            .unwrap();
        assert_eq!(finite.class, "offline");
        assert_eq!(finite.io_kind, "other");
        assert!(!format!("{finite:?}").contains("secret"));
        let mut current = scope;
        assert!(worker
            .end_failure_diagnostic(&current, Failure::Control(Error::Deadline))
            .is_some());
        match change {
            0 => current.request = OperationId::new(),
            1 => current.generation += 1,
            2 => current.binding = binding(),
            _ => worker.cancel(),
        }
        assert!(worker
            .end_failure_diagnostic(&current, Failure::Control(Error::Deadline))
            .is_none());
        assert!(worker.try_receive(&current).is_none());
        assert!(worker.cancel.is_cancelled());
    }
}

#[tokio::test]
async fn selected_host_inventory_preserves_unknowns_and_original_request_without_attachment() {
    let (stream, mut peer) = tokio::io::duplex(8192);
    let operation = OperationId::new();
    let expected = operation.clone();
    let session = summary();
    let unknown = summary().target;
    let expected_session = session.clone();
    let expected_unknown = unknown.clone();
    let server = tokio::spawn(async move {
        let budgets = Budgets::default();
        hello(&mut peer, &budgets, true).await;
        let request = reply(
            &mut peer,
            &budgets,
            Response::Inventory {
                page: InventoryPage {
                    snapshot: OperationId::new(),
                    authorization_epoch: Epoch::new(1).unwrap(),
                    sessions: vec![session],
                    unknown: vec![unknown],
                    next: None,
                },
            },
        )
        .await;
        assert_eq!(request.operation, expected);
        assert_eq!(request.body, Request::List { cursor: None });
    });
    let inventory =
        inventory_authenticated(&mut client(stream), operation, &CancellationToken::new())
            .await
            .unwrap();
    assert_eq!(inventory.sessions, vec![expected_session]);
    assert_eq!(inventory.unknown, vec![expected_unknown]);
    assert!(!inventory.capabilities.ensure && !inventory.capabilities.create);
    server.await.unwrap();
}

#[tokio::test]
async fn selected_host_inventory_fetches_enabled_shared_profiles_after_sessions() {
    let (stream, mut peer) = tokio::io::duplex(8192);
    let budgets = Budgets::default();
    let expected = festerm_host_protocol::ProfileSummary {
        logical: LogicalSessionId::new(),
        revision: Epoch::new(4).unwrap(),
        name: "shared-shell".into(),
    };
    let expected_profile = expected.clone();
    let server = tokio::spawn(async move {
        let capabilities = Capabilities {
            inventory: true,
            profiles: true,
            ensure_profile: true,
            attach: true,
            issuance_epoch: Some(Epoch::new(2).unwrap()),
            ..Capabilities::default()
        };
        let request = reply(&mut peer, &budgets, Response::Capabilities { capabilities }).await;
        assert!(matches!(request.body, Request::Capabilities {}));
        let request = reply(
            &mut peer,
            &budgets,
            Response::Inventory {
                page: InventoryPage {
                    snapshot: OperationId::new(),
                    authorization_epoch: Epoch::new(2).unwrap(),
                    sessions: Vec::new(),
                    unknown: Vec::new(),
                    next: None,
                },
            },
        )
        .await;
        assert_eq!(request.body, Request::List { cursor: None });
        let request = reply(
            &mut peer,
            &budgets,
            Response::Profiles {
                profiles: vec![expected_profile.clone()],
            },
        )
        .await;
        assert_eq!(request.body, Request::ListProfiles {});
    });

    let inventory = inventory_authenticated(
        &mut client(stream),
        OperationId::new(),
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(inventory.sessions.is_empty());
    assert_eq!(inventory.profiles, vec![expected]);
    server.await.unwrap();
}

#[tokio::test]
async fn selected_host_inventory_collects_current_pages_with_the_original_request_and_unknowns() {
    let (stream, mut peer) = tokio::io::duplex(32768);
    let operation = OperationId::new();
    let expected_operation = operation.clone();
    let mut sessions: Vec<_> = (0..=PAGE_SIZE).map(|_| summary()).collect();
    sessions.sort_by(|a, b| a.target.logical.cmp(&b.target.logical));
    let expected_sessions = sessions.clone();
    let unknown = summary().target;
    let expected_unknown = unknown.clone();
    let server = tokio::spawn(async move {
        let budgets = Budgets::default();
        hello(&mut peer, &budgets, true).await;
        let snapshot = OperationId::new();
        let last = sessions.split_off(PAGE_SIZE);
        for (page, expected_cursor) in [
            (
                InventoryPage {
                    snapshot: snapshot.clone(),
                    authorization_epoch: Epoch::new(1).unwrap(),
                    sessions,
                    unknown: vec![unknown.clone()],
                    next: Some(Cursor {
                        snapshot: snapshot.clone(),
                        offset: 16,
                    }),
                },
                None,
            ),
            (
                InventoryPage {
                    snapshot: snapshot.clone(),
                    authorization_epoch: Epoch::new(1).unwrap(),
                    sessions: last,
                    unknown: vec![unknown],
                    next: None,
                },
                Some(Cursor {
                    snapshot,
                    offset: 16,
                }),
            ),
        ] {
            let request = reply(&mut peer, &budgets, Response::Inventory { page }).await;
            assert_eq!(request.operation, expected_operation);
            assert_eq!(
                request.body,
                Request::List {
                    cursor: expected_cursor
                }
            );
        }
    });
    let inventory =
        inventory_authenticated(&mut client(stream), operation, &CancellationToken::new())
            .await
            .unwrap();
    assert_eq!(inventory.sessions, expected_sessions);
    assert_eq!(inventory.unknown, vec![expected_unknown]);
    server.await.unwrap();
}

#[tokio::test]
async fn selected_host_inventory_refusals_never_become_authoritative_absence() {
    for reason in [
        Refusal::Denied,
        Refusal::Revoked,
        Refusal::Busy,
        Refusal::Offline,
        Refusal::Unknown,
        Refusal::Incompatible,
        Refusal::OutcomeUncertain,
    ] {
        let (stream, mut peer) = tokio::io::duplex(8192);
        let server = tokio::spawn(async move {
            let budgets = Budgets::default();
            hello(&mut peer, &budgets, true).await;
            reply(&mut peer, &budgets, Response::Refused { reason }).await;
        });
        assert_eq!(
            inventory_authenticated(
                &mut client(stream),
                OperationId::new(),
                &CancellationToken::new(),
            )
            .await
            .unwrap_err(),
            Error::Refused(reason)
        );
        server.await.unwrap();
    }
}

#[tokio::test]
async fn selected_host_inventory_rejects_cross_page_epoch_drift() {
    let (stream, mut peer) = tokio::io::duplex(32768);
    let server = tokio::spawn(async move {
        let budgets = Budgets::default();
        hello(&mut peer, &budgets, true).await;
        let snapshot = OperationId::new();
        let mut sessions: Vec<_> = (0..PAGE_SIZE).map(|_| summary()).collect();
        sessions.sort_by(|a, b| a.target.logical.cmp(&b.target.logical));
        reply(
            &mut peer,
            &budgets,
            Response::Inventory {
                page: InventoryPage {
                    snapshot: snapshot.clone(),
                    authorization_epoch: Epoch::new(1).unwrap(),
                    sessions,
                    unknown: vec![],
                    next: Some(Cursor {
                        snapshot: snapshot.clone(),
                        offset: 16,
                    }),
                },
            },
        )
        .await;
        let request = reply(
            &mut peer,
            &budgets,
            Response::Inventory {
                page: InventoryPage {
                    snapshot: snapshot.clone(),
                    authorization_epoch: Epoch::new(2).unwrap(),
                    sessions: vec![],
                    unknown: vec![],
                    next: None,
                },
            },
        )
        .await;
        assert_eq!(
            request.body,
            Request::List {
                cursor: Some(Cursor {
                    snapshot,
                    offset: 16
                }),
            }
        );
    });
    assert_eq!(
        inventory_authenticated(
            &mut client(stream),
            OperationId::new(),
            &CancellationToken::new(),
        )
        .await
        .unwrap_err(),
        Error::Contract(ContractError::Stale)
    );
    server.await.unwrap();
}

#[tokio::test]
async fn selected_host_inventory_unsupported_and_cancelled_do_not_start_a_list() {
    let (stream, mut peer) = tokio::io::duplex(8192);
    let server = tokio::spawn(async move {
        hello(&mut peer, &Budgets::default(), false).await;
        use tokio::io::AsyncReadExt;
        assert!(peer.read_u8().await.is_err());
    });
    assert_eq!(
        inventory_authenticated(
            &mut client(stream),
            OperationId::new(),
            &CancellationToken::new(),
        )
        .await
        .unwrap_err(),
        Error::Refused(Refusal::Unsupported)
    );
    server.await.unwrap();
    let (stream, _peer) = tokio::io::duplex(8192);
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert_eq!(
        inventory_authenticated(&mut client(stream), OperationId::new(), &cancel)
            .await
            .unwrap_err(),
        Error::Cancelled
    );
}

#[tokio::test]
async fn selected_host_snapshot_adoption_fences_request_account_generation_and_cancel() {
    for change in 0..4 {
        let original = scope();
        let mut current = original.clone();
        match change {
            0 => current.request = OperationId::new(),
            1 => current.generation += 1,
            2 => current.binding = binding(),
            _ => {}
        }
        let (acknowledge, adopted) = tokio::sync::oneshot::channel();
        let mut presented = terminal();
        presented.ingest(b"original frontend");
        let mut recovered = terminal();
        recovered.ingest(b"recovered frontend");
        let adoption = Adoption {
            scope: original,
            terminal: recovered,
            acknowledge,
            _snapshot_permit: Arc::new(
                ConnectionPermit::reserve(&Budgets::default())
                    .unwrap()
                    .reserve_snapshot()
                    .unwrap(),
            ),
        };
        if change == 3 {
            drop(adopted);
        }
        assert_eq!(
            adoption.adopt_into(&current, &mut presented),
            Err(Failure::Control(Error::Contract(ContractError::Stale)))
        );
        assert!(presented
            .text_snapshot()
            .text()
            .contains("original frontend"));
    }
    let current = scope();
    let (acknowledge, adopted) = tokio::sync::oneshot::channel();
    let mut recovered = terminal();
    recovered.ingest(b"actually adopted");
    let adoption = Adoption {
        scope: current.clone(),
        terminal: recovered,
        acknowledge,
        _snapshot_permit: Arc::new(
            ConnectionPermit::reserve(&Budgets::default())
                .unwrap()
                .reserve_snapshot()
                .unwrap(),
        ),
    };
    let mut presented = terminal();
    adoption.adopt_into(&current, &mut presented).unwrap();
    assert!(presented
        .text_snapshot()
        .text()
        .contains("actually adopted"));
    adopted.await.unwrap();
}

#[tokio::test]
async fn native_owner_key_prompt_budget_and_cancellation_keep_real_worker_charged() {
    for outcome in ["success", "deadline", "cancel"] {
        let budgets = Budgets::default();
        let permit = ConnectionPermit::reserve(&budgets).unwrap();
        let occupied: Vec<_> = (0..3)
            .map(|_| ConnectionPermit::reserve(&budgets).unwrap())
            .collect();
        let cancel = CancellationToken::new();
        let worker_cancel = cancel.clone();
        let (ready, started) = std::sync::mpsc::sync_channel(1);
        let (release, blocked) = std::sync::mpsc::sync_channel(1);
        let task = tokio::spawn(async move {
            open_native_owner_key(permit, &worker_cancel, move || {
                ready.send(()).unwrap();
                blocked.recv_timeout(Duration::from_secs(5)).unwrap();
                Ok("native key")
            })
            .await
        });
        tokio::task::yield_now().await;
        started.recv_timeout(Duration::from_secs(5)).unwrap();
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(16)).await;
        tokio::task::yield_now().await;
        assert!(
            !task.is_finished(),
            "normal vault interaction exceeds old 15s"
        );
        assert!(ConnectionPermit::reserve(&budgets).is_err());
        if outcome == "deadline" {
            tokio::time::advance(NATIVE_OWNER_KEY_BUDGET).await;
        } else if outcome == "cancel" {
            cancel.cancel();
        }
        tokio::time::resume();
        if outcome == "success" {
            release.send(()).unwrap();
            let (key, permit) = task.await.unwrap().unwrap();
            assert_eq!(key, "native key");
            drop(permit);
        } else {
            let failure = task.await.unwrap().err().expect("no late native key grant");
            assert!(
                matches!(failure, Failure::Control(Error::Deadline)) && outcome == "deadline"
                    || matches!(failure, Failure::Control(Error::Cancelled)) && outcome == "cancel"
            );
            // Dropping the awaiter cannot interrupt the native call or free its permit.
            assert!(ConnectionPermit::reserve(&budgets).is_err());
            release.send(()).unwrap();
        }
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Ok(permit) = ConnectionPermit::reserve(&budgets) {
                    drop(permit);
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        drop(occupied);
    }
}

#[tokio::test]
async fn cancelled_frontend_adoption_retains_snapshot_slot_until_queued_model_drops() {
    let budgets = Budgets::default();
    let permit = ConnectionPermit::reserve(&budgets).unwrap();
    let (acknowledge, receiver) = tokio::sync::oneshot::channel();
    let adoption = Adoption {
        scope: scope(),
        terminal: terminal(),
        acknowledge,
        _snapshot_permit: Arc::new(permit.reserve_snapshot().unwrap()),
    };
    drop(receiver); // worker timed out/cancelled; UI still owns its queued model.
    assert!(matches!(
        permit.reserve_snapshot(),
        Err(ContractError::Busy)
    ));
    drop(adoption);
    assert!(permit.reserve_snapshot().is_ok());
}

#[test]
fn reviewed_takeover_is_exact_and_consumed_without_changing_ordinary_attachments() {
    for change in [
        "none",
        "account",
        "host",
        "generation",
        "request",
        "target",
        "reference",
        "principal",
    ] {
        let mut context = super::creation_tests::context();
        let scope = Scope {
            request: OperationId::new(),
            generation: 7,
            binding: context.binding().clone(),
        };
        let target = summary().target;
        let review = ReviewedTakeover::new(&context, scope.clone(), target.clone()).unwrap();
        let attachment = review.attachment.clone();
        let mut current = scope.clone();
        let mut selected = target.clone();
        match change {
            "account" => context.approved.account = "github:other".into(),
            "host" => context.approved.host.host = HostId::new(),
            "generation" => current.generation += 1,
            "request" => current.request = OperationId::new(),
            "target" => selected.generation = GenerationId::new(43).unwrap(),
            "reference" => context.reference = SecretReference::generate(),
            "principal" => context.approved.principal = festerm_host_protocol::PrincipalId::new(),
            _ => {}
        }
        let result = review.confirm(context, current, &selected);
        if change == "none" {
            let approved = result.unwrap();
            assert!(approved.takeover.is_some());
            assert_eq!(approved.scope, scope);
            assert_eq!(approved.target, target);
            assert_eq!(approved.attachment, Some(attachment));
        } else {
            assert!(matches!(result, Err(Failure::BindingMismatch)), "{change}");
        }
    }
    let context = super::creation_tests::context();
    let scope = Scope {
        request: OperationId::new(),
        generation: 7,
        binding: context.binding().clone(),
    };
    let review = ReviewedTakeover::new(&context, scope.clone(), summary().target).unwrap();
    drop(review); // Cancel never creates an executable attachment.
    let ordinary = ApprovedAttachment::new(context, scope, summary().target).unwrap();
    assert!(ordinary.takeover.is_none() && ordinary.attachment.is_none());
    let context = super::creation_tests::context();
    let scope = Scope {
        request: OperationId::new(),
        generation: 7,
        binding: context.binding().clone(),
    };
    let reserved = ApprovedAttachment::from_profile_ensured(
        context,
        scope,
        summary(),
        EnsureDisposition::Resumed,
        AttachmentId::new(),
    )
    .unwrap();
    assert!(
        reserved.takeover.is_none(),
        "a reserved resume never mints takeover consent"
    );
}

#[tokio::test]
async fn reviewed_takeover_wire_flag_and_attempt_identity_are_explicit() {
    async fn reply_to_peer(peer: &mut DuplexStream, response: &Envelope<Response>) {
        use tokio::io::AsyncWriteExt;
        let bytes = festerm_host_protocol::encode(response).unwrap();
        peer.write_u8(host_terminal::HOST_REPLY).await.unwrap();
        peer.write_u32(bytes.len() as u32).await.unwrap();
        peer.write_all(&bytes).await.unwrap();
        peer.flush().await.unwrap();
    }
    for takeover in [false, true] {
        let (stream, mut peer) = tokio::io::duplex(65536);
        let scope = scope();
        let expected = scope.clone();
        let selected = summary().target;
        let attachment = AttachmentId::new();
        let expected_attachment = attachment.clone();
        let target = selected.clone();
        let server = tokio::spawn(async move {
            let permit = ConnectionPermit::reserve(&Budgets::default()).unwrap();
            let hello = host_terminal::read_frame(&mut peer, &permit, true)
                .await
                .unwrap();
            let hello: Envelope<Request> = festerm_host_protocol::decode(hello.payload()).unwrap();
            let reply = Envelope::new(
                hello.host,
                hello.operation,
                Response::Capabilities {
                    capabilities: Capabilities {
                        attach: true,
                        ..Default::default()
                    },
                },
            );
            reply_to_peer(&mut peer, &reply).await;
            let frame = host_terminal::read_frame(&mut peer, &permit, true)
                .await
                .unwrap();
            let request: Envelope<Request> =
                festerm_host_protocol::decode(frame.payload()).unwrap();
            assert_eq!(request.operation, expected.request);
            assert_eq!(request.host, *expected.binding.host());
            assert_eq!(
                request.body,
                Request::Attach {
                    target,
                    attachment: expected_attachment,
                    takeover
                }
            );
            let reply = Envelope::new(
                request.host,
                request.operation,
                Response::Refused {
                    reason: Refusal::Busy,
                },
            );
            reply_to_peer(&mut peer, &reply).await;
        });
        let (events, received) = flume::bounded(1);
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(|| {});
        let permit = ConnectionPermit::reserve(&Budgets::default()).unwrap();
        let cancel = CancellationToken::new();
        let result = if takeover {
            attach_selected_authenticated(
                stream,
                permit,
                &scope,
                (selected, attachment),
                true,
                &cancel,
                &events,
                &wake,
            )
            .await
        } else {
            attach_reserved_authenticated(
                stream,
                permit,
                &scope,
                (selected, attachment),
                &cancel,
                &events,
                &wake,
            )
            .await
        };
        assert!(matches!(
            result,
            Err(Failure::Attachment {
                stage: AttachStage::Snapshot,
                error: Error::Refused(Refusal::Busy)
            })
        ));
        assert!(
            received.is_empty(),
            "refusal cannot install a snapshot or displace a writer"
        );
        server.await.unwrap();
    }
}

#[test]
fn confirmed_takeover_worker_rechecks_the_original_attempt_before_resources() {
    let context = super::creation_tests::context();
    let scope = Scope {
        request: OperationId::new(),
        generation: 1,
        binding: context.binding().clone(),
    };
    let target = summary().target;
    let review = ReviewedTakeover::new(&context, scope.clone(), target.clone()).unwrap();
    let mut approved = review.confirm(context, scope.clone(), &target).unwrap();
    let operation = Operation::Takeover(Box::new(approved.takeover.take().unwrap()));
    let mut changed = scope;
    changed.request = OperationId::new();
    let budgets = Budgets::default();
    let result = Worker::start(
        approved.context,
        changed,
        operation,
        &budgets,
        Arc::new(|| panic!("stale takeover cannot execute")),
    );
    assert!(matches!(result, Err(Failure::BindingMismatch)));
    let _all_permits: Vec<_> = (0..festerm_host_protocol::MAX_CLIENTS)
        .map(|_| ConnectionPermit::reserve(&budgets).unwrap())
        .collect();
}
