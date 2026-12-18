use super::*;
use festerm_sessiond::private_storage as storage;

// A thread-local OS-known-folder substitute, never a process environment change.
// The old Enable path ignores it; the first-setup regression fails in storage.
thread_local! {
    static WINDOWS_LOCAL_DATA: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn windows_local_data() -> Option<PathBuf> {
    WINDOWS_LOCAL_DATA.with_borrow(Clone::clone)
}

fn with_windows_local_data<T>(base: &Path, operation: impl FnOnce() -> T) -> T {
    struct Reset(Option<PathBuf>);
    impl Drop for Reset {
        fn drop(&mut self) {
            WINDOWS_LOCAL_DATA.with_borrow_mut(|slot| *slot = self.0.take());
        }
    }
    let previous = WINDOWS_LOCAL_DATA.with_borrow_mut(|slot| slot.replace(base.to_path_buf()));
    let _reset = Reset(previous);
    operation()
}

#[test]
fn desktop_remote_access_first_enable_initializes_missing_windows_app_data_parents() {
    let local = storage::private_test_directory();
    let state = local
        .path()
        .join("fes/fesTerm/data/remote-access-desktop-v1");
    assert!(!local.path().join("fes").exists());
    let published = std::cell::Cell::new(false);
    let mut work = request(&state, Operation::Enable, Scope::Absent);
    work.draft.account = "42".into();
    let result = with_windows_local_data(local.path(), || {
        assert_eq!(windows_local_data().as_deref(), Some(local.path()));
        Native.execute_with(
            work,
            &CancellationToken::new(),
            mpsc::sync_channel(1).0,
            |_, _| Ok(()),
            |_, cache| {
                published.set(true);
                assert_eq!(cache, state.join("signed-release-cache"));
                // Stop before any cache publication, native service or vault work.
                Err(Failure::PlatformPrerequisite)
            },
        )
    });
    assert!(
        published.get(),
        "first Enable must pass fresh local storage initialization; storage_failure={:?}",
        result.as_ref().err()
    );
    let report = result.unwrap();
    assert_eq!(report.failure, Some(Failure::PlatformPrerequisite));
    let Scope::Present(snapshot) = report.scope else {
        panic!("fresh Disabled installation must be observed")
    };
    assert_eq!(snapshot.phase, Phase::Disabled);
    assert!(snapshot.binding.is_none() && snapshot.pending_ticket().is_none());
    for name in ["fes", "fes/fesTerm", "fes/fesTerm/data"] {
        drop(storage::private_directory(&local.path().join(name), false).unwrap());
    }
    for name in [
        "signed-release-cache",
        "native-service.json",
        "owner-enrollment.json",
        "host-cloud.json",
        "daemon",
    ] {
        assert!(!state.join(name).exists(), "{name}");
    }
}

fn refused_first_windows_enable(local: &Path, state: &Path) -> Failure {
    let mut work = request(state, Operation::Enable, Scope::Absent);
    work.draft.account = "42".into();
    with_windows_local_data(local, || {
        Native
            .execute_with(
                work,
                &CancellationToken::new(),
                mpsc::sync_channel(1).0,
                |_, _| Ok(()),
                |_, _| panic!("refused parent or installation cannot publish or invoke a service"),
            )
            .err()
            .expect("unsafe or foreign first setup must refuse")
    })
}

#[test]
fn desktop_remote_access_first_enable_never_creates_os_parent_or_custom_ancestry() {
    let fixture = storage::private_test_directory();
    let missing_os = fixture.path().join("missing-LocalAppData");
    let state = missing_os.join("fes/fesTerm/data/remote-access-desktop-v1");
    assert_eq!(
        refused_first_windows_enable(&missing_os, &state),
        Failure::PrivateStorage
    );
    assert!(
        !missing_os.exists(),
        "OS-owned anchor is not application initialization scope"
    );
    let custom = fixture.path().join("other-app/remote-access-desktop-v1");
    assert_eq!(
        refused_first_windows_enable(fixture.path(), &custom),
        Failure::PrivateStorage
    );
    assert!(!fixture.path().join("fes").exists());
    assert!(!fixture.path().join("other-app").exists());
}

#[test]
fn desktop_remote_access_first_enable_preserves_foreign_recordless_and_corrupt_state() {
    for state_kind in ["headless", "recordless", "corrupt"] {
        let local = storage::private_test_directory();
        let state = local
            .path()
            .join("fes/fesTerm/data/remote-access-desktop-v1");
        let parents = windows_default_state_parents(&state, local.path()).unwrap();
        if state_kind == "recordless" {
            drop(storage::private_directory(&state, true).unwrap());
        } else {
            let store = Store::create(
                &state,
                if state_kind == "headless" {
                    Origin::Headless
                } else {
                    Origin::Desktop
                },
                Draft::default().settings().unwrap(),
            )
            .unwrap();
            drop(store);
            if state_kind == "corrupt" {
                std::fs::write(state.join("host-lifecycle.json"), b"{").unwrap();
            }
        }
        let before = std::fs::read(state.join("host-lifecycle.json")).ok();
        assert_eq!(
            refused_first_windows_enable(local.path(), &state),
            Failure::PrivateStorage
        );
        assert_eq!(
            std::fs::read(state.join("host-lifecycle.json")).ok(),
            before
        );
        for name in [
            "signed-release-cache",
            "native-service.json",
            "owner-enrollment.json",
            "daemon",
        ] {
            assert!(!state.join(name).exists());
        }
        drop(parents);
    }
}

#[test]
fn desktop_remote_access_first_enable_cancel_and_file_parent_have_no_effects() {
    let local = storage::private_test_directory();
    let state = local
        .path()
        .join("fes/fesTerm/data/remote-access-desktop-v1");
    let cancel = CancellationToken::new();
    cancel.cancel();
    let result = with_windows_local_data(local.path(), || {
        Native.execute_with(
            request(&state, Operation::Enable, Scope::Absent),
            &cancel,
            mpsc::sync_channel(1).0,
            |_, _| -> Result<(), Failure> { panic!("cancel cannot acquire") },
            |_, _| panic!("cancel cannot publish"),
        )
    });
    assert!(matches!(result, Err(Failure::Cancelled)));
    assert!(!local.path().join("fes").exists());
    std::fs::write(local.path().join("fes"), b"retained-original").unwrap();
    assert_eq!(
        refused_first_windows_enable(local.path(), &state),
        Failure::PrivateStorage
    );
    assert_eq!(
        std::fs::read(local.path().join("fes")).unwrap(),
        b"retained-original"
    );
}

#[cfg(unix)]
#[test]
fn desktop_remote_access_first_enable_refuses_unsafe_or_linked_parent_without_repair() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    for linked in [false, true] {
        let local = storage::private_test_directory();
        let outside = storage::private_test_directory();
        let parent = local.path().join("fes");
        if linked {
            symlink(outside.path(), &parent).unwrap();
        } else {
            std::fs::create_dir(&parent).unwrap();
            std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o777)).unwrap();
        }
        let state = local
            .path()
            .join("fes/fesTerm/data/remote-access-desktop-v1");
        assert_eq!(
            refused_first_windows_enable(local.path(), &state),
            Failure::PrivateStorage
        );
        assert!(!outside.path().join("fesTerm").exists());
        if linked {
            assert!(std::fs::symlink_metadata(&parent)
                .unwrap()
                .file_type()
                .is_symlink());
        } else {
            assert_eq!(
                std::fs::metadata(&parent).unwrap().permissions().mode() & 0o777,
                0o777
            );
            assert!(!parent.join("fesTerm").exists());
        }
    }
}

#[cfg(windows)]
#[test]
fn desktop_remote_access_first_enable_windows_layout_matches_known_folders() {
    let base = directories::BaseDirs::new().unwrap();
    assert_eq!(
        Controller::state_root().unwrap(),
        base.data_local_dir()
            .join("fes/fesTerm/data/remote-access-desktop-v1")
    );
}

#[cfg(windows)]
#[test]
fn desktop_remote_access_first_enable_windows_refuses_unsafe_native_parent_dacl() {
    let local = storage::private_test_directory();
    let parent = local.path().join("fes");
    drop(storage::private_directory(&parent, true).unwrap());
    // Modify only this fresh disposable fixture. No token/OS policy changes,
    // administrator requirement, inheritance reset or production path is used.
    let tool = festerm_windows_security::system_directory()
        .unwrap()
        .join("icacls.exe");
    let acl = |grant: bool| {
        use std::process::{Command, Stdio};
        let mut command = Command::new(&tool);
        command.arg(&parent);
        if grant {
            command.args(["/grant", "*S-1-1-0:(F)"]);
        }
        let mut child = command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("owned fixture ACL operation exceeded deadline");
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let output = child.wait_with_output().unwrap();
        assert!(output.stdout.len() + output.stderr.len() < 8192);
        output
    };
    let changed = acl(true);
    assert!(
        changed.status.success(),
        "fixture ACL must actually become unsafe"
    );
    let before = acl(false);
    assert!(before.status.success());
    let state = parent.join("fesTerm/data/remote-access-desktop-v1");
    assert_eq!(
        refused_first_windows_enable(local.path(), &state),
        Failure::PrivateStorage
    );
    let after = acl(false);
    assert!(after.status.success());
    assert_eq!(
        after.stdout, before.stdout,
        "refusal must not repair the unsafe DACL"
    );
    assert!(!parent.join("fesTerm").exists());
}

fn request(root: &Path, operation: Operation, expected: Scope) -> Request {
    Request {
        metadata_review: None,
        metadata_cancel: None,
        operation,
        expected,
        root: root.into(),
        draft: Draft::default(),
        cancel_fence: false,
        owned: Arc::new(Mutex::new(None)),
        owner_revision: None,
        sharing: None,
        release: None,
        bound_enable_discard: None,
    }
}

fn execute(request: Request) -> Result<Report, Failure> {
    Native.execute(request, &CancellationToken::new(), mpsc::sync_channel(1).0)
}

#[test]
fn desktop_remote_access_native_refresh_never_promotes_legacy_or_enrolls_a_device() {
    for ordinary_access in [OrdinaryAccess::OwnerOnly, OrdinaryAccess::ProviderOwner] {
        let root = storage::private_test_directory();
        let path = root.path().join("desktop");
        let settings = Settings {
            ordinary_access,
            ..Draft::default().settings().unwrap()
        };
        let store = Store::create(&path, Origin::Desktop, settings).unwrap();
        let before = store.snapshot().unwrap();
        let record = path.join("host-lifecycle.json");
        let original = std::fs::read(&record).unwrap();
        if ordinary_access == OrdinaryAccess::OwnerOnly {
            assert!(!std::str::from_utf8(&original)
                .unwrap()
                .contains("ordinary_access"));
        }
        let report = execute(request(&path, Operation::Refresh, Scope::Unobserved)).unwrap();
        assert_eq!(report.scope, Scope::Present(before.clone().into()));
        assert_eq!(store.snapshot().unwrap(), before);
        assert_eq!(std::fs::read(record).unwrap(), original);
        assert!(!report.owner_approved);
        assert!(report.owner_binding.is_none());
        assert!(!path.join("owner-enrollment.json").exists());
        assert!(!path.join("native-service.json").exists());
    }
}

fn sharing_request(root: &Path, step: ShareStep, expected: Scope) -> Request {
    let mut work = request(root, Operation::Share(step), expected);
    let target = ShareTarget {
        tab: crate::tabs::TabId::next_for_test(),
        profile: None,
        lifecycle_generation: 1,
        identity: festerm_sessiond::NativeSessionIdentity {
            name: "untrusted-metadata-only".into(),
            pid: 1,
            created_at_unix_ms: 1,
            endpoint: "never-opened".into(),
        },
        source: None,
    };
    work.sharing = Some(ShareTask {
        current: Arc::new(Mutex::new(vec![target.clone()])),
        target,
        operation: uuid::Uuid::new_v4().to_string(),
        epoch: Some((Arc::new(AtomicU64::new(0)), 0)),
    });
    work
}

