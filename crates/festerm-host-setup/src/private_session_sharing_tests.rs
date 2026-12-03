use super::*;
use crate::{
    enrollment::{
        owner_key_fingerprint,
        tests::{fixture_owners, setup_origin},
    },
    lifecycle::Origin,
};
use festerm_host_protocol::Capabilities;
#[cfg(unix)]
use festerm_sessiond::native_binding::BindingPhase;
use festerm_tunnel_bridge::owner_auth::OwnerSigningKey;
use std::sync::atomic::Ordering;

fn approve(owners: &OwnerEnrollment<'_>) -> (crate::enrollment::EnrollmentSnapshot, [u8; 32]) {
    let initial = owners
        .initialize(Path::new("host-identity"), "github:1234".into())
        .unwrap();
    let key = OwnerSigningKey::from_seed(&[47; 32]).public_key();
    let enrolled = owners
        .enroll(initial.revision, key, &owner_key_fingerprint(&key).unwrap())
        .unwrap();
    (
        owners
            .approve_permissions(
                enrolled.revision,
                true,
                Capabilities {
                    inventory: true,
                    attach: true,
                    detach: true,
                    ..Default::default()
                },
            )
            .unwrap(),
        key,
    )
}

#[test]
fn private_sharing_requires_current_desktop_native_vault_not_file_or_headless_authority() {
    let (root, store, vault) = setup_origin(Origin::Desktop);
    let state = root.path().join("installation");
    assert!(
        store
            .owner_enrollment_with_storage(crate::enrollment::OwnerStorage::HeadlessProtectedFile)
            .is_err(),
        "Desktop must reject explicit protected-file authority, not fall back from NativeVault"
    );
    let owners = fixture_owners(&store, vault.clone());
    let (approved, _) = approve(&owners);
    let sharing = Sharing::open(&store, &state, owners).unwrap();
    assert!(
        !state.join("daemon").exists(),
        "opening sharing must remain read-only"
    );
    let mut consent = Consent {
        expected: store.snapshot().unwrap(),
        owner_revision: approved.revision,
        operation: OperationId::new(),
    };
    assert!(sharing.consent(&consent).is_ok());
    assert!(sharing.lookup(&consent.operation).unwrap().is_none());
    assert!(
        !state.join("daemon").exists(),
        "lookup cannot initialize a namespace"
    );
    #[cfg(unix)]
    {
        let retained = root.path().join("retained-installation");
        std::fs::rename(&state, &retained).unwrap();
        storage::private_directory(&state, true).unwrap();
        assert_eq!(sharing.lookup(&consent.operation), Err(Error::Denied));
        assert!(matches!(sharing.consent(&consent), Err(Error::Denied)));
        assert!(!state.join("daemon").exists());
        std::fs::remove_dir(&state).unwrap();
        std::fs::rename(&retained, &state).unwrap();
        assert!(sharing.consent(&consent).is_ok());
    }
    consent.owner_revision = consent.owner_revision.next().unwrap();
    assert!(matches!(sharing.consent(&consent), Err(Error::Stale)));
    consent.owner_revision = approved.revision;
    consent.expected.binding.as_mut().unwrap().account = "github:9999".into();
    assert!(matches!(sharing.consent(&consent), Err(Error::Stale)));
    consent.expected = store.snapshot().unwrap();
    vault.locked.store(true, Ordering::Release);
    assert_eq!(sharing.lookup(&consent.operation), Err(Error::Denied));
    vault.locked.store(false, Ordering::Release);
    let foreign = storage::private_test_directory();
    assert!(matches!(
        Sharing::open(
            &store,
            foreign.path(),
            fixture_owners(&store, vault.clone())
        ),
        Err(Error::Denied)
    ));
    let (headless_root, headless, headless_vault) = setup_origin(Origin::Headless);
    assert!(matches!(
        Sharing::open(
            &headless,
            &headless_root.path().join("installation"),
            fixture_owners(&headless, headless_vault)
        ),
        Err(Error::Denied)
    ));
    store.revoke().unwrap();
    assert!(matches!(sharing.consent(&consent), Err(Error::Stale)));
}

#[test]
fn private_sharing_requires_separate_enrolled_key_and_narrow_explicit_access() {
    let (root, store, vault) = setup_origin(Origin::Desktop);
    let owners = fixture_owners(&store, vault);
    let initial = owners
        .initialize(Path::new("host-identity"), "github:1234".into())
        .unwrap();
    let sharing = Sharing::open(&store, &root.path().join("installation"), owners).unwrap();
    let consent = Consent {
        expected: store.snapshot().unwrap(),
        owner_revision: initial.revision,
        operation: OperationId::new(),
    };
    assert!(matches!(sharing.consent(&consent), Err(Error::Revoked)));
    let bytes = storage::read_private(
        &storage::private_directory(&root.path().join("installation"), false).unwrap(),
        Path::new("owner-enrollment.json"),
        16384,
    )
    .unwrap();
    let original = bytes.to_vec();
    let directory = storage::private_directory(&root.path().join("installation"), false).unwrap();
    storage::replace_private(&directory, Path::new("owner-enrollment.json"), b"{}").unwrap();
    assert_eq!(sharing.lookup(&consent.operation), Err(Error::Denied));
    storage::replace_private(&directory, Path::new("owner-enrollment.json"), &original).unwrap();
    assert!(sharing.lookup(&consent.operation).unwrap().is_none());
}

