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

fn cleanup_scope() -> Scope {
    let Scope::Present(mut snapshot) = provisioned_scope() else {
        unreachable!()
    };
    let current = Arc::make_mut(&mut snapshot);
    current.phase = Phase::CleanupPending;
    current.epoch += 2;
    Scope::Present(snapshot)
}

#[cfg(windows)]
#[test]
fn guided_cleanup_restore_requires_confirmation_and_keeps_remote_off() {
    use egui_kittest::{kittest::Queryable, Harness};

    let original = cleanup_scope();
    let expected = original.clone();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let recorded = calls.clone();
    let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
        recorded.lock().unwrap().push(request.operation);
        assert_eq!(request.expected, expected);
        let Scope::Present(snapshot) = &expected else {
            unreachable!()
        };
        match request.operation {
            Operation::Refresh => Ok(Report {
                scope: expected.clone(),
                failure: Some(Failure::Maintenance(MaintenanceIssue::Interrupted)),
                cleanup: Some(CleanupContext {
                    installation: snapshot.installation.clone(),
                    epoch: snapshot.epoch,
                    account_id: 42,
                    cluster: "fixture".into(),
                    tunnel_id: "fixture".into(),
                    ownership_label: "fixture".into(),
                    incarnation: "fixture".into(),
                }),
                ..Report::default()
            }),
            Operation::RestoreHost => {
                let mut restored = (**snapshot).clone();
                restored.phase = Phase::Disabled;
                restored.epoch += 1;
                Ok(Report {
                    scope: Scope::Present(restored.into()),
                    ..Report::default()
                })
            }
            _ => panic!("restore review cannot trigger another host action"),
        }
    })));
    controller.view.scope = original;
    controller.view.access_requested = Some(true);
    let context = egui::Context::default();
    controller.action(Action::DiagnoseAndRepair, &context);
    drain(&mut controller, &context);
    assert_eq!(
        controller.view.repair_status,
        Some(RepairStatus::CleanupChoices)
    );
    assert!(controller.view.review.is_none());
    controller.action(Action::Review(Operation::RestoreHost), &context);
    assert_eq!(controller.view.review, Some(Operation::RestoreHost));
    controller.action(Action::Dismiss, &context);
    controller.action(Action::Confirm, &context);
    assert_eq!(*calls.lock().unwrap(), [Operation::Refresh]);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 1200.0))
        .build_ui_state(
            |ui, state: &mut (View, Option<Action>)| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if let Some(action) = show(ui, &state.0, &[]) {
                        state.1 = Some(action);
                    }
                });
            },
            (controller.view.clone(), None),
        );
    harness.get_by_label("Review cleanup…");
    harness.get_by_label("Review restore…").click();
    harness.run();
    assert!(matches!(
        harness.state().1,
        Some(Action::Review(Operation::RestoreHost))
    ));
    controller.action(harness.state_mut().1.take().unwrap(), &context);
    harness.state_mut().0 = controller.view.clone();
    harness.run();
    harness.get_by_label("Restore this host?");
    harness.get_by_label("Restore with access off").click();
    harness.run();
    assert!(matches!(harness.state().1, Some(Action::Confirm)));
    controller.action(harness.state_mut().1.take().unwrap(), &context);
    drain(&mut controller, &context);
    assert_eq!(
        *calls.lock().unwrap(),
        [Operation::Refresh, Operation::RestoreHost]
    );
    assert_eq!(
        controller.view.repair_status,
        Some(RepairStatus::RestoredOff)
    );
    assert_eq!(controller.view.access_status(), Some(false));
    assert!(controller.view.cleanup.is_none());
}