#[test]
fn desktop_remote_access_sharing_native_original_parse_and_origin_refuse_without_namespace() {
    let root = storage::private_test_directory();
    let path = root.path().join("desktop");
    let store =
        Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
    let before = store.snapshot().unwrap();
    for step in [ShareStep::Resume, ShareStep::Release, ShareStep::Rollback] {
        let mut work = sharing_request(&path, step, Scope::Present(before.clone().into()));
        work.sharing.as_mut().unwrap().operation = "not-an-original-operation".into();
        assert!(matches!(execute(work), Err(Failure::InvalidDraft)));
        assert_eq!(store.snapshot().unwrap(), before);
        assert!(!path.join("daemon").exists());
        assert!(!path.join("owner-enrollment.json").exists());
    }
    let foreign = root.path().join("headless");
    let store = Store::create(
        &foreign,
        Origin::Headless,
        Draft::default().settings().unwrap(),
    )
    .unwrap();
    let before = store.snapshot().unwrap();
    for step in [
        ShareStep::Bind,
        ShareStep::Switch,
        ShareStep::Resume,
        ShareStep::Release,
        ShareStep::Rollback,
    ] {
        assert!(matches!(
            execute(sharing_request(
                &foreign,
                step,
                Scope::Present(before.clone().into())
            )),
            Err(Failure::PrivateStorage)
        ));
        assert_eq!(store.snapshot().unwrap(), before);
        assert!(!foreign.join("daemon").exists());
    }
}

#[test]
fn desktop_remote_access_sharing_native_stale_cancel_and_account_refuse_before_authority() {
    let root = storage::private_test_directory();
    let path = root.path().join("desktop");
    let store =
        Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
    let ticket = store
        .request_enable(&Draft::default().settings().unwrap())
        .unwrap();
    store
        .record_provisioned(
            &ticket,
            festerm_host_setup::lifecycle::Binding {
                host_id: "11111111-1111-4111-8111-111111111111".into(),
                account: "github:42".into(),
                qualified_tunnel: "synthetic-cluster/synthetic-tunnel".into(),
                cloud_incarnation: "synthetic-incarnation".into(),
                host_key_fingerprint: "synthetic-public-pin".into(),
            },
        )
        .unwrap();
    let before = store.snapshot().unwrap();
    let mut stale = before.clone();
    stale.epoch += 1;
    for step in [ShareStep::Bind, ShareStep::Switch] {
        assert!(matches!(
            execute(sharing_request(
                &path,
                step,
                Scope::Present(stale.clone().into())
            )),
            Err(Failure::ScopeChanged)
        ));
        let mut work = sharing_request(&path, step, Scope::Present(before.clone().into()));
        work.draft.account = "43".into();
        assert!(matches!(execute(work), Err(Failure::ScopeChanged)));
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(matches!(
            Native.execute(
                sharing_request(&path, step, Scope::Present(before.clone().into())),
                &cancel,
                mpsc::sync_channel(1).0,
            ),
            Err(Failure::Cancelled)
        ));
        assert_eq!(store.snapshot().unwrap(), before);
        for file in [
            "daemon",
            "owner-enrollment.json",
            "native-service.json",
            "host-cloud.json",
        ] {
            assert!(!path.join(file).exists());
        }
    }
}

#[test]
fn desktop_remote_access_native_refuses_headless_corrupt_recordless_and_symlink_state() {
    let root = storage::private_test_directory();
    let headless = root.path().join("headless");
    let store = Store::create(
        &headless,
        Origin::Headless,
        Draft::default().settings().unwrap(),
    )
    .unwrap();
    let original = store.snapshot().unwrap();
    assert!(matches!(
        execute(request(&headless, Operation::Refresh, Scope::Unobserved)),
        Err(Failure::PrivateStorage)
    ));
    assert_eq!(store.snapshot().unwrap(), original);
    let recordless = root.path().join("recordless");
    drop(storage::private_directory(&recordless, true).unwrap());
    assert!(matches!(
        execute(request(&recordless, Operation::Refresh, Scope::Unobserved)),
        Err(Failure::PrivateStorage)
    ));
    let desktop = root.path().join("desktop");
    let _store = Store::create(
        &desktop,
        Origin::Desktop,
        Draft::default().settings().unwrap(),
    )
    .unwrap();
    std::fs::write(desktop.join("host-lifecycle.json"), b"{").unwrap();
    assert!(matches!(
        execute(request(&desktop, Operation::Refresh, Scope::Unobserved)),
        Err(Failure::PrivateStorage)
    ));
    assert_eq!(
        std::fs::read(desktop.join("host-lifecycle.json")).unwrap(),
        b"{"
    );
    #[cfg(unix)]
    {
        let healthy = root.path().join("healthy");
        let _healthy = Store::create(
            &healthy,
            Origin::Desktop,
            Draft::default().settings().unwrap(),
        )
        .unwrap();
        let link = root.path().join("linked");
        std::os::unix::fs::symlink(&healthy, &link).unwrap();
        assert!(matches!(
            execute(request(&link, Operation::Refresh, Scope::Unobserved)),
            Err(Failure::PrivateStorage)
        ));
    }
}

#[test]
fn desktop_remote_access_native_stale_epoch_refuses_before_vault_manager_or_network() {
    let root = storage::private_test_directory();
    let path = root.path().join("desktop");
    let store =
        Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
    let mut stale = store.snapshot().unwrap();
    stale.epoch += 1;
    let original = store.snapshot().unwrap();
    for operation in [
        Operation::Enable,
        Operation::ApproveOwner,
        Operation::Start,
        Operation::Disable,
        Operation::Uninstall,
        Operation::InspectOwner,
        Operation::ObserveNative,
        Operation::Reconcile,
        Operation::DiscardBoundEnable,
    ] {
        assert!(matches!(
            execute(request(
                &path,
                operation,
                Scope::Present(stale.clone().into())
            )),
            Err(Failure::ScopeChanged)
        ));
        assert_eq!(store.snapshot().unwrap(), original);
        assert!(!path.join("native-service.json").exists());
        assert!(!path.join("owner-enrollment.json").exists());
        assert!(!path.join("host-cloud.json").exists());
    }
}

#[test]
fn desktop_remote_access_native_cancel_scope_cannot_revoke_a_new_epoch() {
    let root = storage::private_test_directory();
    let path = root.path().join("desktop");
    let store =
        Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
    let original = store.snapshot().unwrap();
    let request = request(
        &path,
        Operation::Disable,
        Scope::Present(original.clone().into()),
    );
    *request.owned.lock().unwrap() = Some(original.clone());
    assert_eq!(cancellation_scope(&store, &request).unwrap(), original);
    store.revoke().unwrap();
    let current = store.snapshot().unwrap();
    assert_eq!(
        cancellation_scope(&store, &request),
        Err(Failure::ScopeChanged)
    );
    assert_eq!(store.snapshot().unwrap(), current);
}

#[test]
fn desktop_remote_access_native_error_ui_never_interpolates_credentials_or_urls() {
    for detail in [
        "owner.vault_locked_or_unavailable TOKEN=PRIVATE",
        "host.cloud_account_changed https://private.invalid/?token=PRIVATE",
        "host.cloud_cleanup_uncertain SECRET=PRIVATE",
    ] {
        let classified = failure(io::Error::other(detail));
        assert!(!classified.message().contains("PRIVATE"));
        assert!(!classified.message().contains("https://"));
    }
    assert_eq!(
        failure(io::Error::other("owner.vault_locked_or_unavailable")),
        Failure::NativeVault
    );
    assert_eq!(
        failure(io::Error::other(
            "host.service_windows_authenticated_graceful_stop_unavailable"
        )),
        Failure::PlatformPrerequisite
    );
}

#[test]
fn desktop_remote_access_native_prerequisite_failure_reports_actual_disabled_partial_state() {
    for signed_files_missing in [false, true] {
        let root = storage::private_test_directory();
        let state = root.path().join("desktop");
        let mut work = request(&state, Operation::Enable, Scope::Absent);
        work.draft.manual_bundle = true;
        if signed_files_missing {
            work.draft.account = "42".into();
        }
        assert!(matches!(
            execute(work),
            Err(error) if error == if signed_files_missing {
                Failure::SignedBundle
            } else {
                Failure::SignIn
            }
        ));
        assert!(
            !state.exists(),
            "prerequisites must precede even local initialization"
        );
    }
}

#[test]
fn desktop_remote_access_automatic_owned_bytes_reach_only_existing_native_boundary() {
    let root = storage::private_test_directory();
    let state = root.path().join("desktop");
    let mut work = request(&state, Operation::Enable, Scope::Absent);
    work.draft.account = "42".into();
    work.draft.manifest = "ignored untrusted manual path".into();
    let bytes = vec![31, 41, 59];
    let report = Native
        .execute_with(
            work,
            &CancellationToken::new(),
            mpsc::sync_channel(1).0,
            |request, _| {
                assert!(!request.draft.manual_bundle);
                assert!(!state.exists());
                Ok(bytes)
            },
            |owned_bytes, cache| {
                assert_eq!(owned_bytes, [31, 41, 59]);
                assert_eq!(cache, state.join("signed-release-cache"));
                assert!(!state.join("native-service.json").exists());
                assert!(!state.join("owner-enrollment.json").exists());
                assert!(!state.join("host-cloud.json").exists());
                // Controlled publisher refusal: no native manager or real signing.
                Err(Failure::PlatformPrerequisite)
            },
        )
        .unwrap_or_else(|_| panic!("authenticated boundary failure retains actual local state"));
    assert_eq!(report.failure, Some(Failure::PlatformPrerequisite));
    assert!(matches!(report.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Disabled));
    assert!(!report.owner_approved);
}

#[test]
fn desktop_remote_access_acquisition_404_and_failures_have_no_effect_or_fallback() {
    use festerm_host_setup::{acquisition::host_bundle::BundleAsset, artifacts::ArtifactError};
    for (error, expected) in [
        (
            HostBundleError::NotPublished(BundleAsset::Manifest),
            Failure::BundleNotPublished,
        ),
        (
            HostBundleError::NotPublished(BundleAsset::Signature),
            Failure::BundleNotPublished,
        ),
        (
            HostBundleError::NotPublished(BundleAsset::Archive),
            Failure::BundleNotPublished,
        ),
        (HostBundleError::Deadline, Failure::AcquisitionUnavailable),
        (
            HostBundleError::Redirect(BundleAsset::Archive),
            Failure::AcquisitionUnavailable,
        ),
        (
            HostBundleError::Status(BundleAsset::Archive, 401),
            Failure::AcquisitionUnavailable,
        ),
        (
            HostBundleError::Verification(ArtifactError::Signature),
            Failure::SignedBundle,
        ),
        (
            HostBundleError::UnsupportedTarget,
            Failure::PlatformPrerequisite,
        ),
        (HostBundleError::Cancelled, Failure::Cancelled),
    ] {
        let root = storage::private_test_directory();
        let state = root.path().join("desktop");
        let mut work = request(&state, Operation::Enable, Scope::Absent);
        work.draft.account = "42".into();
        let result = Native.execute_with(
            work,
            &CancellationToken::new(),
            mpsc::sync_channel(1).0,
            |_, _| Err::<(), _>(acquisition_failure(error)),
            |_, _| panic!("failed acquisition cannot publish or select another source"),
        );
        assert!(matches!(result, Err(error) if error == expected));
        assert!(!state.exists());
        assert!(!expected.message().contains("https://"));
    }
}

#[test]
fn desktop_remote_access_cancellation_during_sync_verification_never_accepts_owned_bytes() {
    let root = storage::private_test_directory();
    let state = root.path().join("desktop");
    let mut work = request(&state, Operation::Enable, Scope::Absent);
    work.draft.account = "42".into();
    let result = Native.execute_with(
        work,
        &CancellationToken::new(),
        mpsc::sync_channel(1).0,
        |_, cancel| {
            cancel.cancel();
            Ok(vec![1, 2, 3])
        },
        |_, _| panic!("late verification is not acceptance"),
    );
    assert!(matches!(result, Err(Failure::Cancelled)));
    assert!(!state.exists());
}

#[test]
fn desktop_remote_access_acquisition_rechecks_epoch_and_same_epoch_settings_before_effects() {
    for revoke in [false, true] {
        let root = storage::private_test_directory();
        let state = root.path().join("desktop");
        let store = Store::create(
            &state,
            Origin::Desktop,
            Draft::default().settings().unwrap(),
        )
        .unwrap();
        let before = store.snapshot().unwrap();
        let mut work = request(
            &state,
            Operation::Enable,
            Scope::Present(before.clone().into()),
        );
        work.draft.account = "42".into();
        let result = Native.execute_with(
            work,
            &CancellationToken::new(),
            mpsc::sync_channel(1).0,
            |_, _| {
                if revoke {
                    store.revoke().unwrap();
                } else {
                    let mut settings = before.settings.clone();
                    settings.friendly_name = "Different consent".into();
                    store.configure(settings).unwrap();
                    assert_eq!(store.snapshot().unwrap().epoch, before.epoch);
                }
                Ok(())
            },
            |_, _| panic!("changed consent cannot publish"),
        );
        assert!(matches!(result, Err(Failure::ScopeChanged)));
        assert!(!state.join("signed-release-cache").exists());
        assert!(!state.join("native-service.json").exists());
        assert!(!state.join("owner-enrollment.json").exists());
        assert!(!state.join("host-cloud.json").exists());
    }
}

