use super::tests::{drain, fixture, provisioned_scope};
use super::*;

struct AutomaticFake<F>(F);
impl<F> Backend for AutomaticFake<F>
where
    F: Fn(Request) -> Result<Report, Failure> + Send + Sync,
{
    fn execute(
        &self,
        request: Request,
        _: &CancellationToken,
        _: SyncSender<Progress>,
    ) -> Result<Report, Failure> {
        (self.0)(request)
    }
}

#[test]
fn automatic_off_dominates_pending_on_failure_and_waits_for_admission_to_drain() {
    for (foreign, observation_failure) in [
        (false, None),
        (false, Some(Failure::Reconciliation)),
        (true, None),
        (true, Some(Failure::Reconciliation)),
    ] {
        let original = provisioned_scope();
        let Scope::Present(mut disabled) = original.clone() else {
            unreachable!()
        };
        Arc::make_mut(&mut disabled).phase = Phase::Disabled;
        Arc::make_mut(&mut disabled).epoch += 1;
        let disabled = Scope::Present(disabled);
        let mut refreshed = disabled.clone();
        if foreign {
            let Scope::Present(snapshot) = &mut refreshed else {
                unreachable!()
            };
            Arc::make_mut(snapshot).installation = uuid::Uuid::new_v4().to_string();
        }
        let expected_refresh = refreshed.clone();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let recorded = calls.clone();
        let (started, start_observed) = mpsc::sync_channel(1);
        let (release, released) = mpsc::sync_channel(1);
        let released = Mutex::new(released);
        let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
            recorded.lock().unwrap().push(request.operation);
            match request.operation {
                Operation::ApplyAccess(true) => {
                    started.send(()).unwrap();
                    released
                        .lock()
                        .unwrap()
                        .recv_timeout(std::time::Duration::from_secs(3))
                        .unwrap();
                    Err(Failure::SignedBundle)
                }
                Operation::Disable => Ok(Report {
                    scope: disabled.clone(),
                    ..Report::default()
                }),
                Operation::Refresh => Ok(Report {
                    scope: refreshed.clone(),
                    failure: observation_failure,
                    ..Report::default()
                }),
                Operation::ApplyAccess(false) => {
                    assert_eq!(request.expected, refreshed);
                    Ok(Report {
                        scope: refreshed.clone(),
                        ..Report::default()
                    })
                }
                _ => panic!("unexpected operation"),
            }
        })));
        controller.view.scope = original;
        let context = egui::Context::default();
        controller.action(Action::RequestAccess(true), &context);
        start_observed
            .recv_timeout(std::time::Duration::from_secs(3))
            .unwrap();
        controller.action(Action::RequestAccess(false), &context);
        assert_eq!(controller.view.access_status(), Some(false));
        assert!(controller.pending.as_ref().unwrap().cancel.is_cancelled());
        controller.poll(&context);
        assert!(
            controller.pending.is_some(),
            "cancellation must retain worker admission"
        );
        assert!(controller.slots.load(Ordering::Acquire) >= 1);
        assert!(!calls
            .lock()
            .unwrap()
            .contains(&Operation::ApplyAccess(false)));
        release.send(()).unwrap();
        drain(&mut controller, &context);
        let calls = calls.lock().unwrap();
        assert_eq!(
            calls
                .iter()
                .filter(|operation| **operation == Operation::Refresh)
                .count(),
            1
        );
        assert_eq!(calls.contains(&Operation::ApplyAccess(false)), !foreign);
        assert_eq!(controller.view.access_status(), Some(false));
        assert_eq!(controller.view.scope, expected_refresh);
        assert_eq!(
            controller.view.failure,
            foreign.then_some(Failure::ScopeChanged)
        );
    }
}

