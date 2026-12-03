use super::*;
use festerm_tunnel_bridge::{
    host_client::{ApprovedAttachment, ApprovedContext, Scope, Target},
    owner_auth::{OwnerBinding, PinnedHost},
};
use festerm_tunnel_client::host_control::{Binding, ConnectionPermit};

/// Real desktop owner and egui layout over the existing bound-stream fixture;
/// this is not a native window/GPU or provider-authentication qualification.
#[tokio::test]
async fn desktop_host_session_tab_adopts_wide_snapshot_before_egui_layout_and_wire_resize() {
    use egui_kittest::Harness;
    use festerm_host_protocol::{
        Budgets, Capabilities, Envelope, GenerationId, HostId, LogicalSessionId, OperationId,
        Request, Response, Target,
    };
    use festerm_tunnel_bridge::{host_client, host_terminal, protocol};
    use std::time::Duration;
    use tokio::io::{AsyncWriteExt, DuplexStream};

    struct Wake(tokio::sync::Notify);
    impl SessionEventNotifier for Wake {
        fn notify(&self) {
            self.0.notify_one();
        }
    }
    async fn frame(peer: &mut DuplexStream, kind: u8, bytes: &[u8]) {
        peer.write_u8(kind).await.unwrap();
        peer.write_u32(bytes.len() as u32).await.unwrap();
        peer.write_all(bytes).await.unwrap();
        peer.flush().await.unwrap();
    }
    async fn reply(peer: &mut DuplexStream, request: &Envelope<Request>, body: Response) {
        let bytes = festerm_host_protocol::encode(&Envelope::new(
            request.host.clone(),
            request.operation.clone(),
            body,
        ))
        .unwrap();
        frame(peer, host_terminal::HOST_REPLY, &bytes).await;
    }

    let mut state = AppState::for_test();
    let budgets = state.host_client_budgets.clone();
    let binding = Binding::new(
        HostId::new(),
        "owned-account".into(),
        "owned-endpoint".into(),
    )
    .unwrap();
    let scope = Scope {
        request: OperationId::new(),
        generation: 1,
        binding,
    };
    let target = Target {
        logical: LogicalSessionId::new(),
        generation: GenerationId::new(7).unwrap(),
    };
    let wake = Arc::new(Wake(tokio::sync::Notify::new()));
    let (stream, mut peer) = tokio::io::duplex(8192);
    let session = host_client::testing::session_from_stream(
        stream,
        ConnectionPermit::reserve(&budgets).unwrap(),
        scope,
        target,
        wake.clone(),
    )
    .unwrap();
    let session = Arc::try_unwrap(session).unwrap_or_else(|_| panic!("sole fixture session owner"));
    let tab = SessionTab::from_session_result(
        Ok::<_, std::convert::Infallible>(ApplicationSession::Host(Box::new(session))),
        Dimensions::new(80, 24).unwrap(),
        SessionResultMeta {
            label: "Owned HOST fixture",
            launch_secondary: None,
            profile_identifier: None,
            session_name: "Owned HOST fixture",
            inspector_transport: InspectorTransport::DevTunnel {
                host: "owned-host".into(),
                port: 22,
                account: None,
            },
            ssh_password_retry: None,
        },
    );
    state.place_user_session(tab);
    let tab_id = state.active();
    let mut expected =
        Terminal::with_scrollback_limit(Dimensions::new(384, 2).unwrap(), 4096).unwrap();
    for index in 0..6 {
        expected.ingest(format!("OWNER-HISTORY-{index}\r\n").as_bytes());
    }
    expected.ingest(b"\x1b[2J\x1b[H\x1b[31mOWNER-PRIMARY\x1b[?1049h\x1b[32mOWNER-ALTERNATE");
    let expected = expected.recovery_clone();
    let mut snapshot = vec![expected.semantics().wire_id()];
    serde_json::to_writer(&mut snapshot, &expected).unwrap();
    assert!(snapshot.len() <= festerm_host_protocol::MAX_SNAPSHOT_BYTES);
    let (adopted_tx, mut adopted_rx) = tokio::sync::oneshot::channel();
    let (rendered_tx, rendered_rx) = tokio::sync::oneshot::channel();
    let (checked_tx, checked_rx) = tokio::sync::oneshot::channel();
    let (activate_tx, activate_rx) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        let permit = ConnectionPermit::reserve(&Budgets::default()).unwrap();
        let hello = host_terminal::read_frame(&mut peer, &permit, true)
            .await
            .unwrap();
        let hello: Envelope<Request> = festerm_host_protocol::decode(hello.payload()).unwrap();
        reply(
            &mut peer,
            &hello,
            Response::Capabilities {
                capabilities: Capabilities {
                    attach: true,
                    detach: true,
                    ..Capabilities::default()
                },
            },
        )
        .await;
        let request = host_terminal::read_frame(&mut peer, &permit, true)
            .await
            .unwrap();
        let request: Envelope<Request> = festerm_host_protocol::decode(request.payload()).unwrap();
        let Request::Attach {
            target, attachment, ..
        } = &request.body
        else {
            panic!("Attach expected")
        };
        frame(&mut peer, protocol::SNAPSHOT, &snapshot).await;
        let adopted = host_terminal::read_frame(&mut peer, &permit, true)
            .await
            .unwrap();
        assert_eq!(
            adopted.kind(),
            protocol::ADOPTED,
            "no Resize before adoption"
        );
        adopted_tx.send(()).unwrap();
        // The actual first egui layout has run, but Attached remains held.
        // A frame here would violate the existing Starting resize barrier.
        tokio::select! {
            biased;
            unexpected = host_terminal::read_frame(&mut peer, &permit, true) => {
                panic!("wire frame before Attached: {:?}", unexpected.map(|frame| frame.kind()));
            }
            rendered = rendered_rx => { rendered.unwrap(); }
        }
        checked_tx.send(()).unwrap();
        activate_rx.await.unwrap();
        reply(
            &mut peer,
            &request,
            Response::Attached {
                target: target.clone(),
                attachment: attachment.clone(),
                lease: None,
            },
        )
        .await;
        let resize = host_terminal::read_frame(&mut peer, &permit, true)
            .await
            .unwrap();
        assert_eq!(resize.kind(), protocol::RESIZE);
        let columns = u16::from_be_bytes(resize.payload()[0..2].try_into().unwrap());
        let rows = u16::from_be_bytes(resize.payload()[2..4].try_into().unwrap());
        assert_eq!(columns, protocol::MAX_TERMINAL_COLUMNS);
        assert!(rows > 0 && rows <= protocol::MAX_TERMINAL_ROWS);
        frame(&mut peer, protocol::RESIZED, resize.payload()).await;
        (columns, rows)
    });
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let notified = wake.0.notified();
            let Some(ApplicationSession::Host(session)) =
                state.session_tab(tab_id).unwrap().controller.session()
            else {
                panic!("HOST owner")
            };
            if session.has_pending_snapshot() {
                break;
            }
            notified.await;
        }
    })
    .await
    .unwrap();
    assert!(matches!(
        adopted_rx.try_recv(),
        Err(tokio::sync::oneshot::error::TryRecvError::Empty)
    ));
    let tab = state.session_tab_mut(tab_id).unwrap();
    let old_dimensions = tab.terminal.dimensions();
    assert_eq!(old_dimensions, Dimensions::new(80, 24).unwrap());
    assert!(tab.adopt_recovered_terminal());
    assert_eq!(tab.terminal.dimensions(), Dimensions::new(384, 2).unwrap());
    assert!(
        tab.terminal.primary_screen() == expected.primary_screen(),
        "full primary contents and styles at owner adoption edge"
    );
    assert!(
        tab.terminal.alternate_screen() == expected.alternate_screen(),
        "full alternate contents and styles at owner adoption edge"
    );
    assert!(tab.terminal.scrollback_stats().charged_bytes() > 0);
    assert!(
        tab.terminal
            .scrollback_lines()
            .eq(expected.scrollback_lines()),
        "full ordered history at owner adoption edge"
    );
    // No await between actual owner installation and all lossless assertions:
    // this current-thread fixture peer cannot observe ADOPT first.
    tokio::time::timeout(Duration::from_secs(2), &mut adopted_rx)
        .await
        .unwrap()
        .unwrap();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(4000.0, 200.0))
        .build_ui_state(
            move |ui, state: &mut AppState| {
                let tab = state.session_tab_mut(tab_id).unwrap();
                tab.view.show_with_options(
                    ui,
                    &mut tab.terminal,
                    &mut tab.controller,
                    festerm_ui_egui::TerminalViewOptions {
                        maximum_dimensions: Some(
                            Dimensions::new(
                                usize::from(protocol::MAX_TERMINAL_COLUMNS),
                                usize::from(protocol::MAX_TERMINAL_ROWS),
                            )
                            .unwrap(),
                        ),
                        ..Default::default()
                    },
                );
            },
            state,
        );
    harness.run();
    let tab = harness.state().session_tab(tab_id).unwrap();
    assert_eq!(
        tab.terminal.dimensions(),
        Dimensions::new(384, 2).unwrap(),
        "backend-owned model stays intact until actual resize acknowledgement"
    );
    assert_eq!(
        tab.view
            .diagnostics()
            .calculated_dimensions
            .unwrap()
            .columns(),
        usize::from(protocol::MAX_TERMINAL_COLUMNS)
    );
    assert!(
        tab.view.diagnostics().grid_rect.is_some(),
        "actual egui terminal layout"
    );
    let Some(ApplicationSession::Host(session)) = tab.controller.session() else {
        panic!("HOST owner")
    };
    assert_eq!(session.lifecycle(), SessionLifecycle::Starting);
    assert_eq!(
        session.metrics().resize_count,
        0,
        "layout resize stays queued before Attached"
    );
    rendered_tx.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(2), checked_rx)
        .await
        .unwrap()
        .unwrap();
    activate_tx.send(()).unwrap();
    let mut server = server;
    let (columns, rows) = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let notified = wake.0.notified();
            // The real foreground keeps polling its owner while activation
            // completes; that consumes the worker outcome and releases the
            // latest Starting resize. Waiting only on the peer deadlocks it.
            harness
                .state_mut()
                .session_tab_mut(tab_id)
                .unwrap()
                .pump_session_events_with_slice();
            tokio::select! {
                result = &mut server => break result.unwrap(),
                () = notified => {},
            }
        }
    })
    .await
    .unwrap();
    let applied = Dimensions::new(usize::from(columns), usize::from(rows)).unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let notified = wake.0.notified();
            let tab = harness.state_mut().session_tab_mut(tab_id).unwrap();
            tab.pump_session_events_with_slice();
            if tab.terminal.dimensions() == applied {
                break;
            }
            notified.await;
        }
    })
    .await
    .unwrap();
    harness.run();
    let tab = harness.state().session_tab(tab_id).unwrap();
    assert_eq!(tab.terminal.dimensions(), applied);
    let Some(ApplicationSession::Host(session)) = tab.controller.session() else {
        panic!("HOST owner")
    };
    session.cancel();
}