#[test]
fn desktop_remote_access_acquisition_cannot_adopt_new_foreign_or_replaced_installation() {
    for origin in [Origin::Desktop, Origin::Headless] {
        let root = storage::private_test_directory();
        let state = root.path().join("desktop");
        let mut work = request(&state, Operation::Enable, Scope::Absent);
        work.draft.account = "42".into();
        let result = Native.execute_with(
            work,
            &CancellationToken::new(),
            mpsc::sync_channel(1).0,
            |_, _| {
                Store::create(&state, origin, Draft::default().settings().unwrap()).unwrap();
                Ok(())
            },
            |_, _| panic!("a new installation requires independent refreshed consent"),
        );
        assert!(matches!(
            result,
            Err(Failure::ScopeChanged | Failure::PrivateStorage)
        ));
        let store = Store::open(&state, origin).unwrap();
        assert_eq!(store.snapshot().unwrap().phase, Phase::Disabled);
        assert!(!state.join("signed-release-cache").exists());
    }
}

#[test]
fn desktop_remote_access_manual_route_is_explicit_and_never_opens_paths_by_default() {
    let root = storage::private_test_directory();
    let state = root.path().join("desktop");
    let mut work = request(&state, Operation::Enable, Scope::Absent);
    work.draft.account = "42".into();
    work.draft.manual_bundle = true;
    work.draft.manifest = "relative".into();
    assert!(matches!(execute(work), Err(Failure::SignedBundle)));
    assert!(!state.exists());
    assert!(!Draft::default().manual_bundle);
}

#[test]
fn desktop_remote_access_enable_requires_setup_phase_before_acquisition_or_publication() {
    let root = storage::private_test_directory();
    let state = root.path().join("desktop");
    let store = Store::create(
        &state,
        Origin::Desktop,
        Draft::default().settings().unwrap(),
    )
    .unwrap();
    store
        .request_enable(&Draft::default().settings().unwrap())
        .unwrap();
    let snapshot = store.snapshot().unwrap();
    assert_eq!(snapshot.phase, Phase::EnableRequested);
    let mut work = request(
        &state,
        Operation::Enable,
        Scope::Present(snapshot.clone().into()),
    );
    work.draft.account = "42".into();
    let result = Native.execute_with(
        work,
        &CancellationToken::new(),
        mpsc::sync_channel(1).0,
        |_, _| -> Result<(), Failure> { panic!("reconcile the original operation first") },
        |_, _| panic!("no native publication"),
    );
    assert!(matches!(result, Err(Failure::Reconciliation)));
    assert_eq!(store.snapshot().unwrap(), snapshot);
    assert!(!state.join("signed-release-cache").exists());
}

#[test]
fn desktop_remote_access_native_preserves_only_typed_diagnostic_before_classification() {
    use festerm_host_setup::diagnostics::{attach, Category, Recovery, Stage};
    let expected = HostSetupDiagnostic {
        stage: Stage::Creation,
        http_status: Some(400),
        category: Category::Response,
        recovery: Recovery::Reconcile,
    };
    let error = attach(
        io::Error::other("host.cloud_response_refused private-token-path"),
        expected,
    );
    let runtime = runtime().unwrap();
    let mut diagnostic = None;
    let result: Result<(), Failure> = run_async(
        &runtime,
        &CancellationToken::new(),
        &mut diagnostic,
        async { Err(error) },
    );
    assert_eq!(result, Err(Failure::CloudUncertain));
    assert_eq!(diagnostic, Some(expected));
    assert!(!format!("{diagnostic:?}").contains("private-token-path"));
}

#[test]
fn desktop_remote_access_native_diagnostic_matches_new_owned_enable_epoch_not_replacement() {
    use festerm_host_setup::diagnostics::{Category, Recovery, Stage};
    let root = storage::private_test_directory();
    let path = root.path().join("desktop");
    let store =
        Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
    store
        .request_enable(&Draft::default().settings().unwrap())
        .unwrap();
    let owned = store.snapshot().unwrap();
    let work = request(&path, Operation::Enable, Scope::Absent);
    let diagnostic = Some(HostSetupDiagnostic {
        stage: Stage::Creation,
        http_status: Some(400),
        category: Category::ProviderRejected,
        recovery: Recovery::Reconcile,
    });
    let scope = Scope::Present(owned.clone().into());
    assert!(scoped_diagnostic(diagnostic, &work, &scope).is_none());
    *work.owned.lock().unwrap() = Some(owned.clone());
    assert_eq!(scoped_diagnostic(diagnostic, &work, &scope), diagnostic);
    let mut changed = owned.clone();
    changed.epoch += 1;
    assert!(scoped_diagnostic(diagnostic, &work, &Scope::Present(changed.into())).is_none());
    let mut changed = owned.clone();
    changed.installation = uuid::Uuid::new_v4().to_string();
    assert!(scoped_diagnostic(diagnostic, &work, &Scope::Present(changed.into())).is_none());
    let mut changed = owned;
    changed.origin = Origin::Headless;
    assert!(scoped_diagnostic(diagnostic, &work, &Scope::Present(changed.into())).is_none());
    assert!(scoped_diagnostic(diagnostic, &work, &Scope::Absent).is_none());
}

#[test]
fn desktop_remote_access_confirmed_scope_survives_contended_run_history() {
    let root = storage::private_test_directory();
    let path = root.path().join("desktop");
    let store =
        Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
    let ticket = store
        .request_enable(&Draft::default().settings().unwrap())
        .unwrap();
    store
        .record_provisioned(
            &ticket,
            festerm_host_setup::lifecycle::Binding {
                host_id: "11111111-1111-4111-8111-111111111111".into(),
                account: "github:42".into(),
                qualified_tunnel: "synthetic-cluster/synthetic-tunnel".into(),
                cloud_incarnation: "synthetic-incarnation".into(),
                host_key_fingerprint: "synthetic-public-pin".into(),
            },
        )
        .unwrap();
    let confirmed = store.snapshot().unwrap();
    let bytes = std::fs::read(path.join("host-lifecycle.json")).unwrap();
    // Hold the actual protected installation lease only for the ancillary
    // read. The mandatory snapshot has already completed before this seam.
    let directory = storage::private_directory(&path, false).unwrap();
    let report = report_with_run_history(Some(&store), &path, |store| {
        let lease =
            storage::open_private_file(&directory, Path::new("host-lifecycle.lock"), false)?;
        fs2::FileExt::try_lock_exclusive(&lease)?;
        let result = controller::last_run(store);
        drop(lease);
        result
    })
    .unwrap();
    assert_eq!(report.scope, Scope::Present(confirmed.into()));
    assert_eq!(
        report.failure,
        Some(Failure::Observation {
            boundary: ObservationBoundary::RunHistory,
            kind: io::ErrorKind::WouldBlock,
        })
    );
    assert!(report.process.is_none() && report.last_run.is_none());
    assert!(!report.owner_approved);
    assert_eq!(
        std::fs::read(path.join("host-lifecycle.json")).unwrap(),
        bytes
    );

    let lease =
        storage::open_private_file(&directory, Path::new("host-lifecycle.lock"), false).unwrap();
    fs2::FileExt::try_lock_exclusive(&lease).unwrap();
    assert!(matches!(
        super::report(Some(&store), &path),
        Err(Failure::Observation {
            boundary: ObservationBoundary::Scope,
            kind: io::ErrorKind::WouldBlock,
        })
    ));
    assert!(matches!(
        execute(request(&path, Operation::Refresh, Scope::Unobserved)),
        Err(Failure::Observation {
            boundary: ObservationBoundary::Scope,
            kind: io::ErrorKind::WouldBlock,
        })
    ));
    drop(lease);
    assert_eq!(
        std::fs::read(path.join("host-lifecycle.json")).unwrap(),
        bytes
    );
}

#[test]
fn desktop_remote_access_final_failure_survives_unreadable_reobservation() {
    for (original, cancel_during_publish) in [
        (Failure::Cancelled, false),
        (Failure::ScopeChanged, false),
        (Failure::OwnerApproval, false),
        (Failure::NativeVault, false),
        (Failure::SignedBundle, false),
        (Failure::Cancelled, true),
    ] {
        let root = storage::private_test_directory();
        let path = root.path().join("desktop");
        let store =
            Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
        let before = store.snapshot().unwrap();
        let bytes = std::fs::read(path.join("host-lifecycle.json")).unwrap();
        let mut work = request(
            &path,
            Operation::Enable,
            Scope::Present(before.clone().into()),
        );
        work.draft.account = "42".into();
        let cancel = CancellationToken::new();
        let held = Mutex::new(None);
        let result = Native
            .execute_with(
                work,
                &cancel,
                mpsc::sync_channel(1).0,
                |_, _| Ok(()),
                |_, _| {
                    let directory = storage::private_directory(&path, false).unwrap();
                    let lease = storage::open_private_file(
                        &directory,
                        Path::new("host-lifecycle.lock"),
                        false,
                    )
                    .unwrap();
                    fs2::FileExt::try_lock_exclusive(&lease).unwrap();
                    *held.lock().unwrap() = Some(lease);
                    if cancel_during_publish {
                        cancel.cancel();
                    }
                    Err(original)
                },
            )
            .unwrap();
        // The real cancellation branch cannot confirm its fence while this
        // lease is held. Preserve that Busy result, never invent Cancelled.
        let expected = if cancel_during_publish {
            Failure::Busy
        } else {
            original
        };
        assert_eq!(result.failure, Some(expected));
        assert_eq!(result.scope, Scope::Unobserved);
        assert!(!result.setup_complete && !result.owner_approved);
        assert!(result.process.is_none() && result.last_run.is_none());
        assert!(result.runtime_history.is_empty() && result.diagnostic.is_none());
        drop(held.lock().unwrap().take());
        assert_eq!(store.snapshot().unwrap(), before);
        assert_eq!(
            std::fs::read(path.join("host-lifecycle.json")).unwrap(),
            bytes
        );
        assert!(!path.join("native-service.json").exists());
    }
}

#[test]
fn desktop_remote_access_observation_warning_does_not_downgrade_final_fences() {
    for error in [
        Failure::Cancelled,
        Failure::ScopeChanged,
        Failure::NativeVault,
        Failure::OwnerApproval,
    ] {
        assert!(
            matches!(retain_observation_failure(Report::default(), error), Err(actual) if actual == error)
        );
    }
    let warning = observation_failure(
        io::Error::new(io::ErrorKind::WouldBlock, "PRIVATE-TOKEN-PATH"),
        ObservationBoundary::FinalScope,
    );
    let report = retain_observation_failure(
        Report {
            setup_complete: true,
            process: Some("Running".into()),
            last_run: Some(controller::RunState::Listening),
            owner_approved: true,
            ..Report::default()
        },
        warning,
    )
    .unwrap();
    assert!(report.setup_complete);
    assert!(report.process.is_none() && report.last_run.is_none());
    assert!(!report.owner_approved);
    assert!(!warning.observation_detail().unwrap().contains("PRIVATE"));
    assert_eq!(
        observation_failure(
            io::Error::other("host.scope_changed"),
            ObservationBoundary::FinalScope
        ),
        Failure::ScopeChanged
    );
}