#[test]
fn guided_repair_cleanup_pending_requires_exact_review_and_never_disables_or_starts() {
    for desired in [false, true] {
        for failure in [
            None,
            Some(Failure::Reconciliation),
            Some(Failure::CloudUncertain),
            Some(Failure::Maintenance(MaintenanceIssue::Interrupted)),
            Some(Failure::Maintenance(MaintenanceIssue::HostChanged)),
            Some(Failure::Maintenance(MaintenanceIssue::ReleaseChanged)),
            Some(Failure::Maintenance(MaintenanceIssue::TargetVersionChanged)),
        ] {
            let original = cleanup_scope();
            let expected = original.clone();
            let calls = Arc::new(Mutex::new(Vec::new()));
            let recorded = calls.clone();
            let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
                recorded.lock().unwrap().push(request.operation);
                assert_eq!(request.expected, expected);
                if request.operation == Operation::Uninstall {
                    let Scope::Present(snapshot) = &expected else {
                        unreachable!()
                    };
                    return Ok(Report {
                        scope: expected.clone(),
                        failure,
                        cleanup: Some(CleanupContext {
                            installation: snapshot.installation.clone(),
                            epoch: snapshot.epoch,
                            account_id: 42,
                            cluster: "fixture".into(),
                            tunnel_id: "fixture".into(),
                            ownership_label: "fixture".into(),
                            incarnation: "fixture".into(),
                        }),
                        cleanup_verified_for_manual_review: true,
                        ..Report::default()
                    });
                }
                assert_eq!(request.operation, Operation::Refresh);
                Ok(Report {
                    scope: expected.clone(),
                    failure,
                    ..Report::default()
                })
            })));
            controller.view.scope = original;
            controller.view.access_requested = Some(desired);
            let context = egui::Context::default();
            controller.action(Action::DiagnoseAndRepair, &context);
            drain(&mut controller, &context);
            assert_eq!(*calls.lock().unwrap(), [Operation::Refresh]);
            assert_eq!(controller.view.review, Some(Operation::Uninstall));
            assert_eq!(
                controller.view.repair_status,
                Some(RepairStatus::ReviewRequired)
            );
            assert_eq!(controller.view.failure, failure);
            controller.action(Action::Confirm, &context);
            assert_eq!(controller.view.repair_status, Some(RepairStatus::Cleaning));
            drain(&mut controller, &context);
            assert_eq!(
                *calls.lock().unwrap(),
                [Operation::Refresh, Operation::Uninstall]
            );
            assert_eq!(
                controller.view.repair_status,
                Some(RepairStatus::CleanupReview)
            );
            assert!(controller.view.cleanup_verified_for_manual_review);
            assert_eq!(controller.view.access_status(), Some(false));
        }
    }
}

#[test]
fn guided_repair_cleanup_removal_finishes_without_reenable_or_profile_start() {
    let original = cleanup_scope();
    let expected = original.clone();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let recorded = calls.clone();
    let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
        recorded.lock().unwrap().push(request.operation);
        assert_eq!(request.expected, expected);
        let mut scope = expected.clone();
        if request.operation == Operation::Uninstall {
            let Scope::Present(snapshot) = &mut scope else {
                unreachable!()
            };
            Arc::make_mut(snapshot).phase = Phase::Removed;
        } else {
            assert_eq!(request.operation, Operation::Refresh);
        }
        Ok(Report {
            scope,
            ..Report::default()
        })
    })));
    controller.view.scope = original;
    let context = egui::Context::default();
    controller.action(Action::DiagnoseAndRepair, &context);
    drain(&mut controller, &context);
    assert_eq!(controller.view.review, Some(Operation::Uninstall));
    controller.action(Action::Confirm, &context);
    drain(&mut controller, &context);
    assert_eq!(
        *calls.lock().unwrap(),
        [Operation::Refresh, Operation::Uninstall]
    );
    assert_eq!(
        controller.view.repair_status,
        Some(RepairStatus::CleanupComplete)
    );
    assert_eq!(controller.view.access_status(), Some(false));
    assert!(controller.view.failure.is_none());
}

#[test]
fn guided_repair_cleanup_refuses_foreign_private_busy_and_invalid_evidence() {
    for failure in [
        Failure::ScopeChanged,
        Failure::PrivateStorage,
        Failure::Busy,
        Failure::Maintenance(MaintenanceIssue::ScopeChanged),
        Failure::Maintenance(MaintenanceIssue::Invalid),
    ] {
        let original = cleanup_scope();
        let expected = original.clone();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let recorded = calls.clone();
        let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
            recorded.lock().unwrap().push(request.operation);
            assert_eq!(request.operation, Operation::Refresh);
            Ok(Report {
                scope: expected.clone(),
                failure: Some(failure),
                ..Report::default()
            })
        })));
        controller.view.scope = original;
        let context = egui::Context::default();
        controller.action(Action::DiagnoseAndRepair, &context);
        drain(&mut controller, &context);
        assert_eq!(*calls.lock().unwrap(), [Operation::Refresh]);
        assert_eq!(controller.view.failure, Some(failure));
        assert_eq!(controller.view.repair_status, Some(RepairStatus::Blocked));
        assert!(controller.view.review.is_none());
        controller.action(Action::Review(Operation::Uninstall), &context);
        assert_eq!(controller.view.failure, Some(failure));
        assert!(controller.view.review.is_none());
        assert_eq!(*calls.lock().unwrap(), [Operation::Refresh]);
    }
}