#[test]
fn desktop_host_constructor_account_changes_keep_one_compact_budget_domain() {
    use festerm_host_protocol::{ContractError, SnapshotRecoveryProfile};
    let mut state = AppState::for_test();
    let before = state.host_client_budgets.clone();
    let client = before.admit_client().unwrap();
    let snapshot = client.reserve_snapshot().unwrap();
    assert_eq!(
        snapshot.recovery_profile(),
        SnapshotRecoveryProfile::Compact32
    );
    let alias = state.host_client_budgets.clone();
    assert!(matches!(
        alias.admit_client().unwrap().reserve_snapshot(),
        Err(ContractError::Busy)
    ));
    state.replace_configuration(festerm_config::Configuration::empty());
    state.request_background_shutdown();
    assert!(matches!(
        state
            .host_client_budgets
            .admit_client()
            .unwrap()
            .reserve_snapshot(),
        Err(ContractError::Busy)
    ));
    drop(client); // Actual snapshot retirement, not owner/waiter cancellation.
    assert!(matches!(
        before.admit_client().unwrap().reserve_snapshot(),
        Err(ContractError::Busy)
    ));
    drop(snapshot);
    assert_eq!(
        alias
            .admit_client()
            .unwrap()
            .reserve_snapshot()
            .unwrap()
            .recovery_profile(),
        SnapshotRecoveryProfile::Compact32
    );
    assert_eq!(
        festerm_host_protocol::Budgets::default()
            .admit_client()
            .unwrap()
            .reserve_snapshot()
            .unwrap()
            .recovery_profile(),
        SnapshotRecoveryProfile::Legacy8
    );
}