#[test]
fn desktop_remote_access_runtime_history_requires_current_provisioned_epoch() {
    let root = storage::private_test_directory();
    let store = Store::create(
        &root.path().join("desktop"),
        Origin::Desktop,
        Draft::default().settings().unwrap(),
    )
    .unwrap();
    // Disabled projection must not be blocked or relabelled by obsolete run history.
    std::fs::write(root.path().join("desktop/host-runtime.json"), b"{").unwrap();
    let disabled = report(Some(&store), &root.path().join("desktop")).unwrap();
    assert!(disabled.last_run.is_none());
    assert!(matches!(disabled.scope, Scope::Present(ref state) if state.phase == Phase::Disabled));
    let mut snapshot = store.snapshot().unwrap();
    snapshot.phase = Phase::Provisioned;
    let record = |installation: &str, epoch| {
        serde_json::from_value::<controller::RunRecord>(serde_json::json!({
            "version": 1, "installation": installation, "epoch": epoch,
            "run_id": "11111111-1111-4111-8111-111111111111", "state": "listening", "failure": null
        }))
        .unwrap()
    };
    assert_eq!(
        current_run_state(
            &snapshot,
            Some(record(&snapshot.installation, snapshot.epoch))
        ),
        Some(controller::RunState::Listening)
    );
    assert_eq!(current_run_state(&snapshot, None), None);
    assert_eq!(
        current_run_state(
            &snapshot,
            Some(record("another-installation", snapshot.epoch))
        ),
        None
    );
    assert_eq!(
        current_run_state(
            &snapshot,
            Some(record(&snapshot.installation, snapshot.epoch + 1))
        ),
        None
    );
    snapshot.epoch += 1;
    assert_eq!(
        current_run_state(
            &snapshot,
            Some(record(&snapshot.installation, snapshot.epoch - 1))
        ),
        None
    );
    snapshot.phase = Phase::Disabled;
    assert_eq!(
        current_run_state(
            &snapshot,
            Some(record(&snapshot.installation, snapshot.epoch))
        ),
        None
    );
}

#[test]
fn desktop_remote_access_update_refuses_active_unbound_foreign_and_cancelled_before_acquisition() {
    for origin in [Origin::Desktop, Origin::Headless] {
        for bound in [false, true] {
            let root = storage::private_test_directory();
            let state = root.path().join("host");
            let store =
                Store::create(&state, origin, Draft::default().settings().unwrap()).unwrap();
            if bound {
                let ticket = store
                    .request_enable(&store.snapshot().unwrap().settings)
                    .unwrap();
                store
                    .record_provisioned(
                        &ticket,
                        festerm_host_setup::lifecycle::Binding {
                            host_id: "11111111-1111-4111-8111-111111111111".into(),
                            account: "github:42".into(),
                            qualified_tunnel: "cluster/tunnel".into(),
                            cloud_incarnation: "incarnation".into(),
                            host_key_fingerprint: "public-pin".into(),
                        },
                    )
                    .unwrap();
            }
            let scope = store.snapshot().unwrap();
            let mut work = request(
                &state,
                Operation::Update,
                Scope::Present(scope.clone().into()),
            );
            work.release = Some(festerm_host_setup::services::ReleaseMetadata {
                recorded_version: "0.0.1".into(),
                replacement: None,
            });
            let result = Native.execute_with(
                work,
                &CancellationToken::new(),
                mpsc::sync_channel(1).0,
                |_, _| -> Result<(), Failure> { panic!("blocked update cannot acquire") },
                |_, _| panic!("blocked update cannot publish"),
            );
            assert!(matches!(
                result,
                Err(Failure::UpdateBlocked | Failure::PrivateStorage)
            ));
            let cancel = CancellationToken::new();
            cancel.cancel();
            let cancelled = Native.execute_with(
                request(
                    &state,
                    Operation::Update,
                    Scope::Present(scope.clone().into()),
                ),
                &cancel,
                mpsc::sync_channel(1).0,
                |_, _| -> Result<(), Failure> { panic!("cancelled update cannot acquire") },
                |_, _| panic!("cancelled update cannot publish"),
            );
            assert!(matches!(cancelled, Err(Failure::Cancelled)));
            assert_eq!(store.snapshot().unwrap(), scope);
            assert!(!state.join("signed-release-cache").exists());
            assert!(!state.join("native-service.json").exists());
        }
    }
}

#[test]
fn desktop_remote_access_update_metadata_change_and_invalid_version_refuse_original_retarget() {
    use festerm_host_setup::services::ReleaseMetadata;
    let original = ReleaseMetadata {
        recorded_version: "0.0.1".into(),
        replacement: None,
    };
    assert_eq!(
        check_update_release(Some(&original), Some(&original)),
        Ok(())
    );
    assert_eq!(
        check_update_release(Some(&original), None),
        Err(Failure::UpdateBlocked)
    );
    for version in ["0.0.2", "99.0.0", "invalid"] {
        let changed = ReleaseMetadata {
            recorded_version: version.into(),
            replacement: None,
        };
        assert_eq!(
            check_update_release(Some(&original), Some(&changed)),
            Err(Failure::ScopeChanged)
        );
    }
    let current = ReleaseMetadata {
        recorded_version: festerm_host_setup::VERSION.into(),
        replacement: None,
    };
    assert_eq!(
        check_update_release(Some(&current), Some(&current)),
        Err(Failure::UpdateBlocked)
    );
}

#[test]
fn desktop_remote_access_native_bad_runtime_logs_never_fail_refresh_or_change_scope() {
    let root = storage::private_test_directory();
    let path = root.path().join("desktop");
    let store =
        Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
    let before = store.snapshot().unwrap();
    let directory = storage::private_directory(&path, false).unwrap();
    for bytes in [
        b"legacy worker.exit reason=old\n".to_vec(),
        vec![0xff; 128],
        vec![b'x'; 265_000],
    ] {
        storage::replace_private(&directory, Path::new("worker.log"), &bytes).unwrap();
        let report = execute(request(&path, Operation::Refresh, Scope::Unobserved)).unwrap();
        assert_eq!(report.scope, Scope::Present(before.clone().into()));
        assert!(report.runtime_history.is_empty());
        assert!(report.failure.is_none());
        assert!(report.process.is_none());
        assert_eq!(store.snapshot().unwrap(), before);
    }
}

#[test]
fn desktop_remote_access_removed_host_checks_native_replacement_before_journal_retirement() {
    let root = storage::private_test_directory();
    let path = root.path().join("desktop");
    let store =
        Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
    let ticket = store
        .request_enable(&store.snapshot().unwrap().settings)
        .unwrap();
    let binding = festerm_host_setup::lifecycle::Binding {
        host_id: "11111111-1111-4111-8111-111111111111".into(),
        account: "github:42".into(),
        qualified_tunnel: "fixture-cluster/fixture-tunnel".into(),
        cloud_incarnation: "fixture-incarnation".into(),
        host_key_fingerprint: "fixture-pin".into(),
    };
    store.record_provisioned(&ticket, binding.clone()).unwrap();
    store.revoke().unwrap();
    let stopped = store.snapshot().unwrap();
    store.confirm_stopped(stopped.epoch, &binding).unwrap();
    store.request_cleanup().unwrap();
    let cleanup = store.snapshot().unwrap();
    store.confirm_removed(cleanup.epoch, &binding).unwrap();
    let snapshot = store.snapshot().unwrap();
    assert_eq!(snapshot.phase, Phase::Removed);
    let report = report_with_run_history(Some(&store), &path, |_| {
        panic!("Removed must not read run history")
    })
    .unwrap();
    assert_eq!(report.scope, Scope::Present(snapshot.clone().into()));
    assert!(report.release.is_none());
    // Elevated Windows runners cannot inspect native service records. Their
    // removal report must retain the storage refusal so the maintenance
    // journal cannot be retired on a guess.
    #[cfg(windows)]
    if let Err(error) = festerm_windows_security::current_user_service_context() {
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(report.failure, Some(Failure::PrivateStorage));
        assert_eq!(store.snapshot().unwrap(), snapshot);
        return;
    }
    assert_eq!(report.failure, None);
    let directory = storage::private_directory(&path, false).unwrap();
    drop(storage::open_private_file(&directory, Path::new("native-service.lock"), true).unwrap());
    storage::replace_private(&directory, Path::new("native-service-update.json"), b"{").unwrap();
    let report = report_with_run_history(Some(&store), &path, |_| {
        panic!("Removed must not read run history")
    })
    .unwrap();
    assert_eq!(report.scope, Scope::Present(snapshot.clone().into()));
    assert_eq!(report.failure, Some(Failure::PrivateStorage));
    assert_eq!(store.snapshot().unwrap(), snapshot);
}

#[test]
fn desktop_remote_access_active_file_consent_changes_block_before_acquisition_or_effects() {
    let root = storage::private_test_directory();
    let path = root.path().join("desktop-files");
    let mut settings = Draft::default().settings().unwrap();
    settings.filesystem = Some(festerm_tunnel_bridge::file_protocol::Policy {
        start_in: None,
        locations: None,
        delete: false,
        root: root.path().to_path_buf(),
        write: false,
    });
    let store = Store::create(&path, Origin::Desktop, settings).unwrap();
    let ticket = store
        .request_enable(&store.snapshot().unwrap().settings)
        .unwrap();
    store
        .record_provisioned(
            &ticket,
            festerm_host_setup::lifecycle::Binding {
                host_id: "11111111-1111-4111-8111-111111111111".into(),
                account: "github:42".into(),
                qualified_tunnel: "fixture-cluster/fixture-tunnel".into(),
                cloud_incarnation: "fixture-incarnation".into(),
                host_key_fingerprint: "fixture-pin".into(),
            },
        )
        .unwrap();
    let before = store.snapshot().unwrap();
    let mut work = request(
        &path,
        Operation::Enable,
        Scope::Present(Arc::new(before.clone())),
    );
    work.draft.account = "42".into();
    let result = Native.execute_with(
        work,
        &CancellationToken::new(),
        mpsc::sync_channel(1).0,
        |_, _| -> Result<(), Failure> {
            panic!("active file consent changes cannot acquire a bundle")
        },
        |_, _| panic!("active file consent changes cannot publish a bundle"),
    );
    assert!(matches!(result, Err(Failure::FileAccessReview)));
    assert_eq!(store.snapshot().unwrap(), before);
    assert!(!path.join("signed-release-cache").exists());
    assert!(!Failure::FileAccessReview
        .message()
        .contains(root.path().to_str().unwrap()));
}

#[test]
fn desktop_remote_access_native_file_aware_review_allows_disabled_changes_and_exact_active_reuse() {
    let root = storage::private_test_directory();
    let path = root.path().join("desktop-files");
    let draft = Draft {
        files: FileAccessDraft {
            locations: None,
            start_root: None,
            start_in: String::new(),
            delete: false,
            enabled: true,
            root: root.path().to_path_buf(),
            write: false,
        },
        account: "42".into(),
        ..Draft::default()
    };
    let store = Store::create(&path, Origin::Desktop, draft.settings().unwrap()).unwrap();
    let before = store.snapshot().unwrap();
    let mut work = request(
        &path,
        Operation::Enable,
        Scope::Present(before.clone().into()),
    );
    work.draft = draft.clone();
    work.draft.files.write = true;
    assert!(enable_scope(&work, &CancellationToken::new()).is_ok());
    assert_eq!(
        store.snapshot().unwrap(),
        before,
        "preflight is not consent"
    );
    let ticket = store.request_enable(&before.settings).unwrap();
    store
        .record_provisioned(
            &ticket,
            festerm_host_setup::lifecycle::Binding {
                host_id: "11111111-1111-4111-8111-111111111111".into(),
                account: "github:42".into(),
                qualified_tunnel: "fixture-cluster/fixture-tunnel".into(),
                cloud_incarnation: "fixture-incarnation".into(),
                host_key_fingerprint: "fixture-pin".into(),
            },
        )
        .unwrap();
    let active = store.snapshot().unwrap();
    work.expected = Scope::Present(active.clone().into());
    assert_eq!(
        enable_scope(&work, &CancellationToken::new()),
        Err(Failure::FileAccessReview)
    );
    work.draft = draft;
    assert!(enable_scope(&work, &CancellationToken::new()).is_ok());
    let cancel = CancellationToken::new();
    cancel.cancel();
    assert_eq!(enable_scope(&work, &cancel), Err(Failure::Cancelled));
    assert_eq!(store.snapshot().unwrap(), active);
}