#[test]
fn private_sharing_policy_acquisition_waits_release_but_preserves_expiry_cancel_and_refusal() {
    for case in ["released", "expired", "cancelled", "refused"] {
        let (root, store, vault) = setup_origin(Origin::Desktop);
        let owners = fixture_owners(&store, vault.clone());
        approve(&owners);
        let sharing = Sharing::open(&store, &root.path().join("installation"), owners).unwrap();
        let reads = vault.interactive_reads.load(Ordering::Acquire);
        if case == "refused" {
            vault.locked.store(true, Ordering::Release);
            assert!(matches!(
                sharing.policy_for_export(Some(Instant::now() + EXPORT_CONTENTION), &mut || true,),
                Err(Error::Denied)
            ));
            assert_eq!(
                vault.interactive_reads.load(Ordering::Acquire),
                reads + 1,
                "a policy read refusal must not be retried"
            );
            continue;
        }
        let held = store.with_owned_lease(|_, _, lease| Ok(lease)).unwrap();
        assert!(
            matches!(sharing.policy(), Err(Error::Busy)),
            "default stays fail-fast"
        );
        let release = if case == "released" {
            Some(std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                drop(held);
            }))
        } else {
            let mut checks = 0;
            let deadline = Instant::now() + Duration::from_millis(20);
            let result = sharing.policy_for_export(Some(deadline), &mut || {
                checks += 1;
                case != "cancelled" || checks == 1
            });
            assert!(matches!(
                (case, result),
                ("expired", Err(Error::Busy)) | ("cancelled", Err(Error::Cancelled))
            ));
            assert_eq!(vault.interactive_reads.load(Ordering::Acquire), reads);
            drop(held);
            None
        };
        if let Some(release) = release {
            let policy = sharing
                .policy_for_export(Some(Instant::now() + EXPORT_CONTENTION), &mut || true)
                .unwrap();
            drop(policy);
            release.join().unwrap();
            assert_eq!(vault.interactive_reads.load(Ordering::Acquire), reads + 1);
        }
    }
}

#[test]
fn private_sharing_policy_deadline_after_read_is_checked_without_read_replay() {
    let (root, store, vault) = setup_origin(Origin::Desktop);
    let owners = fixture_owners(&store, vault.clone());
    approve(&owners);
    let sharing = Sharing::open(&store, &root.path().join("installation"), owners).unwrap();
    let reads = vault.interactive_reads.load(Ordering::Acquire);
    let deadline = Instant::now() + Duration::from_millis(20);
    let mut checks = 0;
    assert!(matches!(
        sharing.policy_for_export(Some(deadline), &mut || {
            checks += 1;
            if checks == 2 {
                std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
            }
            true
        }),
        Err(Error::Busy)
    ));
    assert_eq!(vault.interactive_reads.load(Ordering::Acquire), reads + 1);

    let attempts = std::cell::Cell::new(0);
    let reads = std::cell::Cell::new(0);
    let result = store.with_owned_lease_acquiring(
        |acquire| {
            attempts.set(attempts.get() + 1);
            acquire()
        },
        |_, _, _| {
            reads.set(reads.get() + 1);
            Err::<(), _>(io::Error::from(io::ErrorKind::WouldBlock))
        },
    );
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::WouldBlock);
    assert_eq!(
        (attempts.get(), reads.get()),
        (1, 1),
        "post-acquisition read Busy is terminal"
    );
    assert!(
        sharing.policy().is_ok(),
        "expired/read-failed guard was released"
    );
}