fn attachment() -> ApprovedAttachment {
    use russh::keys::{Algorithm, HashAlg, PrivateKey};
    let key = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519).unwrap();
    let public = key.public_key().to_openssh().unwrap();
    let approved = OwnerBinding {
        installation: uuid::Uuid::new_v4().to_string(),
        host: PinnedHost {
            host: uuid::Uuid::new_v4().to_string().try_into().unwrap(),
            host_key_fingerprint: key.public_key().fingerprint(HashAlg::Sha256).to_string(),
        },
        account: "github:1234".into(),
        principal: uuid::Uuid::new_v4().to_string().try_into().unwrap(),
    };
    let binding = Binding::new(
        approved.host.host.clone(),
        approved.account.clone(),
        "owned-endpoint".into(),
    )
    .unwrap();
    let endpoint = serde_json::from_value(serde_json::json!({
        "connectionMode": "TunnelRelay", "hostId": "owned-host",
        "hostPublicKeys": [public.split_whitespace().nth(1).unwrap()],
        "clientRelayUri": "wss://example.invalid/client"
    }))
    .unwrap();
    let context = ApprovedContext::from_protected_approval(
        approved,
        festerm_secret_store::SecretReference::generate(),
        endpoint,
        22,
        zeroize::Zeroizing::new("fixture-token".into()),
        binding.clone(),
    )
    .unwrap();
    ApprovedAttachment::new(
        context,
        Scope {
            request: uuid::Uuid::new_v4().to_string().try_into().unwrap(),
            generation: 1,
            binding,
        },
        Target {
            logical: uuid::Uuid::new_v4().to_string().try_into().unwrap(),
            generation: "7".to_owned().try_into().unwrap(),
        },
    )
    .unwrap()
}