#[test]
fn desktop_remote_access_native_deadline_is_distinct_from_operator_cancel_and_backend_failure() {
    struct Dropped(Arc<std::sync::atomic::AtomicBool>);
    impl Drop for Dropped {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }
    let runtime = runtime().unwrap();
    for operator_cancelled in [false, true] {
        let cancel = CancellationToken::new();
        if operator_cancelled {
            cancel.cancel();
        }
        let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let owned = Dropped(dropped.clone());
        let mut diagnostic = None;
        let result: Result<(), Failure> = run_async_with_deadline(
            &runtime,
            &cancel,
            &mut diagnostic,
            std::time::Duration::ZERO,
            async move {
                let _owned = owned;
                std::future::pending().await
            },
        );
        assert_eq!(
            result,
            Err(if operator_cancelled {
                Failure::Cancelled
            } else {
                Failure::Timeout
            })
        );
        assert!(cancel.is_cancelled());
        assert!(
            dropped.load(Ordering::Acquire),
            "timed-out future must be dropped"
        );
        assert!(
            diagnostic.is_none(),
            "timer cannot invent backend stage metadata"
        );
    }
    for kind in [io::ErrorKind::WouldBlock, io::ErrorKind::Other] {
        let cancel = CancellationToken::new();
        let mut diagnostic = None;
        let result: Result<(), Failure> = run_async_with_deadline(
            &runtime,
            &cancel,
            &mut diagnostic,
            std::time::Duration::ZERO,
            async { Err(io::Error::new(kind, "native_store private-error-canary")) },
        );
        assert_eq!(
            result,
            Err(if kind == io::ErrorKind::WouldBlock {
                Failure::Busy
            } else {
                Failure::NativeVault
            })
        );
        assert!(
            !cancel.is_cancelled(),
            "ready backend failure is not a deadline cancellation"
        );
        assert!(diagnostic.is_none());
    }
}

#[test]
fn desktop_remote_access_native_deadline_survives_successful_enable_revocation_fence() {
    let root = storage::private_test_directory();
    let path = root.path().join("desktop");
    let store =
        Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
    let before = store.snapshot().unwrap();
    let mut work = request(&path, Operation::Enable, Scope::Present(before.into()));
    work.draft.account = "42".into();
    let cancel = CancellationToken::new();
    let report = Native
        .execute_with(
            work,
            &cancel,
            mpsc::sync_channel(1).0,
            |_, _| Ok(()),
            |_, _| {
                cancel.cancel();
                Err(Failure::Timeout)
            },
        )
        .unwrap();
    assert_eq!(report.failure, Some(Failure::Timeout));
    assert!(matches!(report.scope, Scope::Present(ref scope) if scope.phase == Phase::Disabled));
    assert_eq!(store.snapshot().unwrap().phase, Phase::Disabled);
    assert!(report.process.is_none());
}

#[test]
fn desktop_remote_access_native_update_preserves_deadline_and_existing_failure_distinctions() {
    let runtime = runtime().unwrap();
    let cancel = CancellationToken::new();
    let mut diagnostic = None;
    let result: Result<(), Failure> = run_async_with_deadline(
        &runtime,
        &cancel,
        &mut diagnostic,
        std::time::Duration::ZERO,
        std::future::pending(),
    )
    .map_err(update_failure);
    assert_eq!(result, Err(Failure::Timeout));
    assert_eq!(update_failure(Failure::Cancelled), Failure::Cancelled);
    assert_eq!(update_failure(Failure::ScopeChanged), Failure::ScopeChanged);
    assert_eq!(
        update_failure(Failure::NativeVault),
        Failure::UpdateIncomplete
    );
}

#[test]
fn desktop_remote_access_native_deadline_cannot_hide_revocation_fence_failure() {
    let root = storage::private_test_directory();
    let path = root.path().join("desktop");
    let store =
        Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
    let before = store.snapshot().unwrap();
    let mut work = request(&path, Operation::Enable, Scope::Present(before.into()));
    work.draft.account = "42".into();
    let cancel = CancellationToken::new();
    let held = Mutex::new(None);
    let report = Native
        .execute_with(
            work,
            &cancel,
            mpsc::sync_channel(1).0,
            |_, _| Ok(()),
            |_, _| {
                let directory = storage::private_directory(&path, false).unwrap();
                let lease =
                    storage::open_private_file(&directory, Path::new("host-lifecycle.lock"), false)
                        .unwrap();
                fs2::FileExt::try_lock_exclusive(&lease).unwrap();
                *held.lock().unwrap() = Some(lease);
                cancel.cancel();
                Err(Failure::Timeout)
            },
        )
        .unwrap();
    assert_eq!(report.failure, Some(Failure::Busy));
    assert_eq!(report.scope, Scope::Unobserved);
    assert!(report.process.is_none());
    drop(held);
}

#[test]
fn desktop_remote_access_enable_completion_preserves_boundary_failures_and_redacts() {
    for (boundary, observation) in [
        (
            CompletionBoundary::ServiceContext,
            ObservationBoundary::ServiceContext,
        ),
        (
            CompletionBoundary::ServiceStage,
            ObservationBoundary::ServiceStage,
        ),
        (
            CompletionBoundary::ServiceStart,
            ObservationBoundary::ServiceStart,
        ),
        (
            CompletionBoundary::FinalScope,
            ObservationBoundary::FinalScope,
        ),
    ] {
        for (kind, message, expected) in [
            (
                io::ErrorKind::NotFound,
                "PRIVATE-REFERENCE-PATH",
                Failure::PrivateStorage,
            ),
            (
                io::ErrorKind::PermissionDenied,
                "PRIVATE-REFERENCE-PATH",
                Failure::PrivateStorage,
            ),
            (
                io::ErrorKind::WouldBlock,
                "PRIVATE-REFERENCE-PATH",
                Failure::Observation {
                    boundary: observation,
                    kind: io::ErrorKind::WouldBlock,
                },
            ),
            (
                io::ErrorKind::Other,
                "owner.vault_locked_PRIVATE",
                Failure::NativeVault,
            ),
            (
                io::ErrorKind::Other,
                "host.scope_changed_PRIVATE",
                Failure::ScopeChanged,
            ),
        ] {
            let root = storage::private_test_directory();
            let calls = std::cell::Cell::new(0);
            let error = completion_io::<()>(root.path(), 6, boundary, observation, || {
                calls.set(calls.get() + 1);
                Err(io::Error::new(kind, message))
            })
            .unwrap_err();
            assert_eq!(error, expected);
            assert_eq!(calls.get(), 1);
            let log = std::fs::read_to_string(root.path().join("worker.log")).unwrap();
            assert_eq!(log.lines().count(), 2);
            assert!(log.contains(&format!(
                "stage={} outcome=error kind={}",
                boundary.code(),
                completion_kind(kind)
            )));
            assert!(!log.contains("PRIVATE"));
            assert!(!log.contains("run="));
            assert!(!log.contains(&root.path().display().to_string()));
        }
    }
}

#[test]
fn desktop_remote_access_enable_completion_report_and_log_failure_preserve_results() {
    for broken_log in [false, true] {
        let root = storage::private_test_directory();
        if broken_log {
            std::fs::create_dir(root.path().join("worker.log")).unwrap();
        }
        for expected in [
            Failure::PrivateStorage,
            Failure::ScopeChanged,
            Failure::Cancelled,
            Failure::Timeout,
        ] {
            let result = completion_report(root.path(), 6, || Err(expected));
            assert!(matches!(result, Err(actual) if actual == expected));
        }
        let report = completion_report(root.path(), 6, || {
            Ok(Report {
                setup_complete: true,
                failure: Some(Failure::PrivateStorage),
                ..Report::default()
            })
        })
        .unwrap();
        assert!(report.setup_complete);
        assert_eq!(report.failure, Some(Failure::PrivateStorage));
        let value = completion_io(
            root.path(),
            6,
            CompletionBoundary::ServiceStart,
            ObservationBoundary::ServiceStart,
            || Ok(17),
        )
        .unwrap();
        assert_eq!(value, 17);
        let error = completion_io::<()>(
            root.path(),
            6,
            CompletionBoundary::FinalScope,
            ObservationBoundary::FinalScope,
            || Err(io::Error::other("host.scope_changed")),
        )
        .unwrap_err();
        assert_eq!(error, Failure::ScopeChanged);
        if !broken_log {
            let log = std::fs::read_to_string(root.path().join("worker.log")).unwrap();
            assert!(log.contains("stage=report outcome=error kind=none failure=private_storage"));
            assert!(log.contains("stage=service_start outcome=ok kind=none failure=none"));
        }
        assert!(!root.path().join("host-runtime.json").exists());
    }
}

#[test]
fn desktop_remote_access_enable_completion_actual_io_retains_existing_log_bounds() {
    let root = storage::private_test_directory();
    completion_event(
        root.path(),
        6,
        CompletionBoundary::Report,
        CompletionOutcome::Begin,
        None,
    );
    std::fs::write(root.path().join("worker.log"), vec![b'x'; 256 * 1024]).unwrap();
    let path = root.path().join("PRIVATE-credential-reference-canary");
    assert_eq!(
        completion_io(
            root.path(),
            6,
            CompletionBoundary::ServiceStage,
            ObservationBoundary::ServiceStage,
            || std::fs::read(&path)
        )
        .unwrap_err(),
        Failure::PrivateStorage
    );
    let log = std::fs::read_to_string(root.path().join("worker.log")).unwrap();
    assert_eq!(
        std::fs::metadata(root.path().join("worker.log.1"))
            .unwrap()
            .len(),
        256 * 1024
    );
    assert!(log.lines().all(|line| line.len() < 1024));
    assert!(log.contains("kind=missing failure=private_storage"));
    assert!(!log.contains("PRIVATE"));
    assert!(log
        .lines()
        .all(|line| line.contains(&format!("pid={} ", std::process::id()))));
}

#[test]
fn desktop_remote_access_enable_completion_reason_allowlist_and_numeric_os_are_bounded() {
    for (message, expected) in [
        (
            "host.service_native_operation_failed",
            "native_operation_failed",
        ),
        ("host.service_native_timeout", "native_timeout"),
        (
            "host.service_start_not_observed_running",
            "start_not_observed_running",
        ),
        ("host.service_executable_changed", "executable_changed"),
        (
            "host.service_authenticated_bundle_changed",
            "authenticated_bundle_changed",
        ),
        ("host.staged_artifact_mismatch", "staged_artifact_mismatch"),
        (
            "host.service_explicit_replacement_required",
            "settings_pending",
        ),
        (
            "host.service_native_operation_failed PRIVATE-CREDENTIAL",
            "unknown",
        ),
    ] {
        let root = storage::private_test_directory();
        let expected_failure = failure(io::Error::other(message));
        assert_eq!(
            completion_io::<()>(
                root.path(),
                6,
                CompletionBoundary::ServiceStart,
                ObservationBoundary::ServiceStart,
                || Err(io::Error::other(message))
            )
            .unwrap_err(),
            expected_failure
        );
        let log = std::fs::read_to_string(root.path().join("worker.log")).unwrap();
        assert!(log.contains(&format!("os=none reason={expected}")));
        assert!(!log.contains("PRIVATE"));
        assert!(!log.contains("host.service_"));
    }
    let root = storage::private_test_directory();
    let original = io::Error::from_raw_os_error(13);
    let expected = observation_failure(
        io::Error::from_raw_os_error(13),
        ObservationBoundary::ServiceStart,
    );
    assert_eq!(
        completion_io::<()>(
            root.path(),
            6,
            CompletionBoundary::ServiceStart,
            ObservationBoundary::ServiceStart,
            || Err(original)
        )
        .unwrap_err(),
        expected
    );
    let log = std::fs::read_to_string(root.path().join("worker.log")).unwrap();
    assert!(log.contains("os=13 reason=unknown"));
}

#[test]
fn desktop_remote_access_settings_mismatch_has_exact_actionable_recovery() {
    let reason = "host.service_explicit_replacement_required";
    let error = failure(io::Error::other(reason));
    assert_eq!(error, Failure::SettingsPending);
    assert_eq!(completion_failure_code(error), "settings_pending");
    assert!(error.notice().contains("apply settings again"));
    assert!(error.message().contains("persistent shells are retained"));
    for unknown in [
        io::Error::other(format!("{reason} PRIVATE")),
        io::Error::new(io::ErrorKind::PermissionDenied, reason),
        io::Error::other(io::Error::other(reason)),
    ] {
        assert_eq!(failure(unknown), Failure::PrivateStorage);
    }
    assert_eq!(
        failure(io::Error::new(io::ErrorKind::WouldBlock, reason)),
        Failure::Busy
    );
}