#[test]
fn cleanup_pending_retry_and_access_switch_never_queue_ordinary_disable_or_enable() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let recorded = calls.clone();
    let original = cleanup_scope();
    let expected = original.clone();
    let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
        recorded.lock().unwrap().push(request.operation);
        assert_eq!(request.operation, Operation::Refresh);
        Ok(Report {
            scope: expected.clone(),
            ..Report::default()
        })
    })));
    controller.view.scope = original;
    let context = egui::Context::default();
    for action in [Action::RequestAccess(false), Action::RequestAccess(true)] {
        controller.action(action, &context);
        drain(&mut controller, &context);
        assert!(calls.lock().unwrap().is_empty());
        assert_eq!(controller.view.access_status(), Some(false));
        assert_eq!(controller.view.failure, Some(Failure::Reconciliation));
    }
    controller.action(Action::RetryAutomatic, &context);
    drain(&mut controller, &context);
    assert_eq!(*calls.lock().unwrap(), [Operation::Refresh]);
    assert_eq!(controller.view.review, Some(Operation::Uninstall));
    assert_eq!(
        controller.view.repair_status,
        Some(RepairStatus::ReviewRequired)
    );
    controller.action(Action::Dismiss, &context);
    controller.view.failure = Some(Failure::Maintenance(MaintenanceIssue::Interrupted));
    controller.action(Action::Review(Operation::Uninstall), &context);
    assert_eq!(controller.view.review, Some(Operation::Uninstall));
    assert_eq!(
        controller.view.failure,
        Some(Failure::Maintenance(MaintenanceIssue::Interrupted))
    );
    assert_eq!(*calls.lock().unwrap(), [Operation::Refresh]);
}

#[test]
fn guided_repair_preserves_off_and_never_installs_an_absent_host() {
    for observed in [false, true] {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let recorded = calls.clone();
        let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
            recorded.lock().unwrap().push(request.operation);
            Ok(Report {
                scope: Scope::Absent,
                ..Report::default()
            })
        })));
        if observed {
            controller.view.scope = Scope::Absent;
        }
        let context = egui::Context::default();
        controller.action(Action::DiagnoseAndRepair, &context);
        drain(&mut controller, &context);
        assert_eq!(*calls.lock().unwrap(), [Operation::Refresh]);
        assert_eq!(controller.view.repair_status, Some(RepairStatus::Off));
        assert_eq!(controller.view.access_status(), Some(false));
        assert!(controller.view.review.is_none());
    }
}

#[test]
fn guided_repair_restarts_only_an_unchanged_approved_stopped_host() {
    for previously_observed in [false, true] {
        let scope = provisioned_scope();
        let original = scope.clone();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let recorded = calls.clone();
        let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
            recorded.lock().unwrap().push(request.operation);
            if request.operation == Operation::Start {
                assert_eq!(request.expected, original);
                let Scope::Present(snapshot) = &original else {
                    unreachable!()
                };
                assert_eq!(request.draft.settings().unwrap(), snapshot.settings);
            }
            Ok(Report {
                scope: original.clone(),
                release: Some(festerm_host_setup::services::ReleaseMetadata {
                    recorded_version: festerm_host_setup::VERSION.into(),
                    replacement: None,
                }),
                last_run: Some(if request.operation == Operation::Start {
                    festerm_host_setup::controller::RunState::Listening
                } else {
                    festerm_host_setup::controller::RunState::Stopped
                }),
                ..Report::default()
            })
        })));
        controller.view.access_requested = Some(true);
        if previously_observed {
            controller.view.scope = scope;
        }
        let context = egui::Context::default();
        controller.action(Action::DiagnoseAndRepair, &context);
        drain(&mut controller, &context);
        assert_eq!(
            *calls.lock().unwrap(),
            if previously_observed {
                vec![Operation::Refresh, Operation::Start]
            } else {
                vec![Operation::Refresh]
            }
        );
        assert_eq!(
            controller.view.review,
            (!previously_observed).then_some(Operation::Start)
        );
        assert_eq!(
            controller.view.repair_status,
            Some(if previously_observed {
                RepairStatus::Ready
            } else {
                RepairStatus::ReviewRequired
            })
        );
    }
}