fn assert_no_host_work(state: &AppState) {
    assert!(state.host_account_bindings.is_empty());
    assert!(state
        .tabs
        .iter()
        .all(|tab| !matches!(tab.content, TabContent::Session(_))));
    let permits: Vec<_> = (0..4)
        .map(|_| ConnectionPermit::reserve(&state.host_client_budgets).unwrap())
        .collect();
    assert!(ConnectionPermit::reserve(&state.host_client_budgets).is_err());
    drop(permits);
}

#[test]
fn selected_host_desktop_origin_request_refuses_before_vault_network_or_new_tab() {
    for changed in 0..3 {
        let context = egui::Context::default();
        let mut state = AppState::for_test();
        state.open_profiles();
        let tab = state.active();
        let request = egui::Id::new("original-selected-host");
        crate::screens::install_host_recipe_request_for_test(&context, tab, request);
        let command = AppCommand::OpenApprovedHostFromProfiles {
            tab_id: if changed == 0 { TabId::next() } else { tab },
            request: if changed == 1 {
                egui::Id::new("stale")
            } else {
                request
            },
            attachment: Box::new(attachment()),
        };
        if changed == 2 {
            state.active_tab_mut().content = TabContent::Launcher;
        }
        state.dispatch(command, &context);
        assert_no_host_work(&state);
        assert!(crate::screens::host_recipe_request_is_current(
            &context, tab, request
        ));
    }
}

#[test]
fn selected_host_desktop_missing_account_is_not_an_empty_inventory_or_connection() {
    let context = egui::Context::default();
    let mut state = AppState::for_test();
    state.open_profiles();
    let tab = state.active();
    let request = egui::Id::new("original-selected-host");
    crate::screens::install_host_recipe_request_for_test(&context, tab, request);
    state.dispatch(
        AppCommand::OpenApprovedHostFromProfiles {
            tab_id: tab,
            request,
            attachment: Box::new(attachment()),
        },
        &context,
    );
    assert_no_host_work(&state);
    assert!(!crate::screens::host_recipe_request_is_current(
        &context, tab, request
    ));
}

#[test]
fn ordinary_account_lifetime_survives_chooser_and_cancels_before_session_installation() {
    use festerm_config::{AccountProvider, Configuration, DevTunnelAccount};
    let account = |id: &str, number| {
        DevTunnelAccount::new(
            id,
            AccountProvider::Github,
            number,
            id,
            festerm_secret_store::SecretReference::generate(),
        )
        .unwrap()
    };
    let first = account("first", 101);
    let second = account("second", 102);
    let configuration = Configuration::empty()
        .with_account(first.clone())
        .unwrap()
        .0
        .with_account(second.clone())
        .unwrap()
        .0;
    let mut state = AppState::for_test();
    state.replace_configuration(configuration);
    let pending_first = state.ordinary_account_token(&first).unwrap();
    let pending_second = state.ordinary_account_token(&second).unwrap();
    // Another chooser admission does not revoke the existing account lifetime.
    assert!(!pending_first.is_cancelled());
    assert!(!pending_second.is_cancelled());
    assert!(state.host_account_bindings.is_empty());
    let replacement = account("first", 101);
    let changed = state
        .configuration()
        .with_account(replacement.clone())
        .unwrap()
        .0;
    state.replace_configuration(changed);
    assert!(pending_first.is_cancelled());
    assert!(!pending_second.is_cancelled());
    assert!(state.ordinary_account_token(&first).is_err());
    let renewed = state.ordinary_account_token(&replacement).unwrap();
    assert!(!renewed.is_cancelled());
    let removed = state.configuration().without_account("first").unwrap();
    state.replace_configuration(removed);
    assert!(renewed.is_cancelled());
    assert!(!pending_second.is_cancelled());
    assert_eq!(state.ordinary_account_tokens.len(), 1);
    state.request_background_shutdown();
    assert!(pending_second.is_cancelled());
    let explicit_fresh = state.ordinary_account_token(&second).unwrap();
    assert!(!explicit_fresh.is_cancelled());
    assert!(pending_second.is_cancelled());
    drop(state);
    assert!(explicit_fresh.is_cancelled());
}