#[test]
fn desktop_remote_access_native_timeout_classification_is_exact_and_preserves_contention() {
    let reason = "host.service_native_timeout";
    assert_eq!(failure(io::Error::other(reason)), Failure::NativeTimeout);
    assert_eq!(
        failure(io::Error::new(io::ErrorKind::WouldBlock, reason)),
        Failure::Busy
    );
    for kind in [io::ErrorKind::TimedOut, io::ErrorKind::PermissionDenied] {
        assert_eq!(
            failure(io::Error::new(kind, reason)),
            Failure::PrivateStorage
        );
    }
    for detail in [
        "prefix host.service_native_timeout",
        "host.service_native_timeout PRIVATE-DETAIL",
        "host.service_native_timeout\n",
    ] {
        let classified = failure(io::Error::other(detail));
        assert_eq!(classified, Failure::PrivateStorage);
        assert!(!classified.message().contains(detail));
    }
    // Display alone must not promote an unknown wrapped error into the known
    // native service result. Do not inspect or expose its source chain.
    assert_eq!(
        failure(io::Error::other(io::Error::other(reason))),
        Failure::PrivateStorage
    );
}

#[test]
fn desktop_remote_access_native_timeout_completion_keeps_primary_result_and_recovery() {
    let root = storage::private_test_directory();
    let error = completion_io::<()>(
        root.path(),
        7,
        CompletionBoundary::ServiceStart,
        ObservationBoundary::ServiceStart,
        || Err(io::Error::other("host.service_native_timeout")),
    )
    .unwrap_err();
    assert_eq!(error, Failure::NativeTimeout);
    assert_eq!(update_failure(error), error);
    for primary in [
        Failure::NativeTimeout,
        Failure::Cancelled,
        Failure::ScopeChanged,
    ] {
        assert!(
            matches!(completion_report(root.path(), 7, || Err(primary)), Err(actual) if actual == primary)
        );
    }
    assert_eq!(completion_failure_code(error), "native_timeout");
    let log = std::fs::read_to_string(root.path().join("worker.log")).unwrap();
    assert!(log.contains("reason=native_timeout"));
    assert!(log.contains("failure=native_timeout"));
    assert!(!error.message().contains("five-minute"));
    assert!(!error.message().contains("cancellation was requested"));
    assert!(error
        .message()
        .contains("may not have run or may have completed"));
    assert!(error.message().contains("Nothing is retried automatically"));
    assert!(Failure::Timeout.message().contains("five-minute"));
}

#[test]
fn mac_host_helper_capability_refusal_has_exact_update_guidance() {
    let observed = failure(std::io::Error::other(
        "host.mac_host_access_helper_required",
    ));
    assert_eq!(observed, Failure::MacHostHelperUnsupported);
    assert!(observed.notice().contains("Update"));
    assert!(observed.message().contains("matching signed"));
    for error in [
        std::io::Error::other("prefix host.mac_host_access_helper_required"),
        std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "host.mac_host_access_helper_required",
        ),
        std::io::Error::other(std::io::Error::other(
            "host.mac_host_access_helper_required",
        )),
    ] {
        assert_ne!(failure(error), Failure::MacHostHelperUnsupported);
    }
}

#[test]
fn mac_host_identity_refusal_has_exact_signing_guidance() {
    let observed = failure(std::io::Error::other("host.mac_host_identity_incompatible"));
    assert_eq!(observed, Failure::MacHostIdentityUnsupported);
    assert!(observed.message().contains("same developer team"));
    assert!(observed.message().contains("No account sign-in"));
    assert_ne!(
        failure(std::io::Error::other(
            "prefix host.mac_host_identity_incompatible"
        )),
        observed
    );
    assert_ne!(
        failure(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "host.mac_host_identity_incompatible"
        )),
        observed
    );
}

#[test]
fn desktop_remote_access_disable_error_observer_preserves_owned_result_and_log_failure() {
    struct Success(std::sync::Arc<()>);
    let access_denied = if cfg!(windows) { 5 } else { 13 };
    for broken_log in [false, true] {
        let root = storage::private_test_directory();
        if broken_log {
            std::fs::create_dir(root.path().join("worker.log")).unwrap();
        }
        let identity = std::sync::Arc::new(());
        let calls = std::cell::Cell::new(0);
        let result = disable_completion_result(root.path(), {
            calls.set(calls.get() + 1);
            Ok(Success(identity.clone()))
        })
        .unwrap();
        assert!(std::sync::Arc::ptr_eq(&identity, &result.0));
        assert_eq!(calls.get(), 1);
        let error = disable_completion_result::<()>(
            root.path(),
            Err(io::Error::from_raw_os_error(access_denied)),
        )
        .unwrap_err();
        assert_eq!(error.raw_os_error(), Some(access_denied));
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(
            failure(error),
            failure(io::Error::from_raw_os_error(access_denied))
        );
        if !broken_log {
            let log = std::fs::read_to_string(root.path().join("worker.log")).unwrap();
            assert_eq!(log.lines().count(), 1);
            assert!(log.contains(&format!(
                "host.disable_completion outcome=error kind=permission_denied os={access_denied} reason=unknown"
            )));
        }
        assert!(!root.path().join("host-runtime.json").exists());
    }
}

#[test]
fn desktop_remote_access_disable_error_observer_redacts_and_preserves_inner_error() {
    #[derive(Debug)]
    struct PrivateError(std::sync::Arc<()>);
    impl std::fmt::Display for PrivateError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("host.service_invalid_observation PRIVATE-token /private/account-reference")
        }
    }
    impl std::error::Error for PrivateError {}
    let root = storage::private_test_directory();
    let identity = std::sync::Arc::new(());
    let error = disable_completion_result::<()>(
        root.path(),
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            PrivateError(identity.clone()),
        )),
    )
    .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert!(std::sync::Arc::ptr_eq(
        &identity,
        &error
            .get_ref()
            .unwrap()
            .downcast_ref::<PrivateError>()
            .unwrap()
            .0
    ));
    let log = std::fs::read_to_string(root.path().join("worker.log")).unwrap();
    assert!(log.contains("kind=invalid_data os=none reason=unknown"));
    assert!(!log.contains("PRIVATE"));
    assert!(!log.contains("/private"));
    assert!(!log.contains("host.service_invalid_observation"));
    assert!(!log.contains("epoch="));
    assert!(!log.contains("run="));
}

#[test]
fn desktop_remote_access_disable_error_observer_localizes_known_failure_without_remapping() {
    for (kind, message, expected_reason) in [
        (
            io::ErrorKind::WouldBlock,
            "host.installation_busy",
            "installation_busy",
        ),
        (
            io::ErrorKind::Other,
            "host.service_foreign_native_definition",
            "foreign_native_definition",
        ),
        (
            io::ErrorKind::Other,
            "host.service_invalid_receipt",
            "invalid_receipt",
        ),
        (
            io::ErrorKind::WouldBlock,
            "host.runtime_stop_pending",
            "runtime_stop_pending",
        ),
        (
            io::ErrorKind::Other,
            "host.service_native_operation_failed",
            "native_operation_failed",
        ),
    ] {
        let root = storage::private_test_directory();
        let expected = failure(io::Error::new(kind, message));
        let error =
            disable_completion_result::<()>(root.path(), Err(io::Error::new(kind, message)))
                .unwrap_err();
        assert_eq!(error.to_string(), message);
        assert_eq!(failure(error), expected);
        let log = std::fs::read_to_string(root.path().join("worker.log")).unwrap();
        assert!(log.contains(&format!("os=none reason={expected_reason}")));
        assert!(!log.contains("host.service_"));
        assert!(!log.contains("host.runtime_"));
    }
}

#[test]
fn desktop_remote_access_final_scope_waits_for_real_contention_and_full_snapshot() {
    for case in ["released", "changed"] {
        let root = storage::private_test_directory();
        let state = root.path().join("state");
        let store = Store::create(
            &state,
            Origin::Desktop,
            Draft::default().settings().unwrap(),
        )
        .unwrap();
        let expected = store.snapshot().unwrap();
        let directory = storage::private_directory(&state, false).unwrap();
        let held = storage::open_private_file(&directory, Path::new("host-lifecycle.lock"), false)
            .unwrap();
        fs2::FileExt::try_lock_exclusive(&held).unwrap();
        let held = std::cell::RefCell::new(Some(held));
        let reads = std::cell::Cell::new(0);
        let busy_seen = std::cell::Cell::new(false);
        let start = std::time::Instant::now();
        let result = final_enable_scope_with_clock(
            &state,
            &expected,
            &CancellationToken::new(),
            start + std::time::Duration::from_secs(1),
            || {
                reads.set(reads.get() + 1);
                let result = store.snapshot();
                if result
                    .as_ref()
                    .is_err_and(|error| error.kind() == io::ErrorKind::WouldBlock)
                {
                    assert_eq!(reads.get(), 1);
                    busy_seen.set(true);
                    drop(held.borrow_mut().take());
                    if case == "changed" {
                        let mut changed = expected.clone();
                        changed.settings.friendly_name = "Different consent at same epoch".into();
                        storage::replace_private(
                            &directory,
                            Path::new("host-lifecycle.json"),
                            &serde_json::to_vec(&changed).unwrap(),
                        )
                        .unwrap();
                    }
                }
                result
            },
            || start,
        );
        assert!(
            busy_seen.get(),
            "real first read must contend before release"
        );
        assert_eq!(
            reads.get(),
            2,
            "one actual Busy, then one freshly acquired read"
        );
        if case == "released" {
            assert_eq!(result, Ok(()));
        } else {
            assert_eq!(result, Err(Failure::ScopeChanged));
        }
    }
}

#[test]
fn desktop_remote_access_final_scope_logical_expiry_never_reacquires_released_lock() {
    let root = storage::private_test_directory();
    let state = root.path().join("state");
    let store = Store::create(
        &state,
        Origin::Desktop,
        Draft::default().settings().unwrap(),
    )
    .unwrap();
    let expected = store.snapshot().unwrap();
    let directory = storage::private_directory(&state, false).unwrap();
    let held =
        storage::open_private_file(&directory, Path::new("host-lifecycle.lock"), false).unwrap();
    fs2::FileExt::try_lock_exclusive(&held).unwrap();
    let held = std::cell::RefCell::new(Some(held));
    let start = std::time::Instant::now();
    let until = start + std::time::Duration::from_secs(1);
    let now = std::cell::Cell::new(start);
    let reads = std::cell::Cell::new(0);
    let result = final_enable_scope_with_clock(
        &state,
        &expected,
        &CancellationToken::new(),
        until,
        || {
            reads.set(reads.get() + 1);
            let result = store.snapshot();
            assert!(result
                .as_ref()
                .is_err_and(|error| error.kind() == io::ErrorKind::WouldBlock));
            drop(held.borrow_mut().take());
            now.set(until);
            result
        },
        || now.get(),
    );
    assert_eq!(
        reads.get(),
        1,
        "expiry forbids another read even after lock release"
    );
    assert_eq!(
        result,
        Err(Failure::Observation {
            boundary: ObservationBoundary::FinalScope,
            kind: io::ErrorKind::WouldBlock,
        })
    );
    assert_eq!(store.snapshot().unwrap(), expected);
}

#[test]
fn desktop_remote_access_final_scope_bounds_busy_cancel_and_fatal_reads() {
    for case in [
        "expired",
        "cancel_before",
        "cancel_after",
        "fatal",
        "read_exhausts",
    ] {
        let root = storage::private_test_directory();
        let state = root.path().join("state");
        let store = Store::create(
            &state,
            Origin::Desktop,
            Draft::default().settings().unwrap(),
        )
        .unwrap();
        let expected = store.snapshot().unwrap();
        let directory = storage::private_directory(&state, false).unwrap();
        let held = storage::open_private_file(&directory, Path::new("host-lifecycle.lock"), false)
            .unwrap();
        fs2::FileExt::try_lock_exclusive(&held).unwrap();
        let cancel = CancellationToken::new();
        if case == "cancel_before" {
            cancel.cancel();
        }
        let reads = std::cell::Cell::new(0);
        let until = std::time::Instant::now()
            + if case == "expired" {
                std::time::Duration::ZERO
            } else if case == "read_exhausts" {
                std::time::Duration::from_millis(5)
            } else {
                std::time::Duration::from_secs(1)
            };
        let result = final_enable_scope(&state, &expected, &cancel, until, || {
            reads.set(reads.get() + 1);
            assert_eq!(
                reads.get(),
                1,
                "refusal cannot reacquire or renew a deadline"
            );
            if case == "fatal" {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "PRIVATE"));
            }
            let result = store.snapshot();
            assert!(result
                .as_ref()
                .is_err_and(|e| e.kind() == io::ErrorKind::WouldBlock));
            if case == "cancel_after" {
                cancel.cancel();
            }
            if case == "read_exhausts" {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            result
        });
        assert_eq!(reads.get(), usize::from(case != "cancel_before"));
        assert_eq!(
            result,
            Err(match case {
                "cancel_before" | "cancel_after" => Failure::Cancelled,
                "fatal" => Failure::PrivateStorage,
                _ => Failure::Observation {
                    boundary: ObservationBoundary::FinalScope,
                    kind: io::ErrorKind::WouldBlock
                },
            })
        );
        drop(held);
        assert_eq!(store.snapshot().unwrap(), expected);
    }
}