#[test]
fn private_sharing_profile_publication_policy_preserves_identity_future_epoch_and_active_fences() {
    let (root, store, vault) = setup_origin(Origin::Desktop);
    let owners = fixture_owners(&store, vault.clone());
    let (owner, _) = approve(&owners);
    let expected = store.snapshot().unwrap();
    let sharing = Sharing::open(&store, &root.path().join("installation"), owners).unwrap();
    let runtime = root.path().join("source");
    // This descriptor exercises only the reused protected policy fence. It
    // intentionally has no native capability; full publication must refuse it.
    let binding = Binding {
        operation: OperationId::new(),
        host: owner.binding.host.host.clone(),
        installation: expected.installation.clone(),
        account: owner.binding.account.clone(),
        host_key_fingerprint: owner.binding.host.host_key_fingerprint.clone(),
        principal: owner.binding.principal.clone(),
        owner_epoch: owner.revision,
        host_epoch: Epoch::new(expected.epoch + 1).unwrap(),
        issuance_epoch: Epoch::new(1).unwrap(),
        namespace: OperationId::new(),
        control_root: sharing.root.clone(),
        logical: LogicalSessionId::new(),
        source_authority: festerm_sessiond::native_binding::SourceAuthority::PrivateSessionV1 {
            tag: "0".repeat(64),
        },
        source_installation: String::new(),
        source_host: owner.binding.host.host.clone(),
        source_key_fingerprint: String::new(),
        source_receipt_digest: String::new(),
        source_root: runtime.clone(),
        source_profile: false,
        source_installation_digest: String::new(),
        source_ownership_digest: String::new(),
        source_key_digest: String::new(),
        source_claim_digest: String::new(),
        runtime_root: runtime.clone(),
        identity: festerm_sessiond::NativeSessionIdentity {
            name: "policy-only-fixture".into(),
            pid: std::process::id(),
            created_at_unix_ms: 123,
            endpoint: runtime.join("fixture.sock").to_string_lossy().into(),
        },
        spawn_fingerprint: format!("v1:{}", "a".repeat(64)),
    };
    {
        let policy = sharing.admission(&binding, true).unwrap();
        active(&policy).unwrap();
    }
    assert!(
        sharing
            .active_profile_publication(&binding, Instant::now() + EXPORT_CONTENTION, &mut || true)
            .is_err(),
        "policy alone is not native source authority"
    );
    for case in [
        "installation",
        "host",
        "key",
        "account",
        "principal",
        "root",
        "future-owner",
        "future-host",
    ] {
        let mut changed = binding.clone();
        match case {
            "installation" => changed.installation = uuid::Uuid::new_v4().to_string(),
            "host" => {
                changed.host = festerm_host_protocol::HostId::new();
                changed.source_host = changed.host.clone();
            }
            "key" => changed.host_key_fingerprint = "SHA256:other".into(),
            "account" => changed.account = "github:9999".into(),
            "principal" => changed.principal = festerm_host_protocol::PrincipalId::new(),
            "root" => changed.control_root = root.path().join("other"),
            "future-owner" => changed.owner_epoch = owner.revision.next().unwrap(),
            "future-host" => changed.host_epoch = binding.host_epoch.next().unwrap(),
            _ => unreachable!(),
        }
        assert!(
            matches!(
                sharing.admission(&changed, true),
                Err(Error::Denied | Error::Stale)
            ),
            "{case}"
        );
    }
    vault.locked.store(true, Ordering::SeqCst);
    assert!(sharing.admission(&binding, true).is_err());
    vault.locked.store(false, Ordering::SeqCst);
    store.revoke().unwrap();
    let policy = sharing.admission(&binding, true).unwrap();
    assert_eq!(active(&policy), Err(Error::Revoked));
}

#[cfg(unix)]
#[test]
#[ignore = "one explicit current-source helper and test-owned ordinary Local frontend; no installed runtime/provider/OS services"]
fn private_sharing_native_ordinary_local_bind_switch_resume_revoke_release_preserves_frontend() {
    private_native_publication_case(crate::lifecycle::OrdinaryAccess::OwnerOnly, false, false);
}

#[cfg(unix)]
#[test]
#[ignore = "one explicit helper and owned Local frontend; no native services/provider"]
fn private_sharing_native_provider_owner_zero_admin_publish_unpublish_preserves_frontend() {
    private_native_publication_case(
        crate::lifecycle::OrdinaryAccess::ProviderOwner,
        false,
        false,
    );
}

#[cfg(unix)]
#[test]
#[ignore = "one explicit current-source helper and owned profile source; no native services/provider"]
fn private_sharing_native_profile_on_after_host_policy_advance_preserves_original_binding() {
    private_native_publication_case(crate::lifecycle::OrdinaryAccess::ProviderOwner, true, false);
}

#[cfg(unix)]
#[test]
#[ignore = "explicit helper and owned Local frontend; modeled policy, no installed HOST/provider"]
fn private_sharing_native_profile_lock_contention_after_policy_advance() {
    private_native_publication_case(crate::lifecycle::OrdinaryAccess::ProviderOwner, true, true);
}