#[test]
fn guided_repair_requires_confirmation_for_upgrades_and_permission_edits() {
    for (desired, older, edited) in [
        (false, true, false),
        (true, true, false),
        (true, false, true),
    ] {
        let scope = provisioned_scope();
        let original = scope.clone();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let recorded = calls.clone();
        let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
            recorded.lock().unwrap().push(request.operation);
            Ok(Report {
                scope: original.clone(),
                release: Some(festerm_host_setup::services::ReleaseMetadata {
                    recorded_version: if older {
                        "0.0.1"
                    } else {
                        festerm_host_setup::VERSION
                    }
                    .into(),
                    replacement: None,
                }),
                last_run: Some(festerm_host_setup::controller::RunState::Stopped),
                ..Report::default()
            })
        })));
        controller.view.scope = scope;
        controller.view.access_requested = Some(desired);
        if edited {
            controller.view.draft.allow_creation = !controller.view.draft.allow_creation;
            controller.view.draft.account = "42".into();
            controller.draft_edited = true;
        }
        let context = egui::Context::default();
        controller.action(Action::DiagnoseAndRepair, &context);
        drain(&mut controller, &context);
        assert_eq!(*calls.lock().unwrap(), [Operation::Refresh]);
        assert_eq!(
            controller.view.review,
            Some(Operation::ApplyAccess(desired))
        );
        assert_eq!(
            controller.view.repair_status,
            Some(RepairStatus::ReviewRequired)
        );
        assert_eq!(controller.view.access_requested, Some(desired));
        controller.action(Action::Dismiss, &context);
        assert_eq!(*calls.lock().unwrap(), [Operation::Refresh]);
        assert_eq!(controller.view.repair_status, Some(RepairStatus::Cancelled));
    }
}

#[test]
fn guided_repair_refuses_changed_scope_missing_history_and_uncertain_maintenance() {
    for case in 0..4 {
        let scope = provisioned_scope();
        let mut observed = scope.clone();
        if case == 0 {
            let Scope::Present(snapshot) = &mut observed else {
                unreachable!()
            };
            Arc::make_mut(snapshot).epoch += 1;
        }
        let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
            assert_eq!(request.operation, Operation::Refresh);
            Ok(Report {
                scope: observed.clone(),
                release: Some(festerm_host_setup::services::ReleaseMetadata {
                    recorded_version: festerm_host_setup::VERSION.into(),
                    replacement: None,
                }),
                last_run: (case != 1).then_some(festerm_host_setup::controller::RunState::Stopped),
                failure: (case == 2).then_some(Failure::Reconciliation),
                automatic_desired: (case == 3).then_some(true),
                ..Report::default()
            })
        })));
        controller.view.scope = scope;
        let context = egui::Context::default();
        controller.action(Action::DiagnoseAndRepair, &context);
        drain(&mut controller, &context);
        if case == 3 {
            assert_eq!(controller.view.review, Some(Operation::ApplyAccess(true)));
            assert_eq!(
                controller.view.repair_status,
                Some(RepairStatus::ReviewRequired)
            );
        } else {
            assert_eq!(controller.view.repair_status, Some(RepairStatus::Blocked));
            assert_eq!(
                controller.view.failure,
                Some(match case {
                    0 => Failure::ScopeChanged,
                    1 => Failure::NativeObservationUnqualified,
                    _ => Failure::Reconciliation,
                })
            );
        }
    }
}

#[test]
fn guided_repair_cancelled_observation_never_queues_a_restart() {
    let scope = provisioned_scope();
    let original = scope.clone();
    let (started, start_observed) = mpsc::sync_channel(1);
    let (release, released) = mpsc::sync_channel(1);
    let released = Mutex::new(released);
    let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
        assert_eq!(request.operation, Operation::Refresh);
        started.send(()).unwrap();
        released
            .lock()
            .unwrap()
            .recv_timeout(std::time::Duration::from_secs(3))
            .unwrap();
        Ok(Report {
            scope: original.clone(),
            last_run: Some(festerm_host_setup::controller::RunState::Stopped),
            ..Report::default()
        })
    })));
    controller.view.scope = scope;
    let context = egui::Context::default();
    controller.action(Action::DiagnoseAndRepair, &context);
    start_observed
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap();
    controller.action(Action::Cancel, &context);
    release.send(()).unwrap();
    drain(&mut controller, &context);
    assert!(controller.repair_request.is_none());
    assert_eq!(controller.view.repair_status, Some(RepairStatus::Cancelled));
    assert_eq!(controller.view.failure, Some(Failure::Cancelled));
}