// The production Start completion helper observes a real runtime record. Only
// its ancillary history read contends after the one simulated Start effect.
#[test]
fn desktop_remote_access_start_post_effect_history_contention_resolves_without_replay() {
    use std::cell::Cell;
    let root = storage::private_test_directory();
    let path = root.path().join("desktop");
    let store =
        Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
    let ticket = store
        .request_enable(&Draft::default().settings().unwrap())
        .unwrap();
    store
        .record_provisioned(
            &ticket,
            festerm_host_setup::lifecycle::Binding {
                host_id: "11111111-1111-4111-8111-111111111111".into(),
                account: "github:42".into(),
                qualified_tunnel: "synthetic-cluster/synthetic-tunnel".into(),
                cloud_incarnation: "synthetic-incarnation".into(),
                host_key_fingerprint: "synthetic-public-pin".into(),
            },
        )
        .unwrap();
    let expected = store.snapshot().unwrap();
    let work = request(
        &path,
        Operation::Start,
        Scope::Present(expected.clone().into()),
    );
    let directory = storage::private_directory(&path, false).unwrap();
    let lifecycle_before = std::fs::read(path.join("host-lifecycle.json")).unwrap();
    let starts = Cell::new(0);
    let history_reads = Cell::new(0);
    let original_until = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let result = complete_operation_report(&store, &work, &CancellationToken::new(), || {
        starts.set(starts.get() + 1);
        let bytes = serde_json::to_vec(&serde_json::json!({
            "version":1,"installation":expected.installation,"epoch":expected.epoch,
            "run_id":"11111111-1111-4111-8111-111111111111","state":"listening","failure":null
        }))
        .unwrap();
        storage::replace_private(&directory, Path::new("host-runtime.json"), &bytes).unwrap();
        let runtime_before = std::fs::read(path.join("host-runtime.json")).unwrap();
        let mut result = start_completion_report_with(
            &expected,
            &CancellationToken::new(),
            original_until,
            || {
                report_with_run_history(Some(&store), &path, |store| {
                    assert_eq!(starts.get(), 1, "contention only AFTER the Start effect");
                    history_reads.set(history_reads.get() + 1);
                    if history_reads.get() > 1 {
                        return controller::last_run(store);
                    }
                    let lease = storage::open_private_file(
                        &directory,
                        Path::new("host-lifecycle.lock"),
                        false,
                    )?;
                    fs2::FileExt::try_lock_exclusive(&lease)?;
                    let busy = controller::last_run(store);
                    assert!(busy
                        .as_ref()
                        .is_err_and(|e| e.kind() == io::ErrorKind::WouldBlock));
                    drop(lease);
                    busy
                })
            },
            || store.snapshot(),
            std::time::Instant::now,
            std::thread::sleep,
        )?;
        assert_eq!(
            std::fs::read(path.join("host-runtime.json")).unwrap(),
            runtime_before
        );
        // Same callback shape as the production Start route.
        assert_eq!(result.scope, work.expected);
        result.process = Some("Running".into());
        Ok(result)
    })
    .unwrap();
    assert_eq!(starts.get(), 1);
    assert_eq!(result.process.as_deref(), Some("Running"));
    assert!(result.failure.is_none());
    assert_eq!(result.last_run, Some(controller::RunState::Listening));
    assert_eq!(result.scope, work.expected);
    assert_eq!(starts.get(), 1, "fresh observation never replays Start");
    assert_eq!(history_reads.get(), 2);
    assert_eq!(
        std::fs::read(path.join("host-lifecycle.json")).unwrap(),
        lifecycle_before
    );
}

#[test]
fn desktop_remote_access_start_completion_retains_absolute_bound_and_strict_failures() {
    use std::{cell::Cell, time::Duration};
    for case in [
        "busy",
        "expired",
        "late_success",
        "late_busy",
        "cancel_before",
        "cancel_read",
        "cancel_wait",
        "scope_before",
        "scope_after",
        "scope_report",
        "scope_busy",
        "other_history",
        "other_boundary",
        "fatal",
        "late_before",
        "late_after",
    ] {
        let root = storage::private_test_directory();
        let store = Store::create(
            &root.path().join("desktop"),
            Origin::Desktop,
            Draft::default().settings().unwrap(),
        )
        .unwrap();
        let expected = store.snapshot().unwrap();
        let mut changed = expected.clone();
        changed.settings.friendly_name = "Changed at same epoch".into();
        let start = std::time::Instant::now();
        let until = start + Duration::from_millis(60);
        let now = Cell::new(if case == "expired" { until } else { start });
        let reads = Cell::new(0);
        let scopes = Cell::new(0);
        let waits = Cell::new(0);
        let starts = Cell::new(0);
        let cancel = CancellationToken::new();
        // A successful native Start invokes this production completion helper
        // once. Its read-only retry seam receives no Start/mutation callback.
        let complete_once = || {
            starts.set(starts.get() + 1);
            if case == "cancel_before" {
                cancel.cancel();
            }
            start_completion_report_with(
                &expected,
                &cancel,
                until,
                || {
                    reads.set(reads.get() + 1);
                    if case == "cancel_read" {
                        cancel.cancel();
                    }
                    if matches!(case, "late_success" | "late_busy") {
                        now.set(until);
                    }
                    if case == "fatal" {
                        return Err(Failure::PrivateStorage);
                    }
                    Ok(Report {
                        scope: Scope::Present(if case == "scope_report" {
                            changed.clone().into()
                        } else {
                            expected.clone().into()
                        }),
                        last_run: Some(controller::RunState::Listening),
                        failure: match case {
                            "late_success" => None,
                            "other_history" => Some(Failure::Observation {
                                boundary: ObservationBoundary::RunHistory,
                                kind: io::ErrorKind::PermissionDenied,
                            }),
                            "other_boundary" => Some(Failure::Observation {
                                boundary: ObservationBoundary::Scope,
                                kind: io::ErrorKind::WouldBlock,
                            }),
                            _ => Some(Failure::Observation {
                                boundary: ObservationBoundary::RunHistory,
                                kind: io::ErrorKind::WouldBlock,
                            }),
                        },
                        ..Report::default()
                    })
                },
                || {
                    scopes.set(scopes.get() + 1);
                    if case == "scope_busy" {
                        return Err(io::Error::from(io::ErrorKind::WouldBlock));
                    }
                    if case == "late_before" || case == "late_after" && scopes.get() == 2 {
                        now.set(until);
                    }
                    Ok(
                        if case == "scope_before" || case == "scope_after" && scopes.get() == 2 {
                            changed.clone()
                        } else {
                            expected.clone()
                        },
                    )
                },
                || now.get(),
                |duration| {
                    waits.set(waits.get() + 1);
                    assert!(!duration.is_zero() && duration <= Duration::from_millis(25));
                    assert!(now.get() + duration <= until, "original cap never renews");
                    now.set(now.get() + duration);
                    if case == "cancel_wait" {
                        cancel.cancel();
                    }
                },
            )
        };
        let result = complete_once();
        assert_eq!(starts.get(), 1, "{case}: no effect replay");
        let expected_failure = match case {
            "busy" | "other_history" | "other_boundary" => {
                let report = result.unwrap();
                assert_eq!(report.scope, Scope::Present(expected.clone().into()));
                report.failure
            }
            _ => Some(result.err().unwrap()),
        };
        assert_eq!(
            expected_failure,
            Some(match case {
                "cancel_before" | "cancel_read" | "cancel_wait" => Failure::Cancelled,
                "scope_before" | "scope_after" | "scope_report" => Failure::ScopeChanged,
                "fatal" => Failure::PrivateStorage,
                "scope_busy" => Failure::Observation {
                    boundary: ObservationBoundary::FinalScope,
                    kind: io::ErrorKind::WouldBlock,
                },
                "busy" => Failure::Observation {
                    boundary: ObservationBoundary::RunHistory,
                    kind: io::ErrorKind::WouldBlock,
                },
                "other_history" => Failure::Observation {
                    boundary: ObservationBoundary::RunHistory,
                    kind: io::ErrorKind::PermissionDenied,
                },
                "other_boundary" => Failure::Observation {
                    boundary: ObservationBoundary::Scope,
                    kind: io::ErrorKind::WouldBlock,
                },
                _ => Failure::NativeTimeout,
            }),
            "{case}"
        );
        assert_eq!(
            reads.get(),
            match case {
                "busy" => 3,
                "expired" | "cancel_before" | "scope_before" | "scope_busy" | "late_before" => 0,
                _ => 1,
            },
            "{case}: no non-history retry"
        );
        assert_eq!(
            waits.get(),
            if case == "busy" {
                3
            } else {
                usize::from(case == "cancel_wait")
            }
        );
        assert_eq!(store.snapshot().unwrap(), expected, "{case}: no mutation");
    }
}

#[test]
fn desktop_remote_access_enable_start_scope_requires_successful_exact_native_completion() {
    use festerm_host_setup::services::ProcessState;
    let root = storage::private_test_directory();
    let store = Store::create(
        &root.path().join("desktop"),
        Origin::Desktop,
        Draft::default().settings().unwrap(),
    )
    .unwrap();
    let mut snapshot = store.snapshot().unwrap();
    snapshot.phase = Phase::Provisioned;
    for case in [
        "running",
        "transitioning",
        "failed",
        "stopped",
        "absent",
        "cancel",
        "scope",
        "disabled",
        "owner_only",
        "failure",
        "incomplete",
    ] {
        let mut expected = snapshot.clone();
        if case == "disabled" {
            expected.phase = Phase::Disabled;
        }
        if case == "owner_only" {
            expected.settings.ordinary_access = OrdinaryAccess::OwnerOnly;
        }
        let expected = Arc::new(expected);
        let mut report = Report {
            setup_complete: case != "incomplete",
            scope: Scope::Present(expected.clone()),
            process: Some("untrusted display metadata".into()),
            ..Report::default()
        };
        if case == "scope" {
            let Scope::Present(scope) = &mut report.scope else {
                unreachable!()
            };
            Arc::make_mut(scope).settings.friendly_name = "changed without epoch change".into();
        }
        if case == "failure" {
            report.failure = Some(Failure::OwnerApproval);
        }
        let cancel = CancellationToken::new();
        if case == "cancel" {
            cancel.cancel();
        }
        let process = match case {
            "transitioning" => ProcessState::Transitioning,
            "failed" => ProcessState::Failed,
            "stopped" => ProcessState::Stopped,
            "absent" => ProcessState::Absent,
            _ => ProcessState::Running,
        };
        assert_eq!(
            enable_start_scope(&report, &expected, process, &cancel),
            matches!(case, "running" | "transitioning").then_some(expected),
            "{case}"
        );
        assert!(
            report.last_run.is_none(),
            "native completion is not Listening"
        );
    }
}