#[cfg(unix)]
fn private_native_publication_case(
    mode: crate::lifecycle::OrdinaryAccess,
    profile_upgrade: bool,
    profile_contention: bool,
) {
    use festerm_session::{noop_session_event_notifier, Session, SessionEvent};
    use festerm_sessiond::{AttachKind, PersistentSession};
    use sha2::{Digest, Sha256};
    use std::{
        fs::File,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    fn run(command: &mut Command) {
        let mut child = command.spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                assert!(status.success());
                return;
            }
            if Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("test-owned helper command exceeded bounded deadline");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn marker(frontend: &PersistentSession, value: &str) {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut output = Vec::new();
        while frontend.take_recovered_terminal().is_none() {
            if frontend.local_session_target().is_none() {
                panic!("original local provenance lost");
            }
            // Subsequent calls have already adopted the initial recovery.
            if frontend.lifecycle() == festerm_session::SessionLifecycle::Running {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        frontend
            .try_send_input(format!("{value}\n").as_bytes())
            .unwrap();
        let expected = format!("PRIVATE-PTY:{value}");
        loop {
            if let Ok(SessionEvent::Output(bytes)) = frontend.try_recv_event() {
                output.extend(bytes);
            }
            if output
                .windows(expected.len())
                .any(|bytes| bytes == expected.as_bytes())
            {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "original PTY did not echo fixture marker"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    struct NativeCleanup {
        helper: std::path::PathBuf,
        runtime: std::path::PathBuf,
        selected: festerm_sessiond::UnattachedSession,
        log: File,
    }
    impl Drop for NativeCleanup {
        fn drop(&mut self) {
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                if festerm_sessiond::list_running_sessions_strict_in(&self.runtime)
                    .is_ok_and(|values| values.is_empty())
                {
                    return;
                }
                match festerm_sessiond::list_unattached_sessions_in(&self.runtime) {
                    Ok(values) if values.iter().any(|value| value == &self.selected) => {
                        // This fixture already owns an explicit source helper;
                        // don't require a second copy beside the test executable.
                        let mut command = Command::new(&self.helper);
                        command
                            .args([
                                "kill-unattached",
                                "--name",
                                &self.selected.name,
                                "--pid",
                                &self.selected.pid.to_string(),
                                "--created-at",
                                &self.selected.created_at_unix_ms.to_string(),
                                "--endpoint",
                                &self.selected.endpoint,
                            ])
                            .env("FESTERM_SESSIOND_RUNTIME_ROOT", &self.runtime)
                            .stdout(self.log.try_clone().unwrap())
                            .stderr(self.log.try_clone().unwrap());
                        run(&mut command);
                        return;
                    }
                    _ if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
                    _ => panic!("test-owned exact native cleanup remains uncertain"),
                }
            }
        }
    }

    let helper = std::path::PathBuf::from(
        std::env::var_os("FESTERM_PRIVATE_SHARING_HELPER").expect("explicit fresh source helper"),
    );
    assert!(helper.is_absolute() && helper.is_file());
    let project = std::env::current_dir().unwrap();
    let native_path = project.join(format!(
        "p{}",
        &uuid::Uuid::new_v4().simple().to_string()[..6]
    ));
    assert!(!native_path.exists());
    let native = storage::private_directory(&native_path, true).unwrap();
    if profile_upgrade {
        eprintln!("Owned profile-upgrade fixture: {}", native_path.display());
    }
    let runtime = native_path.join("r");
    storage::private_directory(&runtime, true).unwrap();
    let log = storage::open_private_file(&native, Path::new("native.log"), true).unwrap();
    let name = "ordinary-private-local";
    let mut start = Command::new(&helper);
    start.env("FESTERM_SESSIOND_RUNTIME_ROOT", &runtime)
        .env_remove("FESTERM_SESSIOND_HOST_CONTROL").env_remove("FESTERM_SESSIOND_GENERATION")
        .env_remove("FESTERM_SESSIOND_LAUNCH_REQUEST").env_remove("FESTERM_SESSIOND_EXPECTED_SPAWN")
        .args(["start", "--name", name, "--shell", "/bin/sh", "--arg", "-c", "--arg",
            "while IFS= read -r line; do if [ \"$line\" = 'PRIVATE-EXIT' ]; then exit 0; fi; printf 'PRIVATE-PTY:%s\\n' \"$line\"; done", "--cwd"])
        .arg(&native_path).stdin(Stdio::null()).stdout(log.try_clone().unwrap()).stderr(log.try_clone().unwrap());
    run(&mut start);
    let selected = festerm_sessiond::list_unattached_sessions_in(&runtime)
        .unwrap()
        .pop()
        .unwrap();
    let cleanup = NativeCleanup {
        helper,
        runtime: runtime.clone(),
        selected: selected.clone(),
        log,
    };
    let frontend =
        PersistentSession::resume_discovered_in(&selected, &runtime, noop_session_event_notifier())
            .unwrap();
    marker(&frontend, "before-bind");
    let target = frontend.local_session_target().unwrap();
    assert_eq!(target.runtime_root(), runtime);
    assert_eq!(target.identity().pid, selected.pid);
    assert_eq!(
        target.identity().created_at_unix_ms,
        selected.created_at_unix_ms
    );
    let before = festerm_sessiond::list_running_sessions_strict_in(&runtime).unwrap();
    assert_eq!(before[0].attached_by, Some(AttachKind::Local));
    for name in [
        "installation.json",
        "profile-consent.json",
        "script-ownership.json",
        "host-identity.key",
        "host-migration-claim.json",
    ] {
        assert!(!runtime.join(name).exists());
    }
    let capability = format!(
        "native-binding-{}-{}.key",
        selected.pid, selected.created_at_unix_ms
    );
    let native_directory = storage::private_directory(&runtime, false).unwrap();
    let digest = || {
        Sha256::digest(
            &*storage::read_private(&native_directory, Path::new(&capability), 4096).unwrap(),
        )
    };
    let key_before = digest();

    let (authority_root, store, vault) = setup_origin(Origin::Desktop);
    let owners = fixture_owners(&store, vault.clone());
    let (approved, key) = if mode == crate::lifecycle::OrdinaryAccess::ProviderOwner {
        owners
            .initialize(Path::new("host-identity"), "github:1234".into())
            .unwrap();
        store.revoke().unwrap();
        let stopped = store.snapshot().unwrap();
        store
            .confirm_stopped(stopped.epoch, stopped.binding.as_ref().unwrap())
            .unwrap();
        let before = store.snapshot().unwrap();
        let mut settings = before.settings.clone();
        settings.ordinary_access = mode;
        let ticket = store.request_enable_if_current(&before, &settings).unwrap();
        store
            .record_provisioned(&ticket, before.binding.unwrap())
            .unwrap();
        let approved = owners.snapshot().unwrap();
        assert!(approved.keys.is_empty() && !approved.remote_access);
        (approved, None)
    } else {
        let (approved, key) = approve(&owners);
        (approved, Some(key))
    };
    let state = authority_root.path().join("installation");
    let sharing = Sharing::open(&store, &state, owners).unwrap();
    let original_snapshot = store.snapshot().unwrap();
    let consent = Consent {
        expected: original_snapshot.clone(),
        owner_revision: approved.revision,
        operation: OperationId::new(),
    };
    assert_eq!(
        sharing.bind(&consent, &target, || false),
        Err(Error::Cancelled)
    );
    assert!(sharing.lookup(&consent.operation).unwrap().is_none());
    if profile_upgrade {
        let logical: LogicalSessionId = consent.operation.as_str().to_owned().try_into().unwrap();
        let source_digest = Sharing::profile_source_digest(&target).unwrap();
        assert!(!sharing.root.join("host-sessions.json").exists());
        let reopened_absent =
            Sharing::open(&store, &state, fixture_owners(&store, vault.clone())).unwrap();
        assert!(
            reopened_absent
                .profile_publication_no_effect(&logical, &target, &source_digest)
                .unwrap(),
            "empty namespace can recover without enabling HOST or creating its journal"
        );
        assert!(!sharing.root.join("host-sessions.json").exists());
        assert!(!sharing.root.join("host-sessions.lock").exists());
        // Prepare an existing empty namespace too, to qualify both recovery paths.
        SessionControl::existing_only(&sharing.root).unwrap();
        sharing.sessions.binding_namespace().unwrap();
        let bytes = std::fs::read(sharing.root.join("host-sessions.json")).unwrap();
        let reopened =
            Sharing::open(&store, &state, fixture_owners(&store, vault.clone())).unwrap();
        assert!(
            reopened
                .profile_publication_no_effect(&logical, &target, &source_digest)
                .unwrap(),
            "fresh exact private source can recover a pre-effect intent after reopen"
        );
        assert_eq!(
            bytes,
            std::fs::read(sharing.root.join("host-sessions.json")).unwrap()
        );
        assert_eq!(
            reopened.profile_publication_no_effect(&logical, &target, &"0".repeat(64)),
            Err(Error::Conflict)
        );
    }
    if profile_upgrade {
        let logical: LogicalSessionId = consent.operation.as_str().to_owned().try_into().unwrap();
        let source_digest = Sharing::profile_source_digest(&target).unwrap();
        let config_file = tempfile::tempdir().unwrap();
        let selected_path = config_file.path().join("selected-config.toml");
        let original_profile = festerm_config::Profile::local("Original", "/bin/sh", vec![], None)
            .unwrap()
            .with_persistence(
                festerm_config::PersistenceProviderKind::FestermSessiond,
                "ordinary-private-local",
            )
            .unwrap();
        let candidate = festerm_config::LocalTunnelHosting::for_catalog(
            logical.as_str(),
            OperationId::new().as_str(),
            true,
        )
        .unwrap();
        let captured_profile = original_profile
            .clone()
            .with_pending_profile_publication(Some(
                festerm_config::PendingProfilePublication::new(
                    candidate,
                    source_digest.clone(),
                    "2".repeat(64),
                )
                .unwrap(),
            ))
            .unwrap();
        festerm_config::Configuration::new(vec![captured_profile.clone()])
            .unwrap()
            .save_to_path(&selected_path)
            .unwrap();
        let (ready, wait_ready) = std::sync::mpsc::channel();
        let (resume, wait_resume) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let sharing_ref = &sharing;
            let consent_ref = &consent;
            let target_ref = &target;
            let logical_ref = &logical;
            let selected_path_ref = &selected_path;
            let captured_profile_ref = &captured_profile;
            let worker = scope.spawn(move || {
                let mut calls = 0;
                sharing_ref.bind_profile(consent_ref, target_ref, logical_ref, || {
                    calls += 1;
                    // Exact boundary: bind_existing's initial current check,
                    // before consent/admission acquisition. Return the captured
                    // old result after retirement to exercise the second check.
                    if calls == 5 {
                        ready.send(()).unwrap();
                        wait_resume.recv_timeout(Duration::from_secs(5)).unwrap();
                        true
                    } else {
                        festerm_config::Configuration::load_from_path(selected_path_ref)
                            .ok()
                            .is_some_and(|configuration| {
                                configuration.profile(captured_profile_ref.identifier())
                                    == Some(captured_profile_ref)
                            })
                    }
                })
            });
            wait_ready.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(
                sharing
                    .with_profile_publication_no_effect(&logical, &target, &source_digest, || {
                        let configuration =
                            festerm_config::Configuration::load_from_path(&selected_path).unwrap();
                        assert_eq!(
                            configuration.profile(captured_profile.identifier()),
                            Some(&captured_profile)
                        );
                        configuration
                            .with_edited_profile(
                                Some(captured_profile.identifier()),
                                original_profile.clone(),
                            )
                            .unwrap()
                            .save_to_path(&selected_path)
                            .unwrap();
                        true
                    })
                    .unwrap(),
                Some(true)
            );
            resume.send(()).unwrap();
            assert_eq!(worker.join().unwrap(), Err(Error::Cancelled));
        });
        assert!(sharing.lookup(&consent.operation).unwrap().is_none());
        assert!(native_binding::probe(
            target.runtime_root(),
            target.identity(),
            &native_binding::profile_fingerprint(&target).unwrap()
        )
        .unwrap()
        .is_none());
        marker(&frontend, "after-retired-intent-race");
    }
    let prepared = if profile_upgrade {
        let logical: LogicalSessionId = consent.operation.as_str().to_owned().try_into().unwrap();
        sharing
            .bind_profile(&consent, &target, &logical, || true)
            .unwrap()
    } else {
        sharing.bind(&consent, &target, || true).unwrap()
    };
    assert_eq!(prepared.phase, BindingPhase::Prepared);
    if profile_upgrade {
        assert!(
            !sharing
                .profile_publication_no_effect(
                    &prepared.binding.logical,
                    &target,
                    &Sharing::profile_source_digest(&target).unwrap()
                )
                .unwrap(),
            "a prepared protected operation cannot be retried as NoEffect"
        );
    }

    assert!(!prepared.binding.source_authority.is_legacy());
    assert_eq!(sharing.bind(&consent, &target, || true).unwrap(), prepared);
    let mut calls = 0;
    assert_eq!(
        sharing.bind(&consent, &target, || {
            calls += 1;
            calls < 4
        }),
        Err(Error::Cancelled)
    );
    assert_eq!(
        sharing.lookup(&consent.operation).unwrap().unwrap().binding,
        prepared.binding
    );
    marker(&frontend, "after-private-bind");
    let mut forged = prepared.clone();
    forged.binding.identity.created_at_unix_ms += 1;
    assert_eq!(sharing.switch(&forged, || true), Err(Error::Denied));
    assert_eq!(sharing.switch(&prepared, || false), Err(Error::Cancelled));
    let active_receipt = sharing.switch(&prepared, || true).unwrap();
    assert_eq!(active_receipt.phase, BindingPhase::Active);
    marker(&frontend, "after-switch");
    let visible = sharing
        .sessions
        .inventory(&approved.binding.principal, |state| {
            assert!(state.grant.as_ref().is_none_or(|grant| grant.remote_access));
            Ok::<_, festerm_sessiond::host_control::ControlError>(())
        })
        .unwrap();
    assert!(visible
        .sessions
        .iter()
        .any(|entry| entry.summary.target.logical == prepared.binding.logical));
    if mode == crate::lifecycle::OrdinaryAccess::ProviderOwner {
        assert!(sharing.owners.snapshot().unwrap().keys.is_empty());
    }
    drop(sharing);
    let sharing = Sharing::open(&store, &state, fixture_owners(&store, vault.clone())).unwrap();
    let resumed = sharing.lookup(&consent.operation).unwrap().unwrap();
    assert_eq!(resumed.binding, prepared.binding);
    assert_eq!(
        sharing.bind(&consent, &target, || true).unwrap().phase,
        BindingPhase::Active
    );
    marker(&frontend, "after-resume");
    let mut saved_profile_consent = None;
    if profile_upgrade {
        let logical = resumed.binding.logical.clone();
        let profile_consent = OperationId::new();
        let recipe = festerm_host_protocol::Recipe {
            shell: None,
            cwd: None,
            args: vec![],
        };
        let publish = |enabled, current: bool| {
            sharing.export_profile(
                &target,
                &logical,
                profile_consent.as_str(),
                "Original live profile",
                recipe.clone(),
                enabled,
                || current,
            )
        };
        saved_profile_consent = Some(profile_consent.clone());
        publish(true, true).unwrap();
        let source_digest = Sharing::profile_source_digest(&target).unwrap();
        let journal_before = std::fs::read(sharing.root.join("host-sessions.json")).unwrap();
        // A reopened caller settles an already published operation without exporting again.
        let reopened =
            Sharing::open(&store, &state, fixture_owners(&store, vault.clone())).unwrap();
        assert!(reopened
            .confirmed_profile_publication(
                &logical,
                profile_consent.as_str(),
                "Original live profile",
                &recipe,
                &source_digest
            )
            .unwrap());
        assert_eq!(
            journal_before,
            std::fs::read(sharing.root.join("host-sessions.json")).unwrap()
        );
        assert!(matches!(
            reopened.confirmed_profile_publication(
                &logical,
                profile_consent.as_str(),
                "Original live profile",
                &recipe,
                &"0".repeat(64)
            ),
            Err(Error::Denied)
        ));
        let mut changed_recipe = recipe.clone();
        changed_recipe.args.push("different".into());
        assert!(!reopened
            .confirmed_profile_publication(
                &logical,
                profile_consent.as_str(),
                "Original live profile",
                &changed_recipe,
                &source_digest
            )
            .unwrap());
        assert!(!reopened
            .confirmed_profile_publication(
                &logical,
                OperationId::new().as_str(),
                "Original live profile",
                &recipe,
                &source_digest
            )
            .unwrap());
        // A protected association settles without a connected-source argument.
        assert_eq!(
            reopened
                .with_confirmed_profile_publication(
                    &logical,
                    profile_consent.as_str(),
                    "Original live profile",
                    &recipe,
                    &source_digest,
                    true,
                    || true
                )
                .unwrap(),
            Some(true)
        );
        publish(false, true).unwrap();
        assert!(!reopened
            .confirmed_profile_publication(
                &logical,
                profile_consent.as_str(),
                "Original live profile",
                &recipe,
                &source_digest
            )
            .unwrap());
        let first = publish(true, true).unwrap();

        assert_eq!(
            sharing
                .sessions
                .profile_status(&logical, profile_consent.as_str())
                .unwrap(),
            Some((first, true))
        );
        store.revoke().unwrap();
        assert_eq!(
            publish(true, true),
            Err(Error::Revoked),
            "inactive host cannot publish"
        );
        let stopping = store.snapshot().unwrap();
        store
            .confirm_stopped(stopping.epoch, stopping.binding.as_ref().unwrap())
            .unwrap();
        let disabled = store.snapshot().unwrap();
        let ticket = store
            .request_enable_if_current(&disabled, &disabled.settings)
            .unwrap();
        store
            .record_provisioned(&ticket, disabled.binding.unwrap())
            .unwrap();
        let owner = sharing.owners.snapshot().unwrap();
        let owner = sharing
            .owners
            .approve_permissions(owner.revision, owner.remote_access, owner.capabilities)
            .unwrap();
        assert!(owner.revision.get() > resumed.binding.owner_epoch.get());
        assert!(store.snapshot().unwrap().epoch + 1 > resumed.binding.host_epoch.get());
        assert!(
            matches!(
                sharing.admission(&resumed.binding, false),
                Err(Error::Stale)
            ),
            "strict binding admission remains stale"
        );
        let off = publish(false, true).unwrap();
        assert!(off.get() > first.get());
        assert_eq!(
            sharing
                .sessions
                .profile_status(&logical, profile_consent.as_str())
                .unwrap(),
            Some((off, false))
        );
        assert_eq!(publish(true, false), Err(Error::Cancelled));
        let mut checks = 0;
        assert_eq!(
            sharing.export_profile(
                &target,
                &logical,
                profile_consent.as_str(),
                "Original live profile",
                recipe.clone(),
                true,
                || {
                    checks += 1;
                    checks == 1
                },
            ),
            Err(Error::Cancelled),
            "cancellation while acquiring fresh authority cannot publish"
        );
        assert_eq!(
            sharing
                .sessions
                .profile_status(&logical, profile_consent.as_str())
                .unwrap(),
            Some((off, false))
        );
        let mut on = publish(true, true)
            .expect("explicit profile On must reauthorize the same live source under fresh policy");
        assert!(on.get() > off.get());
        assert!(sharing.confirmed_profile_publication(&logical, profile_consent.as_str(), "Original live profile", &recipe, &source_digest).unwrap(), "read-only settlement accepts current same-owner policy after upgrade without changing the original binding");
        assert_eq!(
            sharing.lookup(&consent.operation).unwrap().unwrap().binding,
            prepared.binding
        );

        if profile_contention {
            use fs2::FileExt;
            for kind in ["policy", "catalog", "lease"] {
                publish(false, true).unwrap();
                let held: Box<dyn std::any::Any + Send> = match kind {
                    "policy" => Box::new(store.with_owned_lease(|_, _, lease| Ok(lease)).unwrap()),
                    _ => {
                        let path = if kind == "catalog" {
                            state.join("daemon/host-sessions.lock")
                        } else {
                            runtime.join(format!(
                                "host-daemon-{}.lock",
                                target.identity().created_at_unix_ms
                            ))
                        };
                        let file = std::fs::OpenOptions::new()
                            .read(true)
                            .write(true)
                            .open(path)
                            .unwrap();
                        FileExt::try_lock_exclusive(&file).unwrap();
                        Box::new(file)
                    }
                };
                let release = std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(50));
                    drop(held);
                });
                on = publish(true, true).unwrap();
                release.join().unwrap();
                assert_eq!(
                    sharing.lookup(&consent.operation).unwrap().unwrap().binding,
                    resumed.binding
                );
                assert_eq!(
                    before,
                    festerm_sessiond::list_running_sessions_strict_in(&runtime).unwrap()
                );
                marker(&frontend, &format!("after-{kind}-contention"));
            }
        }
        assert_eq!(
            sharing
                .sessions
                .profile_status(&logical, profile_consent.as_str())
                .unwrap(),
            Some((on, true))
        );
        assert!(
            matches!(
                sharing.admission(&resumed.binding, false),
                Err(Error::Stale)
            ),
            "initial bind/switch epoch checks must not be weakened"
        );
        assert_eq!(
            sharing.lookup(&consent.operation).unwrap().unwrap().binding,
            resumed.binding
        );
        let visible = sharing
            .sessions
            .inventory(&owner.binding.principal, |state| {
                assert!(state.grant.as_ref().is_none_or(|grant| grant.remote_access));
                Ok::<_, festerm_sessiond::host_control::ControlError>(())
            })
            .unwrap();
        assert!(visible
            .sessions
            .iter()
            .any(|entry| entry.summary.target.logical == logical));
        marker(&frontend, "after-policy-advance-profile-on");
        assert_eq!(key_before, digest());
        assert_eq!(
            before,
            festerm_sessiond::list_running_sessions_strict_in(&runtime).unwrap()
        );
    }
    if let Some(key) = key {
        sharing.owners.revoke(approved.revision, key).unwrap();
    } else {
        store.revoke().unwrap();
    }
    assert!(matches!(
        sharing.switch(&resumed, || true),
        Err(Error::Revoked | Error::Stale)
    ));
    let released = sharing
        .release(&sharing.lookup(&consent.operation).unwrap().unwrap())
        .unwrap();
    assert_eq!(released.phase, BindingPhase::Released);
    assert_eq!(sharing.rollback(&released).unwrap(), released);
    assert!(sharing.switch(&released, || true).is_err());
    if let Some(profile_consent) = saved_profile_consent {
        assert!(
            sharing
                .export_profile(
                    &target,
                    &released.binding.logical,
                    profile_consent.as_str(),
                    "Original live profile",
                    festerm_host_protocol::Recipe {
                        shell: None,
                        cwd: None,
                        args: vec![]
                    },
                    true,
                    || true,
                )
                .is_err(),
            "released source must never enter active-profile publication"
        );
        assert_eq!(
            sharing.lookup(&consent.operation).unwrap().unwrap().phase,
            BindingPhase::Released
        );
    }
    marker(&frontend, "after-revocation-release-rollback");
    assert_eq!(key_before, digest());
    assert_eq!(
        before,
        festerm_sessiond::list_running_sessions_strict_in(&runtime).unwrap()
    );
    if mode == crate::lifecycle::OrdinaryAccess::OwnerOnly {
        assert_eq!(store.snapshot().unwrap(), original_snapshot);
    } else {
        assert_eq!(store.snapshot().unwrap().phase, Phase::StopRequested);
        assert!(sharing.owners.snapshot().unwrap().keys.is_empty());
    }
    assert!(sharing
        .sessions
        .inventory(&approved.binding.principal, |_| Ok::<
            _,
            festerm_sessiond::host_control::ControlError,
        >(()))
        .unwrap()
        .sessions
        .is_empty());
    assert_eq!(frontend.local_session_target().unwrap(), target);
    assert!(prepared.binding.source_installation.is_empty());
    assert!(prepared.binding.source_installation_digest.is_empty());
    frontend.try_send_input(b"PRIVATE-EXIT\n").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !festerm_sessiond::list_running_sessions_strict_in(&runtime)
        .unwrap()
        .is_empty()
    {
        let _ = frontend.try_recv_event();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        !runtime.join(&capability).exists(),
        "ordinary exit retained generation capability"
    );
    storage::write_new_private(&native, Path::new("sharing-evidence.json"), &serde_json::to_vec(
        &serde_json::json!({
            "identity": target.identity(),
            "original_frontend_kind": before[0].attached_by,
            "original_frontend_registry_unchanged": true,
            "prepared": prepared,
            "active": active_receipt,
            "released": released,
            "original_capability_sha256": key_before.iter().map(|byte| format!("{byte:02x}")).collect::<String>(),
            "master_snapshot_unchanged": original_snapshot,
            "markers": ["before-bind", "after-private-bind", "after-switch", "after-resume", "after-revocation-release-rollback"],
            "ordinary_exit_key_absent": true,
            "legacy_source_files_created": false,
        })
    ).unwrap()).unwrap();
    println!(
        "ordinary-private Local case: same PID/generation/frontend/PTY through bind/switch/resume/revoke/release/rollback; no legacy source receipts, provider, frontend acquisition by sharing or duplicate shell; fixture={}",
        native_path.display()
    );
    drop(frontend);
    drop(cleanup);
    if let Some(evidence) = std::env::var_os("FESTERM_PRIVATE_SHARING_EVIDENCE") {
        let destination = std::path::PathBuf::from(evidence);
        assert!(destination.is_absolute() && destination.is_dir());
        std::fs::rename(
            &native_path,
            destination.join(native_path.file_name().unwrap()),
        )
        .unwrap();
    } else {
        std::fs::remove_dir_all(&native_path).unwrap();
    }
}