#[test]
fn guided_repair_observes_a_starting_host_without_restarting_it() {
    for outcome in 0..4 {
        let scope = provisioned_scope();
        let original = scope.clone();
        let calls = Arc::new(AtomicU8::new(0));
        let recorded = calls.clone();
        let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
            assert_eq!(request.operation, Operation::Refresh);
            let count = recorded.fetch_add(1, Ordering::SeqCst);
            Ok(Report {
                scope: if outcome == 2 && count > 0 {
                    let Scope::Present(mut snapshot) = original.clone() else {
                        unreachable!()
                    };
                    Arc::make_mut(&mut snapshot).epoch += 1;
                    Scope::Present(snapshot)
                } else {
                    original.clone()
                },
                release: Some(festerm_host_setup::services::ReleaseMetadata {
                    recorded_version: festerm_host_setup::VERSION.into(),
                    replacement: None,
                }),
                last_run: Some(if count < 2 || outcome != 0 {
                    festerm_host_setup::controller::RunState::Starting
                } else {
                    festerm_host_setup::controller::RunState::Listening
                }),
                ..Report::default()
            })
        })));
        controller.view.scope = scope;
        let context = egui::Context::default();
        controller.action(Action::DiagnoseAndRepair, &context);
        drain(&mut controller, &context);
        if outcome == 3 {
            assert!(!controller.view.busy);
            controller.action(Action::Cancel, &context);
            assert!(controller.readiness_observation.is_none());
            assert_eq!(controller.view.repair_status, Some(RepairStatus::Cancelled));
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            continue;
        }
        for _ in 0..14 {
            if let Some((remaining, _)) = controller.readiness_observation {
                controller.readiness_observation = Some((remaining, std::time::Instant::now()));
                controller.poll(&context);
                drain(&mut controller, &context);
            }
        }
        assert_eq!(calls.load(Ordering::SeqCst), [3, 13, 2][outcome]);
        assert_eq!(
            controller.view.repair_status,
            Some(if outcome == 0 {
                RepairStatus::Ready
            } else {
                RepairStatus::Blocked
            })
        );
        assert_eq!(
            controller.view.failure,
            match outcome {
                0 => None,
                1 => Some(Failure::NativeTimeout),
                _ => Some(Failure::ScopeChanged),
            }
        );
        assert!(controller.readiness_observation.is_none());
    }
}

#[test]
fn guided_repair_successful_start_rechecks_stale_history_without_replay() {
    for case in 0..4 {
        let scope = provisioned_scope();
        let original = scope.clone();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let recorded = calls.clone();
        let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
            let count = {
                let mut calls = recorded.lock().unwrap();
                calls.push(request.operation);
                calls.len()
            };
            assert_eq!(
                request.operation,
                if count == 2 {
                    Operation::Start
                } else {
                    Operation::Refresh
                }
            );
            Ok(Report {
                scope: original.clone(),
                release: Some(festerm_host_setup::services::ReleaseMetadata {
                    recorded_version: festerm_host_setup::VERSION.into(),
                    replacement: None,
                }),
                last_run: if count == 2 && case == 2 {
                    None
                } else {
                    Some(if count == 3 && case != 3 {
                        festerm_host_setup::controller::RunState::Listening
                    } else if count == 2 && case == 1 {
                        festerm_host_setup::controller::RunState::Failed
                    } else {
                        festerm_host_setup::controller::RunState::Stopped
                    })
                },
                ..Report::default()
            })
        })));
        controller.view.scope = scope;
        let context = egui::Context::default();
        controller.action(Action::DiagnoseAndRepair, &context);
        drain(&mut controller, &context);
        let (remaining, _) = controller
            .readiness_observation
            .expect("successful Start must finish or observe");
        controller.readiness_observation = Some((remaining, std::time::Instant::now()));
        controller.poll(&context);
        drain(&mut controller, &context);
        assert_eq!(
            *calls.lock().unwrap(),
            [Operation::Refresh, Operation::Start, Operation::Refresh]
        );
        assert_eq!(
            controller.view.repair_status,
            Some(if case == 3 {
                RepairStatus::Blocked
            } else {
                RepairStatus::Ready
            })
        );
        assert!(controller.readiness_observation.is_none());
    }
}