#[test]
fn automatic_readiness_only_observes_and_stops_at_listening_or_twelve_refreshes() {
    use festerm_host_setup::controller::RunState;
    for (observations, refreshes, failure) in [
        (vec![Some(RunState::Listening)], 1, None),
        (
            vec![Some(RunState::Starting)],
            12,
            Some(Failure::NativeTimeout),
        ),
        (vec![None, Some(RunState::Listening)], 2, None),
        (vec![None], 12, Some(Failure::NativeTimeout)),
        (
            vec![Some(RunState::Stopped)],
            1,
            Some(Failure::NativeObservationUnqualified),
        ),
        (
            vec![Some(RunState::Failed)],
            1,
            Some(Failure::NativeObservationUnqualified),
        ),
    ] {
        let initial = provisioned_scope();
        let observed = initial.clone();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let recorded = calls.clone();
        let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
            let mut calls = recorded.lock().unwrap();
            let refresh_index = calls
                .iter()
                .filter(|operation| **operation == Operation::Refresh)
                .count();
            calls.push(request.operation);
            Ok(Report {
                scope: observed.clone(),
                last_run: if request.operation == Operation::Refresh {
                    observations[refresh_index.min(observations.len() - 1)]
                } else {
                    Some(RunState::Starting)
                },
                ..Report::default()
            })
        })));
        controller.view.scope = initial;
        let context = egui::Context::default();
        controller.action(Action::RequestAccess(true), &context);
        drain(&mut controller, &context);
        for _ in 0..13 {
            let Some((remaining, _)) = controller.readiness_observation else {
                break;
            };
            controller.readiness_observation = Some((remaining, std::time::Instant::now()));
            controller.poll(&context);
            drain(&mut controller, &context);
        }
        assert!(controller.readiness_observation.is_none());
        assert_eq!(controller.view.failure, failure);
        let before = calls.lock().unwrap().clone();
        for _ in 0..20 {
            controller.poll(&context);
        }
        assert_eq!(*calls.lock().unwrap(), before);
        assert_eq!(
            before
                .iter()
                .filter(|operation| **operation == Operation::ApplyAccess(true))
                .count(),
            1
        );
        assert_eq!(
            before
                .iter()
                .filter(|operation| **operation == Operation::Refresh)
                .count(),
            refreshes
        );
        assert!(
            !before.contains(&Operation::Start),
            "readiness must not issue another service start"
        );
    }
}

#[test]
fn automatic_readiness_missing_cached_report_does_not_start_a_watch() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let recorded = calls.clone();
    let initial = provisioned_scope();
    let observed = initial.clone();
    let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
        recorded.lock().unwrap().push(request.operation);
        Ok(Report {
            scope: observed.clone(),
            last_run: None,
            ..Report::default()
        })
    })));
    controller.view.scope = initial;
    let context = egui::Context::default();
    controller.action(Action::Refresh, &context);
    drain(&mut controller, &context);
    for _ in 0..20 {
        controller.poll(&context);
    }
    assert!(controller.readiness_observation.is_none());
    assert_eq!(*calls.lock().unwrap(), vec![Operation::Refresh]);
    assert!(controller.view.failure.is_none());
}

#[test]
fn automatic_off_retires_readiness_before_a_successful_stop_report() {
    use festerm_host_setup::controller::RunState;
    let calls = Arc::new(Mutex::new(Vec::new()));
    let recorded = calls.clone();
    let initial = provisioned_scope();
    let observed = initial.clone();
    let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
        recorded.lock().unwrap().push(request.operation);
        let mut scope = observed.clone();
        if request.operation == Operation::ApplyAccess(false) {
            let Scope::Present(snapshot) = &mut scope else {
                unreachable!()
            };
            Arc::make_mut(snapshot).phase = Phase::Disabled;
        }
        Ok(Report {
            scope,
            last_run: Some(if request.operation == Operation::ApplyAccess(false) {
                RunState::Stopped
            } else {
                RunState::Starting
            }),
            ..Report::default()
        })
    })));
    controller.view.scope = initial;
    let context = egui::Context::default();
    controller.action(Action::RequestAccess(true), &context);
    drain(&mut controller, &context);
    assert!(controller.readiness_observation.is_some());
    controller.action(Action::RequestAccess(false), &context);
    assert!(controller.readiness_observation.is_none());
    drain(&mut controller, &context);
    for _ in 0..20 {
        controller.poll(&context);
    }
    assert_eq!(
        *calls.lock().unwrap(),
        vec![Operation::ApplyAccess(true), Operation::ApplyAccess(false)]
    );
    assert_eq!(controller.view.access_status(), Some(false));
    assert!(controller.view.failure.is_none());
}