#[test]
fn desktop_remote_access_enable_completion_reads_history_after_operation_once() {
    use std::cell::Cell;
    let root = storage::private_test_directory();
    let path = root.path().join("desktop");
    let store =
        Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
    let ticket = store
        .request_enable(&Draft::default().settings().unwrap())
        .unwrap();
    store
        .record_provisioned(
            &ticket,
            festerm_host_setup::lifecycle::Binding {
                host_id: "11111111-1111-4111-8111-111111111111".into(),
                account: "github:42".into(),
                qualified_tunnel: "synthetic-cluster/synthetic-tunnel".into(),
                cloud_incarnation: "synthetic-incarnation".into(),
                host_key_fingerprint: "synthetic-public-pin".into(),
            },
        )
        .unwrap();
    let snapshot = store.snapshot().unwrap();
    let request = request(
        &path,
        Operation::Enable,
        Scope::Present(snapshot.clone().into()),
    );
    let calls = Cell::new(0);
    let result = complete_operation_report(&store, &request, &CancellationToken::new(), || {
        calls.set(calls.get() + 1);
        let mut before = report(Some(&store), &path)?;
        assert!(before.last_run.is_none());
        // The operation owns the real installation lease while publishing its
        // runtime journal. The completion read must occur after this drops.
        let directory = storage::private_directory(&path, false).unwrap();
        let lease = storage::open_private_file(&directory, Path::new("host-lifecycle.lock"), false)
            .unwrap();
        fs2::FileExt::try_lock_exclusive(&lease).unwrap();
        let bytes = serde_json::to_vec(&serde_json::json!({
            "version":1,"installation":snapshot.installation,"epoch":snapshot.epoch,
            "run_id":"11111111-1111-4111-8111-111111111111","state":"listening","failure":null
        }))
        .unwrap();
        storage::replace_private(&directory, Path::new("host-runtime.json"), &bytes).unwrap();
        before.process = Some("Running".into());
        before.setup_complete = true;
        Ok(before)
    })
    .unwrap();
    assert_eq!(calls.get(), 1);
    assert_eq!(result.last_run, Some(controller::RunState::Listening));
    assert_eq!(result.process.as_deref(), Some("Running"));
    assert!(result.setup_complete && result.failure.is_none());
    assert_eq!(result.scope, Scope::Present(snapshot.into()));
}

#[test]
fn desktop_remote_access_enable_completion_history_enrichment_preserves_committed_result() {
    use std::cell::{Cell, RefCell};
    for case in [
        "busy", "cancel", "scope", "old", "future", "foreign", "warning", "refresh", "error",
    ] {
        let root = storage::private_test_directory();
        let path = root.path().join("desktop");
        let store =
            Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
        let ticket = store
            .request_enable(&Draft::default().settings().unwrap())
            .unwrap();
        store
            .record_provisioned(
                &ticket,
                festerm_host_setup::lifecycle::Binding {
                    host_id: "11111111-1111-4111-8111-111111111111".into(),
                    account: "github:42".into(),
                    qualified_tunnel: "synthetic-cluster/synthetic-tunnel".into(),
                    cloud_incarnation: "synthetic-incarnation".into(),
                    host_key_fingerprint: "synthetic-public-pin".into(),
                },
            )
            .unwrap();
        let snapshot = store.snapshot().unwrap();
        let operation = if case == "refresh" {
            Operation::Refresh
        } else {
            Operation::Enable
        };
        let request = request(&path, operation, Scope::Present(snapshot.clone().into()));
        let cancel = CancellationToken::new();
        let held = RefCell::new(None);
        let calls = Cell::new(0);
        let result = complete_operation_report(&store, &request, &cancel, || {
            calls.set(calls.get() + 1);
            if case == "error" {
                return Err(Failure::PrivateStorage);
            }
            let mut before = report(Some(&store), &path)?;
            before.process = Some("Running".into());
            before.setup_complete = true;
            if operation == Operation::Enable && case != "warning" {
                before.enable_start_scope = Some(Arc::new(snapshot.clone()));
            }
            if case == "warning" {
                before.failure = Some(Failure::OwnerApproval);
            }
            let directory = storage::private_directory(&path, false).unwrap();
            let epoch = if case == "old" {
                snapshot.epoch - 1
            } else if case == "future" {
                snapshot.epoch + 1
            } else {
                snapshot.epoch
            };
            let installation = if case == "foreign" {
                "22222222-2222-4222-8222-222222222222"
            } else {
                &snapshot.installation
            };
            let bytes = serde_json::to_vec(&serde_json::json!({
                "version":1,"installation":installation,"epoch":epoch,
                "run_id":"11111111-1111-4111-8111-111111111111","state":"listening","failure":null
            }))
            .unwrap();
            storage::replace_private(&directory, Path::new("host-runtime.json"), &bytes).unwrap();
            if case == "busy" {
                let lease =
                    storage::open_private_file(&directory, Path::new("host-lifecycle.lock"), false)
                        .unwrap();
                fs2::FileExt::try_lock_exclusive(&lease).unwrap();
                *held.borrow_mut() = Some(lease);
            }
            if case == "cancel" {
                cancel.cancel();
            }
            if case == "scope" {
                store.revoke().unwrap();
            }
            Ok(before)
        });
        assert_eq!(calls.get(), 1, "{case}");
        if case == "error" {
            assert!(matches!(result, Err(Failure::PrivateStorage)));
            continue;
        }
        let result = result.unwrap();
        assert_eq!(
            result.enable_start_scope.is_some(),
            !matches!(case, "scope" | "warning" | "refresh"),
            "{case}: unavailable/stale history retains completion; positive scope drift does not"
        );
        assert_eq!(result.process.as_deref(), Some("Running"), "{case}");
        assert!(result.setup_complete, "{case}");
        assert_eq!(result.scope, Scope::Present(snapshot.into()), "{case}");
        assert!(result.last_run.is_none(), "{case}");
        assert_eq!(
            result.failure,
            if case == "warning" {
                Some(Failure::OwnerApproval)
            } else {
                None
            },
            "{case}"
        );
    }
}

#[cfg(unix)]
#[test]
fn desktop_remote_access_native_bound_enable_discard_needs_no_new_helper_or_cloud_auth() {
    use festerm_tunnel_bridge::host_identity::HostIdentity;
    use festerm_tunnel_client::host::{
        CreateAccess, CreateProtocol, Receipt, Resource, HOST_LABEL, HOST_PORT,
    };
    use std::os::unix::fs::MetadataExt;
    let root = storage::private_test_directory();
    let path = root.path().join("desktop");
    let store =
        Store::create(&path, Origin::Desktop, Draft::default().settings().unwrap()).unwrap();
    let directory = storage::private_directory(&path, false).unwrap();
    let identity =
        HostIdentity::load_or_create_from_private_directory(&directory, Path::new("host-identity"))
            .unwrap();
    let resource = Resource {
        tunnel_id: "festerm-local-fixture".into(),
        cluster: "fixture-cluster".into(),
        account_id: 42,
        ownership_label: "festerm-owned-0123456789abcdef0123456789abcdef".into(),
        labels: vec![
            HOST_LABEL.into(),
            "festerm-owned-0123456789abcdef0123456789abcdef".into(),
        ],
        port: HOST_PORT,
        create_protocol: CreateProtocol::Auto,
        create_access: CreateAccess::OwnerDefault,
    };
    resource.validate().unwrap();
    let receipt = Receipt {
        resource: resource.clone(),
        created: "2026-11-09T00:00:00Z".into(),
    };
    let binding = festerm_host_setup::lifecycle::Binding {
        host_id: identity.host_id(),
        account: "github:42".into(),
        qualified_tunnel: resource.qualified_id(),
        cloud_incarnation: receipt.created.clone(),
        host_key_fingerprint: identity.fingerprint().unwrap(),
    };
    let first = store
        .request_enable(&store.snapshot().unwrap().settings)
        .unwrap();
    store.record_provisioned(&first, binding.clone()).unwrap();
    store.revoke().unwrap();
    store
        .confirm_stopped(store.snapshot().unwrap().epoch, &binding)
        .unwrap();
    let next = store
        .request_enable(&store.snapshot().unwrap().settings)
        .unwrap();
    store.revoke().unwrap();
    let expected = store.snapshot().unwrap();
    let cloud = serde_json::to_vec(&serde_json::json!({"version":1,"installation":expected.installation,"origin":"desktop",
        "os_user":format!("uid:{}", std::fs::metadata(&path).unwrap().uid()),"ticket":next,"account_id":42,
        "credential":festerm_secret_store::SecretReference::generate().to_persisted_string(),"authenticated":true,
        "host_id":identity.host_id(),"fingerprint":identity.fingerprint().unwrap(),"resource":resource,
        "creation_name":"retained original","submitted":true,"receipt":receipt})).unwrap();
    storage::replace_private(&directory, Path::new("host-cloud.json"), &cloud).unwrap();
    storage::open_private_file(&directory, Path::new("host-cloud.lock"), true).unwrap();
    let _proof = CloudHostAdapter::new(&store)
        .review_bound_enable_discard(&expected)
        .unwrap();
    let observed = report(Some(&store), &path).unwrap();
    let mut work = request(
        &path,
        Operation::DiscardBoundEnable,
        Scope::Present(expected.clone().into()),
    );
    work.bound_enable_discard = observed.bound_enable_discard;
    work.draft.manual_bundle = true;
    work.draft.archive = "must-not-be-opened".into();
    let result = Native
        .execute_with(
            work,
            &CancellationToken::new(),
            mpsc::sync_channel(1).0,
            |_, _| -> Result<(), Failure> { panic!("local discard must not acquire a new helper") },
            |_, _| panic!("local discard must not publish a helper"),
        )
        .unwrap();
    assert!(
        result.failure.is_none(),
        "native discard failed: {:?}",
        result.failure
    );
    let Scope::Present(stopped) = result.scope else {
        panic!("missing local result")
    };
    assert_eq!(stopped.phase, Phase::StopRequested);
    assert_eq!(stopped.epoch, expected.epoch);
    assert_eq!(stopped.binding, expected.binding);
    assert_eq!(stopped.settings, expected.settings);
    assert!(stopped.pending_ticket().is_none());
    assert_eq!(
        storage::read_private(&directory, Path::new("host-cloud.json"), 16 * 1024)
            .unwrap()
            .as_slice(),
        cloud
    );
    for unchanged in [
        "native-service.json",
        "owner-enrollment.json",
        "signed-release-cache",
        "daemon",
    ] {
        assert!(
            !path.join(unchanged).exists(),
            "must not create {unchanged}"
        );
    }
}

#[test]
fn desktop_files_start_directory_worker_refuses_before_acquisition_or_state_effects() {
    for start in ["missing", "~/C:/folder"] {
        let root = storage::private_test_directory();
        let path = root.path().join("not-created");
        let mut work = request(&path, Operation::Enable, Scope::Absent);
        work.draft.files = FileAccessDraft {
            locations: None,
            start_root: None,
            enabled: true,
            root: root.path().into(),
            start_in: if start == "missing" {
                root.path().join(start).to_str().unwrap().into()
            } else {
                start.into()
            },
            ..Default::default()
        };
        work.draft.account = "42".into();
        let result = Native.execute_with(
            work,
            &CancellationToken::new(),
            mpsc::sync_channel(1).0,
            |_, _| -> Result<(), Failure> {
                panic!("invalid starting directory must not acquire a bundle")
            },
            |_, _| panic!("invalid starting directory must not publish a bundle"),
        );
        assert!(matches!(result, Err(Failure::FileAccessReview)));
        assert!(!path.exists());
    }
}

#[test]
fn desktop_files_allowed_locations_worker_refuses_missing_root_before_acquisition_or_state_effects()
{
    let root = storage::private_test_directory();
    let path = root.path().join("not-created");
    let missing = root.path().join("missing-location");
    let mut work = request(&path, Operation::Enable, Scope::Absent);
    work.draft.files = FileAccessDraft {
        enabled: true,
        root: missing.clone(),
        locations: Some(vec![missing]),
        ..Default::default()
    };
    work.draft.account = "42".into();
    let result = Native.execute_with(
        work,
        &CancellationToken::new(),
        mpsc::sync_channel(1).0,
        |_, _| -> Result<(), Failure> { panic!("unadmitted root must not acquire") },
        |_, _| panic!("unadmitted root must not publish"),
    );
    assert!(matches!(result, Err(Failure::FileAccessReview)));
    assert!(!path.exists());
}

#[test]
fn desktop_remote_access_native_observation_classification_is_exact() {
    let reason = "host.service_observation_unqualified";
    assert_eq!(
        failure(io::Error::other(reason)),
        Failure::NativeObservationUnqualified
    );
    assert_eq!(
        failure(io::Error::new(io::ErrorKind::WouldBlock, reason)),
        Failure::Busy
    );
    for kind in [io::ErrorKind::TimedOut, io::ErrorKind::PermissionDenied] {
        assert_eq!(
            failure(io::Error::new(kind, reason)),
            Failure::PrivateStorage
        );
    }
    for detail in [
        "prefix host.service_observation_unqualified",
        "host.service_observation_unqualified PRIVATE-DETAIL",
        "host.service_observation_unqualified\n",
    ] {
        let classified = failure(io::Error::other(detail));
        assert_eq!(classified, Failure::PrivateStorage);
        assert!(!classified.notice().contains(detail));
        assert!(!classified.message().contains(detail));
    }
    assert_eq!(
        failure(io::Error::other(io::Error::other(reason))),
        Failure::PrivateStorage
    );
}