#[test]
fn explicit_settings_and_retry_keep_the_policy_fence_after_refresh() {
    for known in [false, true] {
        for (edited, action) in [
            (false, Action::ApplySettings),
            (true, Action::ApplySettings),
            (true, Action::RetryAutomatic),
        ] {
            let Scope::Present(mut snapshot) = provisioned_scope() else {
                unreachable!()
            };
            Arc::make_mut(&mut snapshot).phase = Phase::Disabled;
            Arc::make_mut(&mut snapshot).settings.allow_creation = true;
            Arc::make_mut(&mut snapshot).settings.filesystem = Draft {
                files: FileAccessDraft {
                    enabled: true,
                    root: std::env::temp_dir(),
                    ..FileAccessDraft::default()
                },
                ..Draft::default()
            }
            .settings()
            .unwrap()
            .filesystem;
            let original = Scope::Present(snapshot);
            let scope = original.clone();
            let calls = Arc::new(Mutex::new(Vec::new()));
            let recorded = calls.clone();
            let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
                recorded.lock().unwrap().push(request.operation);
                let failure = match request.operation {
                    Operation::Refresh => None,
                    Operation::ApplyReviewedAccess(true) => {
                        assert_eq!(request.expected, original);
                        assert!(!request.draft.allow_creation);
                        assert!(!request.draft.files.enabled);
                        Some(Failure::ScopeChanged)
                    }
                    _ => {
                        panic!("explicit policy application must not resume unreviewed permissions")
                    }
                };
                Ok(Report {
                    scope: original.clone(),
                    failure,
                    ..Report::default()
                })
            })));
            controller.view.access_requested = Some(true);
            controller.view.draft.account = "42".into();
            controller.draft_edited = edited;
            controller.automatic_reviewed = matches!(action, Action::RetryAutomatic);
            controller.files_edited = controller.automatic_reviewed;
            if known {
                controller.view.scope = scope;
            }
            let context = egui::Context::default();
            controller.action(action, &context);
            drain(&mut controller, &context);
            assert_eq!(controller.view.failure, Some(Failure::ScopeChanged));
            assert_eq!(
                *calls.lock().unwrap(),
                if known {
                    vec![Operation::ApplyReviewedAccess(true)]
                } else {
                    vec![Operation::Refresh, Operation::ApplyReviewedAccess(true)]
                }
            );
            controller.action(Action::ApplySettings, &context);
            drain(&mut controller, &context);
            controller.action(Action::RetryAutomatic, &context);
            drain(&mut controller, &context);
            assert!(calls.lock().unwrap().iter().all(|operation| matches!(
                operation,
                Operation::Refresh | Operation::ApplyReviewedAccess(true)
            )));
        }
    }
}

#[test]
fn guided_repair_off_dominates_a_pending_observation() {
    let scope = provisioned_scope();
    let original = scope.clone();
    let (started, start_observed) = mpsc::sync_channel(1);
    let (release, released) = mpsc::sync_channel(1);
    let released = Mutex::new(released);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let recorded = calls.clone();
    let mut controller = fixture(Arc::new(AutomaticFake(move |request: Request| {
        let first = {
            let mut calls = recorded.lock().unwrap();
            calls.push(request.operation);
            calls.len() == 1
        };
        if first {
            started.send(()).unwrap();
            released
                .lock()
                .unwrap()
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap();
        }
        let mut scope = original.clone();
        match request.operation {
            Operation::Refresh => {}
            Operation::ApplyAccess(false) => {
                let Scope::Present(snapshot) = &mut scope else {
                    unreachable!()
                };
                Arc::make_mut(snapshot).phase = Phase::Disabled;
            }
            _ => panic!("Off must prevent any Start, Enable or update"),
        }
        Ok(Report {
            scope,
            ..Report::default()
        })
    })));
    controller.view.scope = scope;
    let context = egui::Context::default();
    controller.action(Action::DiagnoseAndRepair, &context);
    start_observed
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap();
    controller.action(Action::RequestAccess(false), &context);
    release.send(()).unwrap();
    drain(&mut controller, &context);
    assert_eq!(
        *calls.lock().unwrap(),
        [
            Operation::Refresh,
            Operation::Refresh,
            Operation::ApplyAccess(false)
        ]
    );
    assert_eq!(controller.view.access_status(), Some(false));
    assert!(controller.repair_request.is_none());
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