#[test]
fn automatic_access_switch_selects_one_account_without_a_second_enable_review() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let received = calls.clone();
    let scope = provisioned_scope();
    let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
        received
            .lock()
            .unwrap()
            .push((request.operation, request.draft.account));
        Ok(Report {
            scope: scope.clone(),
            ..Report::default()
        })
    })));
    controller.view.scope = Scope::Absent;
    controller.observe_accounts(vec![HostAccount {
        account_id: 42,
        login: "owner".into(),
    }]);
    let context = egui::Context::default();
    controller.action(Action::RequestAccess(true), &context);
    drain(&mut controller, &context);
    assert_eq!(
        *calls.lock().unwrap(),
        vec![(Operation::ApplyAccess(true), "42".into())]
    );
    assert_eq!(controller.view.review, None);
    assert!(controller.view.access_enabled());
}

#[test]
fn automatic_access_waits_for_account_choice_and_continues_after_sign_in() {
    let calls = Arc::new(AtomicU8::new(0));
    let received = calls.clone();
    let mut controller = fixture(Arc::new(AutomaticFake(move |_: Request| {
        received.fetch_add(1, Ordering::SeqCst);
        Ok(Report {
            scope: provisioned_scope(),
            ..Report::default()
        })
    })));
    controller.view.scope = Scope::Absent;
    let context = egui::Context::default();
    controller.action(Action::RequestAccess(true), &context);
    assert_eq!(controller.view.failure, Some(Failure::SignIn));
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    controller.observe_accounts(vec![HostAccount {
        account_id: 42,
        login: "owner".into(),
    }]);
    controller.poll(&context);
    drain(&mut controller, &context);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(controller.view.failure.is_none());
}

#[test]
fn automatic_access_refreshes_unknown_scope_before_applying_the_captured_choice() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let received = calls.clone();
    let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
        received.lock().unwrap().push(request.operation);
        Ok(Report {
            scope: if request.operation == Operation::Refresh {
                Scope::Absent
            } else {
                provisioned_scope()
            },
            ..Report::default()
        })
    })));
    controller.observe_accounts(vec![HostAccount {
        account_id: 42,
        login: "owner".into(),
    }]);
    let context = egui::Context::default();
    controller.action(Action::RequestAccess(true), &context);
    drain(&mut controller, &context);
    assert_eq!(
        *calls.lock().unwrap(),
        vec![Operation::Refresh, Operation::ApplyAccess(true)]
    );
}

#[test]
fn automatic_access_failure_stops_without_a_paint_retry_loop() {
    let calls = Arc::new(AtomicU8::new(0));
    let received = calls.clone();
    let mut controller = fixture(Arc::new(AutomaticFake(move |_: Request| {
        received.fetch_add(1, Ordering::SeqCst);
        Err(Failure::SignedBundle)
    })));
    controller.view.scope = provisioned_scope();
    let context = egui::Context::default();
    controller.action(Action::RequestAccess(true), &context);
    drain(&mut controller, &context);
    for _ in 0..20 {
        controller.poll(&context);
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(controller.view.failure, Some(Failure::SignedBundle));
    assert_eq!(
        controller.view.scope,
        Scope::Unobserved,
        "a composite failure may follow a committed Disable"
    );
    controller.action(Action::RetryAutomatic, &context);
    drain(&mut controller, &context);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn automatic_startup_updates_preserving_protected_on_and_off_choices_once() {
    for enabled in [false, true] {
        let Scope::Present(mut snapshot) = provisioned_scope() else {
            unreachable!()
        };
        if !enabled {
            Arc::make_mut(&mut snapshot).phase = Phase::Disabled;
        }
        let scope = Scope::Present(snapshot);
        let initial = scope.clone();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let received = calls.clone();
        let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
            received.lock().unwrap().push(request.operation);
            Ok(Report {
                scope: initial.clone(),
                release: Some(festerm_host_setup::services::ReleaseMetadata {
                    recorded_version: if request.operation == Operation::Refresh {
                        "0.0.1"
                    } else {
                        festerm_host_setup::VERSION
                    }
                    .into(),
                    replacement: None,
                }),
                ..Report::default()
            })
        })));
        let context = egui::Context::default();
        controller.ensure_startup_observation(&context);
        drain(&mut controller, &context);
        for _ in 0..10 {
            controller.ensure_startup_observation(&context);
            controller.poll(&context);
        }
        assert_eq!(
            *calls.lock().unwrap(),
            vec![Operation::Refresh, Operation::ApplyAccess(enabled)]
        );
        assert_eq!(controller.view.access_requested, Some(enabled));
        assert_eq!(controller.view.scope, scope);
    }
}

#[test]
fn reviewed_enable_after_automatic_off_restores_profile_publication_intent() {
    let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
        assert_eq!(request.operation, Operation::Enable);
        Ok(Report {
            scope: provisioned_scope(),
            ..Report::default()
        })
    })));
    let Scope::Present(mut disabled) = provisioned_scope() else {
        unreachable!()
    };
    Arc::make_mut(&mut disabled).phase = Phase::Disabled;
    controller.view.scope = Scope::Present(disabled);
    controller.view.access_requested = Some(false);
    let context = egui::Context::default();
    controller.action(Action::Review(Operation::Enable), &context);
    assert_eq!(
        controller.view.access_status(),
        Some(false),
        "review alone cannot grant access"
    );
    controller.action(Action::Confirm, &context);
    drain(&mut controller, &context);
    assert_eq!(controller.view.access_status(), Some(true));
}

#[test]
fn explicit_off_recovery_retires_pending_sign_in_instead_of_reenabling() {
    for operation in [Operation::Disable, Operation::AbandonMaintenance] {
        let Scope::Present(mut disabled) = provisioned_scope() else {
            unreachable!()
        };
        Arc::make_mut(&mut disabled).phase = Phase::Disabled;
        Arc::make_mut(&mut disabled).binding = None;
        let scope = Scope::Present(disabled);
        let calls = Arc::new(Mutex::new(Vec::new()));
        let received = calls.clone();
        let returned = scope.clone();
        let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
            received.lock().unwrap().push(request.operation);
            Ok(Report {
                scope: returned.clone(),
                ..Report::default()
            })
        })));
        controller.view.scope = scope;
        let context = egui::Context::default();
        controller.action(Action::RequestAccess(true), &context);
        assert!(controller.awaiting_account);
        if operation == Operation::Disable {
            controller.action(Action::Review(operation), &context);
            controller.action(Action::Confirm, &context);
        } else {
            controller.action(Action::AbandonMaintenance, &context);
        }
        drain(&mut controller, &context);
        controller.observe_accounts(vec![HostAccount {
            account_id: 42,
            login: "owner".into(),
        }]);
        drain(&mut controller, &context);
        assert_eq!(*calls.lock().unwrap(), vec![operation]);
        assert!(!controller.awaiting_account);
        assert_eq!(controller.view.access_status(), Some(false));
    }
}

#[test]
fn explicit_off_with_unknown_scope_retires_pending_sign_in_before_refresh() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let received = calls.clone();
    let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
        received.lock().unwrap().push(request.operation);
        Ok(Report {
            scope: Scope::Absent,
            ..Report::default()
        })
    })));
    controller.view.scope = Scope::Absent;
    let context = egui::Context::default();
    controller.action(Action::RequestAccess(true), &context);
    assert!(controller.awaiting_account);
    controller.view.scope = Scope::Unobserved;
    controller.action(Action::RequestAccess(false), &context);
    controller.observe_accounts(vec![HostAccount {
        account_id: 42,
        login: "owner".into(),
    }]);
    drain(&mut controller, &context);
    assert_eq!(
        *calls.lock().unwrap(),
        vec![Operation::Refresh, Operation::ApplyAccess(false)]
    );
    assert_eq!(controller.view.access_status(), Some(false));
}
