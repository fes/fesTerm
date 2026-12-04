use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use festerm_core::{MouseTrackingMode, Terminal};
use fs2::FileExt;

#[cfg(unix)]
mod support;
#[cfg(unix)]
use support::registry_observation as takeover_registry_observation;

#[cfg(unix)]
use std::os::unix::{fs::PermissionsExt, net::UnixStream};

const FRAME_MAGIC: &[u8; 4] = b"FSD1";
const FRAME_INPUT: u8 = 1;
const STOLEN_NOTICE: &[u8] =
    b"\n[festerm-sessiond] SESSION_STOLEN: reattached from another client\n";
const EXITED_NOTICE: &[u8] = b"\n[festerm-sessiond] SESSION_EXITED\n";

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn native_start_reports_socket_depth_without_starting_a_shell() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let base = short_runtime_root("overlong");
    let _base_cleanup = BatchCleanup {
        executable: executable.clone(),
        runtime: base.clone(),
        names: Vec::new(),
    };
    let runtime = base.join("x".repeat(120));
    fs::create_dir(&runtime).unwrap();
    let _session_cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime.clone(),
        name: "owned-overlong".into(),
    };
    let marker = base.join("unexpected-shell");
    let mut command = daemon_command(&executable, &runtime);
    command
        .args([
            "start",
            "--name",
            "owned-overlong",
            "--shell",
            "/usr/bin/touch",
            "--arg",
        ])
        .arg(&marker);
    let output = run_start_command(command);
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("invalid Unix session socket"), "{error}");
    assert!(error.contains("path bytes"), "{error}");
    assert!(error.contains("shorter XDG_STATE_HOME"), "{error}");
    assert!(
        !marker.exists(),
        "an invalid endpoint must not start a shell"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn native_start_with_long_runtime_uses_cache_socket_and_cleans_generation() {
    use festerm_session::{noop_session_event_notifier, Session, SessionLifecycle};
    use festerm_sessiond::{list_unattached_sessions_in, PersistentSession};

    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let base = short_runtime_root("long-runtime");
    let _base_cleanup = BatchCleanup {
        executable: executable.clone(),
        runtime: base.clone(),
        names: Vec::new(),
    };
    let runtime = base.join("x".repeat(120));
    fs::create_dir(&runtime).unwrap();
    let name = "owned-long-runtime";
    let cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime.clone(),
        name: name.into(),
    };
    launch_session_with(
        &executable,
        &runtime,
        name,
        Path::new("/bin/sh"),
        &["-c", "printf 'LONG_ROOT_READY\\n'; IFS= read -r value; printf 'LONG_ROOT_EXEC:%s\\n' \"$value\"; exec /bin/cat"],
    );
    let registry = runtime.join("festerm/sessiond");
    let inventory = || list_unattached_sessions_in(&registry).unwrap();
    bounded_poll(|| inventory().len() == 1, "long-root discovery");
    let selected = inventory().remove(0);
    let generation = format!("{}-{}", selected.pid, selected.created_at_unix_ms);
    let original = registry.join(format!("{generation}.sock"));
    assert!(std::os::unix::net::SocketAddr::from_pathname(&original).is_err());
    let endpoint = Path::new(&selected.endpoint);
    assert_eq!(endpoint.file_name().unwrap(), "s");
    assert_eq!(
        endpoint,
        festerm_sessiond::unix_endpoint::generation_path(&registry, &generation).unwrap()
    );
    assert!(endpoint.exists());
    assert!(registry.join(format!("lease-{generation}")).is_file());
    assert!(!original.exists());
    let socket_directory = endpoint.parent().unwrap().to_path_buf();
    let session = PersistentSession::resume_discovered_in(
        &selected,
        &registry,
        noop_session_event_notifier(),
    )
    .unwrap();
    bounded_poll(
        || session.lifecycle() == SessionLifecycle::Running,
        "long-root attachment",
    );
    session.acknowledge_recovery_adoption();
    read_session_until(&session, "LONG_ROOT_READY");
    session.try_send_input(b"public-fixture\n").unwrap();
    read_session_until(&session, "LONG_ROOT_EXEC:public-fixture");
    drop(session);
    kill_for_cleanup(&executable, &runtime, name).unwrap();
    bounded_poll(|| !socket_directory.exists(), "long-root socket cleanup");
    assert!(!registry.join(format!("lease-{generation}")).exists());
    assert!(inventory().is_empty());
    drop(cleanup);
    assert!(!runtime.exists());
}

#[cfg(windows)]
#[test]
#[ignore = "real local WMI + owned Job + ConPTY; required exact Windows CI step"]
fn native_windows_wmi_starter_survives_calling_job_with_same_generation_io() {
    for with_inner in [false, true] {
        assert_native_wmi_job_survival(with_inner);
    }
}

#[cfg(windows)]
fn assert_native_wmi_job_survival(with_inner: bool) {
    use festerm_session::{noop_session_event_notifier, Session};
    use std::os::windows::io::AsRawHandle;
    let private = festerm_sessiond::private_storage::private_test_directory();
    let root = private.path().join("fesTerm");
    festerm_sessiond::private_storage::private_directory(&root, true).unwrap();
    let root = root.join("sessiond");
    festerm_sessiond::private_storage::private_directory(&root, true).unwrap();
    let cwd = root.join("cmd cwd caf\u{e9}");
    festerm_sessiond::private_storage::private_directory(&cwd, true).unwrap();
    let canonical_cwd = fs::canonicalize(&cwd).unwrap();
    let expected_cwd = festerm_pty::shell_working_directory(&canonical_cwd);
    assert_eq!(fs::canonicalize(expected_cwd).unwrap(), canonical_cwd);
    assert!(!expected_cwd.to_str().unwrap().starts_with(r"\\?\"));
    let helper = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let _cleanup = BatchCleanup {
        executable: helper.clone(),
        runtime: private.path().into(),
        names: vec!["hs-slot-00".into()],
    };
    // Drop order: caller Job first, then its maximum late-successor window,
    // then ordinary exact-generation cleanup. No delay on a successful test.
    struct LateSuccessorOnFailure;
    impl Drop for LateSuccessorOnFailure {
        fn drop(&mut self) {
            if std::thread::panicking() {
                std::thread::sleep(Duration::from_secs(7));
            }
        }
    }
    let _late_successor = LateSuccessorOnFailure;
    let mut launcher = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "native_windows_wmi_owned_launcher_fixture",
            "--ignored",
            "--nocapture",
        ])
        .env("FESTERM_WMI_TEST_ROOT", &root)
        .env("FESTERM_WMI_TEST_INNER", with_inner.to_string())
        .spawn()
        .unwrap();
    let job = festerm_windows_job::WindowsJob::assign_to_process(launcher.as_raw_handle()).unwrap();
    assert!(job.contains_process(launcher.id()).unwrap());
    let inner = with_inner.then(|| {
        festerm_windows_job::WindowsJob::assign_test_breakaway_inner(launcher.as_raw_handle())
            .unwrap()
    });
    if let Some(inner) = &inner {
        assert!(inner.contains_process(launcher.id()).unwrap());
    }
    fs::write(root.join("fixture-admitted"), b"owned fixture only").unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while !root.join("fixture-ready.json").exists() {
        if let Some(status) = launcher.try_wait().unwrap() {
            panic!("WMI production route failed before Ready: {status}; missing WMI is a failure, never skip");
        }
        assert!(
            std::time::Instant::now() < deadline,
            "WMI production fixture exceeded bounded startup"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let receipt: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("fixture-ready.json")).unwrap()).unwrap();
    let selected = festerm_sessiond::list_unattached_sessions_in(&root)
        .unwrap()
        .into_iter()
        .find(|s| s.name == "hs-slot-00")
        .expect("actual protected Ready generation");
    assert_eq!(selected.pid, receipt["pid"].as_u64().unwrap() as u32);
    assert_eq!(
        selected.created_at_unix_ms.to_string(),
        receipt["generation"].as_str().unwrap()
    );
    assert!(
        !job.contains_process(selected.pid).unwrap(),
        "daemon must escape this caller-owned Job, regardless of other OS Jobs"
    );
    if let Some(inner) = &inner {
        assert!(
            !inner.contains_process(selected.pid).unwrap(),
            "daemon must escape both caller-owned ancestor and immediate Jobs"
        );
    }
    job.terminate().unwrap();
    let end = std::time::Instant::now() + Duration::from_secs(3);
    while launcher.try_wait().unwrap().is_none() {
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(Duration::from_millis(10));
    }
    // Real terminal I/O after the actual caller Job has ended proves more than
    // a PID remaining alive. No second ensure/create/replacement is performed.
    let session = festerm_sessiond::PersistentSession::resume_discovered_in(
        &selected,
        &root,
        noop_session_event_notifier(),
    )
    .unwrap();
    let mut recovered = None;
    bounded_poll(
        || {
            recovered = session.take_recovered_terminal();
            recovered.is_some()
        },
        "same-generation recovery",
    );
    assert!(!terminal_text(recovered.as_ref().unwrap()).contains("UNC paths are not supported"));
    session.acknowledge_recovery_adoption();
    session
        .try_resize(festerm_session::TerminalSize::new(512, 24).unwrap())
        .unwrap();
    session
        .try_send_input(b"set probe=WMI_\r\necho %probe%INDEPENDENT_OK\r\n")
        .unwrap();
    read_session_until(&session, "WMI_INDEPENDENT_OK");
    // The expected directory is never typed: cmd must expand its actual cwd.
    session
        .try_send_input(b"set CD=\r\necho CWD:%CD%:END\r\n")
        .unwrap();
    read_session_until(&session, &format!("CWD:{}:END", expected_cwd.display()));
    assert_eq!(
        selected.working_directory.as_deref(),
        canonical_cwd.to_str()
    );
    let profile = festerm_pty::LocalProfile::new(&selected.shell)
        .with_arguments(selected.arguments.iter().cloned())
        .with_working_directory(&canonical_cwd);
    let fingerprint = festerm_sessiond::spawn_fingerprint(&profile).unwrap();
    let identity = session.native_identity().unwrap();
    festerm_sessiond::verify_spawn_fingerprint_in(&root, &identity, &fingerprint).unwrap();
    let after = festerm_sessiond::list_running_sessions_in(&root)
        .unwrap()
        .into_iter()
        .find(|s| s.session.name == selected.name)
        .unwrap()
        .session;
    assert_eq!(after.pid, selected.pid);
    assert_eq!(after.created_at_unix_ms, selected.created_at_unix_ms);
    assert_eq!(after.working_directory, selected.working_directory);
    festerm_sessiond::verify_spawn_fingerprint_in(&root, &identity, &fingerprint).unwrap();
    drop(session);
}

#[cfg(windows)]
#[test]
#[ignore = "owned subprocess entry; only the exact parent test establishes a Job and authorizes its fixture"]
fn native_windows_wmi_owned_launcher_fixture() {
    use festerm_host_protocol::{
        AttachmentId, Creation, IssuedOperation, Lifetime, LogicalSessionId, PrincipalId, Recipe,
    };
    use festerm_sessiond::host_control::SessionControl;
    use std::sync::atomic::AtomicBool;
    let Some(root) = std::env::var_os("FESTERM_WMI_TEST_ROOT") else {
        return;
    };
    let root = PathBuf::from(root);
    bounded_poll(
        || root.join("fixture-admitted").exists(),
        "caller Job assignment",
    );
    let with_inner = std::env::var("FESTERM_WMI_TEST_INNER").unwrap() == "true";
    assert_eq!(
        festerm_windows_job::current_process_child_job_policy().unwrap(),
        if with_inner {
            festerm_windows_job::ChildJobPolicy::ExplicitBreakaway
        } else {
            festerm_windows_job::ChildJobPolicy::Blocked
        }
    );
    let helper = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let control = SessionControl::with_helper(&root, &helper).unwrap();
    let owner = PrincipalId::new();
    let allow = |_: &festerm_sessiond::host_control::AdmissionState| Ok(());
    let issued = IssuedOperation::new(control.issuance_epoch(&owner, allow).unwrap());
    let creation = Creation {
        logical: LogicalSessionId::new(),
        attachment: AttachmentId::new(),
        name: Some("owned-wmi-fixture".into()),
        recipe: Recipe {
            shell: Some(
                PathBuf::from(std::env::var_os("SystemRoot").unwrap())
                    .join("System32/cmd.exe")
                    .to_str()
                    .unwrap()
                    .into(),
            ),
            args: vec!["/D".into(), "/Q".into()],
            cwd: root.join("cmd cwd caf\u{e9}").to_str().map(str::to_owned),
        },
        lifetime: Lifetime::Persistent {},
    };
    let created = control
        .ensure(
            &owner,
            &issued,
            &creation,
            true,
            &AtomicBool::new(false),
            allow,
        )
        .expect("one actual WMI production creation; unavailable provider fails");
    assert!(created.created);
    assert!(!created.recreated);
    let receipt = serde_json::json!({"pid":created.identity.pid,"generation":created.target.generation.get().to_string()});
    let directory = festerm_sessiond::private_storage::private_directory(&root, false).unwrap();
    festerm_tunnel_bridge::setup_storage::publish_new_private(
        &directory,
        Path::new("fixture-ready.json"),
        &serde_json::to_vec(&receipt).unwrap(),
    )
    .unwrap();
    // The parent terminates this exact test-owned Job after observing Ready.
    loop {
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(windows)]
#[test]
#[ignore = "native daemon smoke; run through native-smoke.yml or the VM optional-validation mode"]
fn native_windows_default_shell_stays_interactive_in_the_requested_directory() {
    use festerm_session::{noop_session_event_notifier, Session, SessionLifecycle};
    use festerm_sessiond::{list_unattached_sessions_in, PersistentSession};

    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("default-shell");
    let name = "default-shell";
    let _cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime.clone(),
        name: name.into(),
    };
    let mut command = daemon_command(&executable, &runtime);
    command
        .args(["start", "--name", name, "--cols", "512", "--cwd"])
        .arg(&runtime);
    let generation = festerm_sessiond::lifecycle::now_ms();
    command.env("FESTERM_SESSIOND_GENERATION", generation.to_string());
    assert_success("default-shell start", &run_start_command(command));

    let registry = runtime.join("fesTerm").join("sessiond");
    let selected = list_unattached_sessions_in(&registry)
        .unwrap()
        .into_iter()
        .find(|session| session.name == name)
        .expect("the default shell must remain alive");
    let session = PersistentSession::resume_discovered_in(
        &selected,
        &registry,
        noop_session_event_notifier(),
    )
    .unwrap();
    assert_eq!(selected.created_at_unix_ms, generation);
    let history = festerm_sessiond::lifecycle::history(
        &registry,
        &festerm_sessiond::NativeSessionIdentity {
            name: selected.name.clone(),
            pid: selected.pid,
            created_at_unix_ms: selected.created_at_unix_ms,
            endpoint: selected.endpoint.clone(),
        },
    )
    .unwrap();
    assert!(history
        .iter()
        .any(|entry| entry.event == festerm_sessiond::lifecycle::Event::Ready));
    bounded_poll(
        || session.lifecycle() == SessionLifecycle::Running,
        "default-shell attachment",
    );
    session.acknowledge_recovery_adoption();
    eprintln!("sessiond-native default shell={}", selected.shell);
    let shell = Path::new(&selected.shell)
        .file_name()
        .unwrap()
        .to_string_lossy();
    let input = if shell.eq_ignore_ascii_case("cmd.exe") {
        assert_eq!(selected.arguments, ["/Q"]);
        "set probe=TUNNEL_\r\necho %probe%DEFAULT_OK:%CD%:END\r\n"
    } else {
        assert!(
            shell.eq_ignore_ascii_case("pwsh.exe") || shell.eq_ignore_ascii_case("powershell.exe"),
            "unexpected default Windows shell: {shell}"
        );
        assert_eq!(selected.arguments, ["-NoLogo"]);
        "[Console]::WriteLine('TUNNEL_' + 'DEFAULT_OK:' + (Get-Location).Path + ':END')\r\n"
    };
    session.try_send_input(input.as_bytes()).unwrap();
    let output = read_session_until(&session, "TUNNEL_DEFAULT_OK:");
    let reported = output
        .split_once("TUNNEL_DEFAULT_OK:")
        .unwrap()
        .1
        .split_once(":END")
        .unwrap()
        .0;
    assert_eq!(
        fs::canonicalize(reported).unwrap(),
        fs::canonicalize(&runtime).unwrap()
    );
}

#[cfg(unix)]
#[test]
fn native_start_failure_removes_generation_artifacts_before_root_cleanup() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("failed-shell");
    let _cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime.clone(),
        name: "failed-shell".into(),
    };
    let mut command = daemon_command(&executable, &runtime);
    command.args([
        "start",
        "--name",
        "failed-shell",
        "--shell",
        "/festerm-owned-nonexistent-shell",
    ]);
    let output = run_start_command(command);
    assert!(!output.status.success());
    let registry = runtime.join("festerm/sessiond");
    assert!(festerm_sessiond::list_unattached_sessions_in(&registry)
        .unwrap()
        .is_empty());
    assert!(
        fs::read_dir(&registry).unwrap().all(|entry| {
            let path = entry.unwrap().path();
            !path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("lease-")
                && path.extension().is_none_or(|extension| extension != "sock")
        }),
        "failed startup left generation artifacts"
    );
}

#[test]
fn native_capabilities_json_is_exact_and_read_only() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("capabilities");
    let _cleanup = BatchCleanup {
        executable: executable.clone(),
        runtime: runtime.clone(),
        names: Vec::new(),
    };

    let output = daemon_command(&executable, &runtime)
        .args(["capabilities", "--json"])
        .output()
        .unwrap();
    assert_success("capabilities --json", &output);
    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        parsed,
        serde_json::json!({
            "schema_version": festerm_sessiond::MACHINE_READABLE_SCHEMA_VERSION,
            "package_version": env!("CARGO_PKG_VERSION"),
            "platform": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "daemon_protocol": {
                "minimum": festerm_sessiond::MIN_SUPPORTED_PROTOCOL_VERSION,
                "maximum": festerm_sessiond::PROTOCOL_VERSION
            },
            "recovery_snapshot_schema": {
                "supported_versions": [2, 3, 4, festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION]
            },
            "remote_attachment": true
        })
    );
    assert!(!runtime_registry_root(&runtime).exists());
}

#[test]
fn native_discover_json_is_empty_and_read_only_without_a_registry() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("discover-empty");
    let _cleanup = BatchCleanup {
        executable: executable.clone(),
        runtime: runtime.clone(),
        names: Vec::new(),
    };

    let output = daemon_command(&executable, &runtime)
        .args(["discover", "--json"])
        .output()
        .unwrap();
    assert_success("discover --json", &output);
    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        parsed,
        serde_json::json!({
            "schema_version": festerm_sessiond::MACHINE_READABLE_SCHEMA_VERSION,
            "package_version": env!("CARGO_PKG_VERSION"),
            "inventory": {
                "record_count": 0,
                "serialized_bytes": 0,
                "status_counts": {}
            },
            "sessions": []
        })
    );
    assert!(!runtime_registry_root(&runtime).exists());
}

#[test]
fn native_discover_json_reports_session_statuses_without_leaking_sensitive_fields() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("discover-metadata");
    let _cleanup = BatchCleanup {
        executable: executable.clone(),
        runtime: runtime.clone(),
        names: Vec::new(),
    };
    let registry = runtime_registry_root(&runtime);
    fs::create_dir_all(&registry).unwrap();

    let pid = std::process::id();
    let live_generation = 700_u128;
    let attached_generation = 701_u128;
    let stale_generation = 702_u128;
    let live_endpoint = discovery_endpoint(&registry, pid, live_generation);
    let attached_endpoint = discovery_endpoint(&registry, pid, attached_generation);
    let stale_endpoint = discovery_endpoint(&registry, pid, stale_generation);
    create_discovery_endpoint(&live_endpoint);
    create_discovery_endpoint(&attached_endpoint);
    create_discovery_endpoint(&stale_endpoint);
    let live_lease = lock_discovery_lease(&registry, pid, live_generation);
    let attached_lease = lock_discovery_lease(&registry, pid, attached_generation);
    #[cfg(unix)]
    fs::remove_file(&stale_endpoint).unwrap();
    let registry_bytes = serde_json::to_vec(&serde_json::json!({
        "sessions": {
            "available": {
                "name": "available",
                "pid": pid,
                "socket": live_endpoint,
                "created_at_unix_ms": live_generation,
                "attached": false,
                "protocol_version": festerm_sessiond::PROTOCOL_VERSION,
                "snapshot_schema_version": festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                "shell": "/bin/echo",
                "arguments": ["--token=secret-token"],
                "working_directory": "/very/secret",
            },
            "attached": {
                "name": "attached",
                "pid": pid,
                "socket": attached_endpoint,
                "created_at_unix_ms": attached_generation,
                "attached": true,
                "protocol_version": festerm_sessiond::PROTOCOL_VERSION,
                "snapshot_schema_version": festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            },
            "future": {
                "protocol_version": festerm_sessiond::PROTOCOL_VERSION + 9,
                "snapshot_schema_version": festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION + 1,
                "pid": pid,
                "created_at_unix_ms": 703_u128,
                "attached": true,
                "secret": "hunter2",
            },
            "stale": {
                "name": "stale",
                "pid": pid,
                "socket": stale_endpoint,
                "created_at_unix_ms": stale_generation,
                "attached": false,
                "protocol_version": festerm_sessiond::PROTOCOL_VERSION,
                "snapshot_schema_version": festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION,
            }
        }
    }))
    .unwrap();
    fs::write(registry.join("registry.json"), &registry_bytes).unwrap();

    let output = daemon_command(&executable, &runtime)
        .args(["discover", "--json"])
        .output()
        .unwrap();
    drop((live_lease, attached_lease));
    assert_success("discover --json", &output);
    let parsed: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(parsed["inventory"]["record_count"], 4);
    assert_eq!(parsed["inventory"]["status_counts"]["available"], 1);
    assert_eq!(parsed["inventory"]["status_counts"]["attached"], 1);
    assert_eq!(parsed["inventory"]["status_counts"]["stale"], 1);
    assert_eq!(parsed["inventory"]["status_counts"]["unreadable"], 1);
    assert_eq!(
        parsed["sessions"],
        serde_json::json!([
            {
                "name": "attached",
                "validated_name": true,
                "pid": pid,
                "created_at_unix_ms": attached_generation,
                "attached": true,
                "status": "attached",
                "daemon_protocol": {
                    "version": festerm_sessiond::PROTOCOL_VERSION,
                    "supported": true
                },
                "recovery_snapshot_schema": {
                    "version": festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                    "supported": true
                }
            },
            {
                "name": "available",
                "validated_name": true,
                "pid": pid,
                "created_at_unix_ms": live_generation,
                "attached": false,
                "status": "available",
                "daemon_protocol": {
                    "version": festerm_sessiond::PROTOCOL_VERSION,
                    "supported": true
                },
                "recovery_snapshot_schema": {
                    "version": festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                    "supported": true
                }
            },
            {
                "name": "future",
                "validated_name": true,
                "pid": pid,
                "created_at_unix_ms": 703_u128,
                "attached": true,
                "status": "unreadable",
                "daemon_protocol": {
                    "version": festerm_sessiond::PROTOCOL_VERSION + 9,
                    "supported": false
                },
                "recovery_snapshot_schema": {
                    "version": festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION + 1,
                    "supported": false
                }
            },
            {
                "name": "stale",
                "validated_name": true,
                "pid": pid,
                "created_at_unix_ms": stale_generation,
                "attached": false,
                "status": "stale",
                "daemon_protocol": {
                    "version": festerm_sessiond::PROTOCOL_VERSION,
                    "supported": true
                },
                "recovery_snapshot_schema": {
                    "version": festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION,
                    "supported": true
                }
            }
        ])
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(!stdout.contains("secret-token"));
    assert!(!stdout.contains("hunter2"));
    assert!(!stdout.contains("/very/secret"));
    assert!(!stdout.contains("socket"));
    assert!(!stdout.contains("working_directory"));
    assert!(!stdout.contains("arguments"));
    assert!(!stdout.contains("shell"));
    assert_eq!(
        fs::read(registry.join("registry.json")).unwrap(),
        registry_bytes
    );
}

#[test]
fn native_discover_json_rejects_unsupported_flags_and_bounded_failures_emit_no_json() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("discover-failures");
    let _cleanup = BatchCleanup {
        executable: executable.clone(),
        runtime: runtime.clone(),
        names: Vec::new(),
    };

    let bad_flag = daemon_command(&executable, &runtime)
        .args(["discover", "--bogus"])
        .output()
        .unwrap();
    assert!(!bad_flag.status.success());
    assert!(String::from_utf8_lossy(&bad_flag.stderr)
        .contains("usage: festerm-sessiond discover --json"));

    let registry = runtime_registry_root(&runtime);
    fs::create_dir_all(&registry).unwrap();

    let oversized_registry = registry.join("registry.json");
    fs::write(&oversized_registry, vec![b'a'; 4 * 1024 * 1024 + 1]).unwrap();
    let oversized = daemon_command(&executable, &runtime)
        .args(["discover", "--json"])
        .output()
        .unwrap();
    assert!(!oversized.status.success());
    assert!(oversized.stdout.is_empty());
    assert!(String::from_utf8_lossy(&oversized.stderr).contains("exceeds 4194304 bytes"));

    let mut sessions = serde_json::Map::new();
    for index in 0..=4096 {
        sessions.insert(
            format!("session-{index:04}"),
            serde_json::json!({
                "pid": 1_u32,
                "socket": format!("legacy-{index}"),
            }),
        );
    }
    fs::write(
        &oversized_registry,
        serde_json::to_vec(&serde_json::json!({ "sessions": sessions })).unwrap(),
    )
    .unwrap();
    let count_limited = daemon_command(&executable, &runtime)
        .args(["discover", "--json"])
        .output()
        .unwrap();
    assert!(!count_limited.status.success());
    assert!(count_limited.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&count_limited.stderr);
    assert!(stderr.contains("contains 4097 records"));
    assert!(stderr.contains("limit is 4096"));
}

#[test]
fn native_discover_json_rejects_zero_byte_registry_without_success_shaped_output() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("discover-zero");
    let _cleanup = BatchCleanup {
        executable: executable.clone(),
        runtime: runtime.clone(),
        names: Vec::new(),
    };
    let registry = runtime_registry_root(&runtime);
    fs::create_dir_all(&registry).unwrap();
    fs::write(registry.join("registry.json"), []).unwrap();

    let output = daemon_command(&executable, &runtime)
        .args(["discover", "--json"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("could not parse session registry at line"));
}

#[test]
fn native_discover_json_parse_errors_do_not_echo_registry_contents() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("discover-redacted");
    let _cleanup = BatchCleanup {
        executable: executable.clone(),
        runtime: runtime.clone(),
        names: Vec::new(),
    };
    let registry = runtime_registry_root(&runtime);
    fs::create_dir_all(&registry).unwrap();
    let sentinel = r#"{"sessions":"secret-token"}"#;
    fs::write(registry.join("registry.json"), sentinel).unwrap();

    let output = daemon_command(&executable, &runtime)
        .args(["discover", "--json"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("could not parse session registry at line"));
    assert!(!stderr.contains("secret-token"));
    assert!(!stderr.contains(sentinel));
}

#[test]
fn native_discover_json_enforces_serialized_output_cap_without_partial_json() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("discover-output-cap");
    let _cleanup = BatchCleanup {
        executable: executable.clone(),
        runtime: runtime.clone(),
        names: Vec::new(),
    };
    let registry = runtime_registry_root(&runtime);
    fs::create_dir_all(&registry).unwrap();

    let mut sessions = serde_json::Map::new();
    for index in 0..4096 {
        let name = format!("session-{index:04}");
        sessions.insert(
            name.clone(),
            serde_json::json!({
                "name": name,
                "pid": 1_u32,
                "socket": format!("legacy-{index}"),
                "created_at_unix_ms": index,
                "attached": false,
                "protocol_version": 1,
                "snapshot_schema_version": 0,
            }),
        );
    }
    fs::write(
        registry.join("registry.json"),
        serde_json::to_vec(&serde_json::json!({ "sessions": sessions })).unwrap(),
    )
    .unwrap();

    let output = daemon_command(&executable, &runtime)
        .args(["discover", "--json"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr)
        .contains("machine-readable response exceeds 524288 bytes"));
}

#[test]
#[cfg_attr(windows, ignore = "native named-pipe bridge; run in CI")]
fn native_bridge_rejects_stale_generation_and_missing_takeover_without_touching_session() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("bridge-validation");
    let name = format!("bridge-validation-{}", std::process::id());
    let _cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime.clone(),
        name: name.clone(),
    };
    let shell = pty_test_child(&executable);
    #[cfg(unix)]
    launch_session_with(
        &executable,
        &runtime,
        &name,
        &shell,
        &["emit:READY", "read-line", "echo:INPUT", "spin"],
    );
    #[cfg(windows)]
    let mut daemon = launch_session_with(
        &executable,
        &runtime,
        &name,
        &shell,
        &["emit:READY", "read-line", "echo:INPUT", "spin"],
    );
    let selection = bridge_selection(&runtime, &name);

    let missing_takeover = bridge_command(&executable, &runtime, &selection, true)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!missing_takeover.status.success());
    assert!(missing_takeover.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing_takeover.stderr).contains("--allow-takeover"));

    let mut stale = selection.clone();
    stale.generation += 1;
    let stale_output = bridge_command(&executable, &runtime, &stale, false)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!stale_output.status.success());
    assert!(stale_output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&stale_output.stderr).contains("generation changed"));

    let mut client = connect_with_ready_snapshot(
        &selection.endpoint,
        &Admission {
            pid: selection.pid,
            generation: selection.generation,
            takeover: true,
        },
    );
    #[cfg(windows)]
    assert_windows_ready(&mut client);
    #[cfg(unix)]
    assert!(terminal_contains(&client.snapshot, b"READY"));
    send_input(&mut client, &test_input("still-alive")).unwrap();
    assert_contains(&mut client, b"INPUT:still-alive");
    #[cfg(windows)]
    {
        drop(client);
        kill_for_cleanup(&executable, &runtime, &name).unwrap();
        daemon.wait().unwrap();
    }
}

#[test]
#[cfg_attr(windows, ignore = "native named-pipe bridge; run in CI")]
fn native_bridge_preserves_binary_protocol_and_takeover_is_adoption_gated() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("bridge-protocol");
    let name = format!("bridge-protocol-{}", std::process::id());
    let _cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime.clone(),
        name: name.clone(),
    };
    let shell = pty_test_child(&executable);
    let mut arguments = vec!["emit:READY"];
    for _ in 0..101 {
        arguments.extend(["read-line", "echo:INPUT"]);
    }
    arguments.push("spin");
    #[cfg(unix)]
    {
        let arguments = without_terminal_echo(&shell, &arguments);
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        launch_session_with(
            &executable,
            &runtime,
            &name,
            Path::new("/bin/sh"),
            &arguments,
        );
    }
    #[cfg(windows)]
    let mut daemon = launch_session_with(&executable, &runtime, &name, &shell, &arguments);
    let selection = bridge_selection(&runtime, &name);

    let mut old = connect_with_ready_snapshot(
        &selection.endpoint,
        &Admission {
            pid: selection.pid,
            generation: selection.generation,
            takeover: true,
        },
    );
    #[cfg(windows)]
    assert_windows_ready(&mut old);
    #[cfg(unix)]
    assert!(terminal_contains(&old.snapshot, b"READY"));
    bounded_poll(
        || {
            festerm_sessiond::list_running_sessions_in(&runtime_registry_root(&runtime))
                .unwrap()
                .iter()
                .any(|session| {
                    session.session.name == name
                        && session.attached_by == Some(festerm_sessiond::AttachKind::Local)
                })
        },
        "original local attachment kind",
    );

    let mut premature = spawn_bridge(&executable, &runtime, &selection);
    let premature_snapshot = read_bridge_snapshot(premature.stdout.as_mut().unwrap());
    assert!(terminal_contains(&premature_snapshot, b"READY"));
    assert_eq!(
        premature_snapshot.semantics(),
        festerm_core::TerminalSemantics::SafeFraming
    );
    let still_attached =
        festerm_sessiond::list_running_sessions_in(&runtime_registry_root(&runtime))
            .unwrap()
            .into_iter()
            .find(|session| session.session.name == name)
            .unwrap();
    assert_eq!(
        still_attached.attached_by,
        Some(festerm_sessiond::AttachKind::Local)
    );
    #[cfg(unix)]
    for _ in 0..32 {
        let rejected = UnixStream::connect(&selection.endpoint).unwrap();
        rejected.shutdown(std::net::Shutdown::Both).unwrap();
    }
    send_input(&mut old, &test_input("while-candidate-pending")).unwrap();
    assert_contains(&mut old, b"INPUT:while-candidate-pending");
    write_bridge_client_frame(
        premature.stdin.as_mut().unwrap(),
        FRAME_INPUT,
        &test_input("too-early"),
    )
    .unwrap();
    let premature_output = premature.wait_with_output().unwrap();
    assert!(!premature_output.status.success());
    assert!(premature_output.stdout.is_empty());

    send_input(&mut old, &test_input("old-still-attached")).unwrap();
    assert_contains(&mut old, b"INPUT:old-still-attached");

    let mut bridge = spawn_bridge(&executable, &runtime, &selection);
    let snapshot = read_bridge_snapshot(bridge.stdout.as_mut().unwrap());
    assert!(terminal_contains(&snapshot, b"INPUT:old-still-attached"));
    let pending_started = std::time::Instant::now();
    // Exercise the post-snapshot backlog, not 96 serialized ConPTY round trips
    // that can legitimately outlive the daemon's bounded adoption window.
    let mut pending_input = Vec::new();
    for index in 0..96 {
        let line = format!("pending-chunk-{index:02}");
        pending_input.extend(test_input(&line));
    }
    pending_input.extend(test_input("before-candidate-adopts"));
    send_input(&mut old, &pending_input).unwrap();
    let mut pending_output = Vec::new();
    let mut buffer = [0; 4096];
    let final_marker = b"INPUT:before-candidate-adopts";
    while !pending_output
        .windows(final_marker.len())
        .any(|bytes| bytes == final_marker)
    {
        let count = old.read(&mut buffer).unwrap();
        assert_ne!(count, 0, "old writer closed while candidate was pending");
        pending_output.extend_from_slice(&buffer[..count]);
        assert!(pending_output.len() < 512 * 1024);
    }
    validate_pending_marker_order(&pending_output)
        .unwrap_or_else(|error| panic!("old writer pending output: {error}"));
    eprintln!(
        "bridge pending backlog observed in {:?}",
        pending_started.elapsed()
    );
    acknowledge_bridge_recovery(bridge.stdin.as_mut().unwrap()).unwrap();
    assert_contains(&mut old, STOLEN_NOTICE);
    let mut delta = Vec::new();
    while !delta
        .windows(b"INPUT:before-candidate-adopts".len())
        .any(|bytes| bytes == b"INPUT:before-candidate-adopts")
    {
        delta.extend(read_bridge_frame_until(
            bridge.stdout.as_mut().unwrap(),
            |kind, _| kind == 1,
        ));
        assert!(delta.len() < 512 * 1024);
    }
    validate_pending_marker_order(&delta)
        .unwrap_or_else(|error| panic!("post-snapshot delta: {error}"));
    bounded_poll(
        || {
            festerm_sessiond::list_running_sessions_in(&runtime_registry_root(&runtime))
                .unwrap()
                .iter()
                .any(|session| {
                    session.session.name == name
                        && session.attached_by == Some(festerm_sessiond::AttachKind::Remote)
                })
        },
        "remote bridge attachment kind",
    );

    write_resize_frame(bridge.stdin.as_mut().unwrap(), 100, 30).unwrap();
    read_bridge_frame_until(bridge.stdout.as_mut().unwrap(), |kind, _| kind == 5);

    write_bridge_client_frame(
        bridge.stdin.as_mut().unwrap(),
        FRAME_INPUT,
        &test_input("bridge-one"),
    )
    .unwrap();
    let output = read_bridge_frame_until(bridge.stdout.as_mut().unwrap(), |kind, payload| {
        kind == 1
            && payload
                .windows(b"INPUT:bridge-one".len())
                .any(|w| w == b"INPUT:bridge-one")
    });
    assert!(output
        .windows(b"INPUT:bridge-one".len())
        .any(|w| w == b"INPUT:bridge-one"));
    drop(bridge.stdin.take());
    assert!(bridge.wait().unwrap().success());

    let mut reattached = spawn_bridge(&executable, &runtime, &selection);
    let snapshot = read_bridge_snapshot(reattached.stdout.as_mut().unwrap());
    assert!(terminal_contains(&snapshot, b"INPUT:bridge-one"));
    acknowledge_bridge_recovery(reattached.stdin.as_mut().unwrap()).unwrap();
    write_bridge_client_frame(
        reattached.stdin.as_mut().unwrap(),
        FRAME_INPUT,
        &test_input("bridge-two"),
    )
    .unwrap();
    let output = read_bridge_frame_until(reattached.stdout.as_mut().unwrap(), |kind, payload| {
        kind == 1
            && payload
                .windows(b"INPUT:bridge-two".len())
                .any(|w| w == b"INPUT:bridge-two")
    });
    assert!(output
        .windows(b"INPUT:bridge-two".len())
        .any(|w| w == b"INPUT:bridge-two"));
    drop(reattached.stdin.take());
    assert!(reattached.wait().unwrap().success());
    #[cfg(windows)]
    {
        drop(old);
        kill_for_cleanup(&executable, &runtime, &name).unwrap();
        daemon.wait().unwrap();
    }
}

#[cfg(unix)]
#[test]
fn native_bridge_drains_exit_and_takeover_final_frames_before_success() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("bridge-final");
    let exit_name = format!("bridge-exit-{}", std::process::id());
    let takeover_name = format!("bridge-takeover-{}", std::process::id());
    let _cleanup = BatchCleanup {
        executable: executable.clone(),
        runtime: runtime.clone(),
        names: vec![exit_name.clone(), takeover_name.clone()],
    };
    let shell = pty_test_child(&executable);

    launch_session_with(
        &executable,
        &runtime,
        &exit_name,
        &shell,
        &["emit:READY", "read-line", "echo:INPUT", "exit:0"],
    );
    let exit_selection = bridge_selection(&runtime, &exit_name);
    let (mut exit_bridge, mut exit_output) =
        spawn_bridge_with_bounded_output(&executable, &runtime, &exit_selection);
    let mut snapshot = read_bridge_snapshot(&mut exit_output);
    acknowledge_bridge_recovery(exit_bridge.stdin.as_mut().unwrap()).unwrap();
    wait_for_bridge_ready(&mut exit_output, &mut snapshot);
    write_bridge_client_frame(
        exit_bridge.stdin.as_mut().unwrap(),
        FRAME_INPUT,
        &test_input("goodbye"),
    )
    .unwrap();
    let output = read_bridge_frame_until(&mut exit_output, |kind, payload| {
        kind == 1
            && payload
                .windows(b"INPUT:goodbye".len())
                .any(|w| w == b"INPUT:goodbye")
    });
    assert!(output
        .windows(b"INPUT:goodbye".len())
        .any(|w| w == b"INPUT:goodbye"));
    read_bridge_frame_until(&mut exit_output, |kind, _| kind == 4);
    assert!(exit_bridge.wait().unwrap().success());

    launch_session_with(
        &executable,
        &runtime,
        &takeover_name,
        &shell,
        &["emit:READY", "spin"],
    );
    let takeover_selection = bridge_selection(&runtime, &takeover_name);
    let (mut first, mut first_output) =
        spawn_bridge_with_bounded_output(&executable, &runtime, &takeover_selection);
    let mut snapshot = read_bridge_snapshot(&mut first_output);
    acknowledge_bridge_recovery(first.stdin.as_mut().unwrap()).unwrap();
    wait_for_bridge_ready(&mut first_output, &mut snapshot);
    let (mut second, mut second_output) =
        spawn_bridge_with_bounded_output(&executable, &runtime, &takeover_selection);
    let mut snapshot = read_bridge_snapshot(&mut second_output);
    acknowledge_bridge_recovery(second.stdin.as_mut().unwrap()).unwrap();
    wait_for_bridge_ready(&mut second_output, &mut snapshot);
    read_bridge_frame_until(&mut first_output, |kind, _| kind == 3);
    assert!(first.wait().unwrap().success());
    drop(second.stdin.take());
    assert!(second.wait().unwrap().success());
}

fn assert_generation_artifacts_removed(
    root: &Path,
    selected: &festerm_sessiond::UnattachedSession,
) {
    let lease = root.join(format!(
        "lease-{}-{}",
        selected.pid, selected.created_at_unix_ms
    ));
    bounded_poll(
        || {
            !lease.try_exists().unwrap()
                && (!cfg!(unix) || !Path::new(&selected.endpoint).try_exists().unwrap())
        },
        "generation artifact cleanup",
    );
}

/// Uses the production inventory/resume APIs in an isolated registry. The
/// deterministic child reports its PID *after* a fresh post-reattach input,
/// so replay text alone cannot satisfy the continuity assertion.
#[test]
#[ignore = "isolated native churn; included in the optional-validation runner"]
fn native_discovery_churn_preserves_process_and_rejects_replaced_generations() {
    use festerm_session::{noop_session_event_notifier, Session, SessionLifecycle};
    use festerm_sessiond::{list_unattached_sessions_in, PersistentSession};
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let batch = churn_setting("FESTERM_SESSION_CHURN_BATCH", 8, 128);
    let cycles = churn_setting("FESTERM_SESSION_CHURN_CYCLES", 3, 100);
    let runtime = short_runtime_root("churn");
    fs::create_dir_all(&runtime).unwrap();
    let registry = runtime
        .join(if cfg!(windows) { "fesTerm" } else { "festerm" })
        .join("sessiond");
    let mut cleanups = BatchCleanup {
        executable: executable.clone(),
        runtime: runtime.clone(),
        names: Vec::new(),
    };
    let mut windows_children = Vec::<std::process::Child>::new();
    let inventory = || list_unattached_sessions_in(&registry).unwrap();
    let read_until = read_session_until;
    for cycle in 0..cycles {
        for index in 0..batch {
            let name = format!("churn-{}-{index:04}", std::process::id());
            cleanups.names.push(name.clone());
            let shell = pty_test_child(&executable);
            let args = [
                "report-pid",
                "read-line",
                "echo:BEFORE",
                "read-line",
                "report-pid",
                "echo:AFTER",
                "read-line",
                "exit:0",
            ];
            #[cfg(unix)]
            launch_session_with(&executable, &runtime, &name, &shell, &args);
            #[cfg(windows)]
            windows_children.push(launch_session_with(
                &executable,
                &runtime,
                &name,
                &shell,
                &args,
            ));
        }
        bounded_poll(|| inventory().len() == batch, "batch discovery");
        let selected = inventory();
        assert!(selected.windows(2).all(|pair| pair[0].name < pair[1].name));
        for (index, selected) in selected.iter().enumerate() {
            assert_eq!(
                fs::canonicalize(&selected.shell).unwrap(),
                fs::canonicalize(pty_test_child(&executable)).unwrap()
            );
            let first = PersistentSession::resume_discovered_in(
                selected,
                &registry,
                noop_session_event_notifier(),
            )
            .unwrap();
            let pid_output = read_until(&first, "PID:");
            let pid = pid_output
                .split("PID:")
                .nth(1)
                .unwrap()
                .split(":END")
                .next()
                .unwrap()
                .trim()
                .to_owned();
            first
                .try_send_input(&test_input(&format!("first-{cycle}-{index}")))
                .unwrap();
            read_until(&first, &format!("BEFORE:first-{cycle}-{index}"));
            bounded_poll(
                || !inventory().iter().any(|entry| entry.name == selected.name),
                "attached native exclusion",
            );
            drop(first);
            bounded_poll(
                || inventory().iter().any(|entry| entry.name == selected.name),
                "detach discovery",
            );
            let second = PersistentSession::resume_discovered_in(
                selected,
                &registry,
                noop_session_event_notifier(),
            )
            .unwrap();
            // Consume replay before the new challenge.
            read_until(&second, &format!("BEFORE:first-{cycle}-{index}"));
            second
                .try_send_input(&test_input(&format!("second-{cycle}-{index}")))
                .unwrap();
            let resumed = read_until(&second, &format!("AFTER:second-{cycle}-{index}"));
            assert!(
                resumed.contains(&format!("PID:{pid}:END")),
                "same child process must answer the fresh challenge"
            );
            if index % 2 == 0 {
                second.try_send_input(&test_input("exit")).unwrap();
                bounded_poll(
                    || {
                        matches!(
                            second.lifecycle(),
                            SessionLifecycle::Exited(_) | SessionLifecycle::Stopped
                        )
                    },
                    "child exit",
                );
            } else {
                kill_for_cleanup(&executable, &runtime, &selected.name).unwrap();
                bounded_poll(
                    || {
                        !festerm_sessiond::daemon_generation_is_live(
                            &registry,
                            selected.pid,
                            selected.created_at_unix_ms,
                            &selected.endpoint,
                        )
                        .unwrap()
                    },
                    "explicit daemon termination",
                );
            }
            drop(second);
            bounded_poll(
                || !inventory().iter().any(|entry| entry.name == selected.name),
                "natural exit removal",
            );
            assert!(PersistentSession::resume_discovered_in(
                selected,
                &registry,
                noop_session_event_notifier()
            )
            .is_err());
            assert_generation_artifacts_removed(&registry, selected);
        }
        assert!(inventory().is_empty());
        // Recreate the same names on the next pass; previous selections must
        // remain invalid even after their labels become visible again.
        if cycle + 1 < cycles {
            let old = &selected[0];
            let shell = pty_test_child(&executable);
            #[cfg(unix)]
            launch_session_with(
                &executable,
                &runtime,
                &old.name,
                &shell,
                &["report-pid", "read-line", "exit:0"],
            );
            #[cfg(windows)]
            windows_children.push(launch_session_with(
                &executable,
                &runtime,
                &old.name,
                &shell,
                &["report-pid", "read-line", "exit:0"],
            ));
            bounded_poll(|| inventory().len() == 1, "recreated generation");
            let replacement = inventory().remove(0);
            assert_ne!(old.endpoint, replacement.endpoint);
            assert!(PersistentSession::resume_discovered_in(
                old,
                &registry,
                noop_session_event_notifier()
            )
            .is_err());
            let client = PersistentSession::resume_discovered_in(
                &replacement,
                &registry,
                noop_session_event_notifier(),
            )
            .unwrap();
            read_until(&client, "PID:");
            client.try_send_input(&test_input("exit")).unwrap();
            bounded_poll(
                || {
                    matches!(
                        client.lifecycle(),
                        SessionLifecycle::Exited(_) | SessionLifecycle::Stopped
                    )
                },
                "replacement child exit",
            );
            drop(client);
            bounded_poll(|| inventory().is_empty(), "recreated exit");
            assert_generation_artifacts_removed(&registry, &replacement);
        }
        eprintln!(
            "sessiond-churn cycle={} batch={} status=pass",
            cycle + 1,
            batch
        );
    }
    for child in &mut windows_children {
        let _ = child.wait();
    }
    drop(cleanups);
}

/// Local and remote (bridge-style, no-takeover) attachment of one daemon
/// session alternate in both orders: the shell survives each hand-off and
/// each side is refused while the other is attached.
#[cfg(unix)]
#[test]
fn local_and_remote_attachments_alternate_on_one_session_in_either_order() {
    use festerm_session::{noop_session_event_notifier, Session, SessionLifecycle};
    use festerm_sessiond::{list_unattached_sessions_in, PersistentSession};
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("handoff");
    let name = format!("handoff-{}", std::process::id());
    let _cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime.clone(),
        name: name.clone(),
    };
    let registry = runtime.join("festerm").join("sessiond");
    let shell = pty_test_child(&executable);
    let args = [
        "report-pid",
        "read-line",
        "echo:L1",
        "read-line",
        "echo:R1",
        "read-line",
        "echo:L2",
        "read-line",
        "echo:R2",
        "read-line",
        "echo:L3",
        "spin",
    ];
    launch_session_with(&executable, &runtime, &name, &shell, &args);
    let inventory = || list_unattached_sessions_in(&registry).unwrap();
    bounded_poll(|| inventory().len() == 1, "handoff discovery");
    let selected = inventory().remove(0);
    let local = |selected: &festerm_sessiond::UnattachedSession| {
        PersistentSession::resume_discovered_in(selected, &registry, noop_session_event_notifier())
    };
    let remote = |identity: &festerm_sessiond::NativeSessionIdentity| {
        PersistentSession::resume_exclusive_in(
            identity,
            &registry,
            1024 * 1024,
            noop_session_event_notifier(),
        )
    };
    let send = |session: &PersistentSession, line: &str, tag: &str| {
        bounded_poll(
            || matches!(session.lifecycle(), SessionLifecycle::Running),
            "attachment running",
        );
        session.acknowledge_recovery_adoption();
        session
            .try_send_input(&test_input(line))
            .unwrap_or_else(|error| panic!("{tag}: {error:?} {:?}", session.lifecycle()));
        read_session_until(session, &format!("{tag}:{line}"));
    };

    // Local first.
    let first = local(&selected).unwrap();
    read_session_until(&first, "PID:");
    let identity = first
        .native_identity()
        .expect("a native session has an identity");
    send(&first, "one", "L1");
    assert!(
        remote(&identity).is_err(),
        "an occupied session refuses the remote path"
    );
    bounded_poll(
        || !inventory().iter().any(|entry| entry.name == name),
        "attached session leaves the unattached inventory",
    );
    drop(first);
    bounded_poll(|| inventory().len() == 1, "detach rediscovery");

    // Remote next; the same shell answers.
    let bridge = remote(&identity).expect("a free session admits the remote path");
    send(&bridge, "two", "R1");
    assert!(
        remote(&identity).is_err(),
        "a second remote attach is refused"
    );

    // Local resume is refused while the remote path is attached, then works
    // against the same shell once the remote attachment is gone.
    assert!(
        local(&selected).is_err(),
        "local resume is refused while remote is attached"
    );
    drop(bridge);
    let mut second = None;
    bounded_poll(
        || {
            second = local(&selected).ok();
            second.is_some()
        },
        "local readmission after remote detach",
    );
    let second = second.unwrap();
    send(&second, "three", "L2");
    assert!(
        remote(&identity).is_err(),
        "the remote path is refused while local is attached"
    );
    drop(second);

    // Remote again after the local detach.
    let mut last = None;
    bounded_poll(
        || {
            last = remote(&identity).ok();
            last.is_some()
        },
        "remote readmission after local detach",
    );
    let last = last.unwrap();
    send(&last, "four", "R2");
}

/// Deliberate takeover in both directions, repeatedly: the holder is displaced,
/// the registry names who holds the session, and one shell serves every turn.
#[cfg(unix)]
#[test]
fn deliberate_takeover_alternates_between_remote_and_local_repeatedly() {
    use festerm_session::{noop_session_event_notifier, Session, SessionLifecycle};
    use festerm_sessiond::{
        list_running_sessions_in, list_unattached_sessions_in, AttachKind, PersistentSession,
    };
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("takeover");
    let name = format!("takeover-{}", std::process::id());
    let _cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime.clone(),
        name: name.clone(),
    };
    let registry = runtime.join("festerm").join("sessiond");
    let shell = pty_test_child(&executable);
    let mut args = vec!["report-pid"];
    let tags = ["T1", "T2", "T3", "T4", "T5", "T6", "T7", "T8"];
    let echoes: Vec<String> = tags.iter().map(|tag| format!("echo:{tag}")).collect();
    for echo in &echoes {
        args.push("read-line");
        args.push(echo);
    }
    args.push("spin");
    launch_session_with(&executable, &runtime, &name, &shell, &args);
    let unattached = || takeover_registry_observation(list_unattached_sessions_in(&registry));
    let mut discovered = None;
    bounded_poll(
        || {
            discovered = unattached();
            discovered
                .as_ref()
                .is_some_and(|sessions| sessions.len() == 1)
        },
        "takeover discovery",
    );
    let selected = discovered.unwrap().remove(0);
    let holder = || {
        takeover_registry_observation(list_running_sessions_in(&registry)).and_then(|sessions| {
            sessions
                .into_iter()
                .find(|running| running.session.name == name)
                .map(|running| running.attached_by)
        })
    };
    let ready = |session: &PersistentSession| {
        bounded_poll(
            || matches!(session.lifecycle(), SessionLifecycle::Running),
            "attachment running",
        );
        session.acknowledge_recovery_adoption();
    };
    let send = |session: &PersistentSession, line: &str, tag: &str| {
        ready(session);
        session.try_send_input(&test_input(line)).unwrap();
        read_session_until(session, &format!("{tag}:{line}"));
    };
    let ended = |session: &PersistentSession| {
        !matches!(
            session.lifecycle(),
            SessionLifecycle::Running | SessionLifecycle::Starting
        )
    };

    // Identity for the remote path comes from a first local attach.
    let first = PersistentSession::resume_unattached_in(
        &selected,
        &registry,
        noop_session_event_notifier(),
    )
    .unwrap();
    let identity = first
        .native_identity()
        .expect("a native session has an identity");
    ready(&first);
    bounded_poll(|| holder() == Some(Some(AttachKind::Local)), "local holder");
    let mut current = first;
    let mut turn = 0;
    for round in 0..3 {
        // Remote takes over from local; the old client ends and cannot return on its own.
        let remote = PersistentSession::resume_remote_in(
            &identity,
            &registry,
            true,
            1024 * 1024,
            noop_session_event_notifier(),
        )
        .unwrap_or_else(|error| panic!("round {round}: remote takeover: {error}"));
        ready(&remote);
        bounded_poll(|| ended(&current), "local displaced by remote");
        bounded_poll(
            || holder() == Some(Some(AttachKind::Remote)),
            "remote holder",
        );
        assert!(
            PersistentSession::resume_remote_in(
                &identity,
                &registry,
                false,
                1024 * 1024,
                noop_session_event_notifier(),
            )
            .is_err(),
            "without takeover the remote path still refuses an occupied session"
        );
        turn += 1;
        send(&remote, &format!("r{round}"), tags[turn - 1]);

        // Local takes over from remote.
        let mut running = None;
        bounded_poll(
            || {
                running = takeover_registry_observation(list_running_sessions_in(&registry));
                running.is_some()
            },
            "remote takeover inventory",
        );
        let running = running.unwrap();
        assert_eq!(running[0].attached_by, Some(AttachKind::Remote));
        bounded_poll(
            || {
                unattached().is_some_and(|sessions| {
                    assert!(sessions.is_empty(), "an attached session is not unattached");
                    true
                })
            },
            "attached session exclusion",
        );
        // Retake through the SAME displaced local attachment, not a new session.
        let local = current;
        let target = local.local_session_target().unwrap();
        let original_id = local.id();
        local
            .try_take_back(&target)
            .unwrap_or_else(|error| panic!("round {round}: local take back: {error}"));
        assert_eq!(local.id(), original_id);
        ready(&local);
        bounded_poll(|| ended(&remote), "remote displaced by local");
        bounded_poll(
            || holder() == Some(Some(AttachKind::Local)),
            "local holder again",
        );
        turn += 1;
        send(&local, &format!("l{round}"), tags[turn - 1]);
        current = local;
    }
    // One-shot take-back must never turn ordinary reconnect into takeover.
    let remote = PersistentSession::resume_remote_in(
        &identity,
        &registry,
        true,
        1024 * 1024,
        noop_session_event_notifier(),
    )
    .unwrap();
    ready(&remote);
    bounded_poll(|| ended(&current), "final local displacement");
    bounded_poll(
        || holder() == Some(Some(AttachKind::Remote)),
        "final remote holder publication",
    );
    current.try_reconnect().unwrap();
    bounded_poll(
        || {
            current.reconnect_available()
                && matches!(current.lifecycle(), SessionLifecycle::Disconnected(error)
        if error.message().contains("attached elsewhere"))
        },
        "ordinary reconnect remains resume-only",
    );
    send(&remote, "after-refused-reconnect", tags[turn]);
    assert_eq!(holder(), Some(Some(AttachKind::Remote)));
    drop(remote);
    drop(current);
    bounded_poll(|| holder() == Some(None), "released after the last detach");
}

#[cfg(unix)]
#[test]
fn takeover_registry_contention_is_unavailable_not_absence() {
    use festerm_sessiond::list_running_sessions_in;
    let runtime = short_runtime_root("takeover-lock");
    fs::create_dir_all(&runtime).unwrap();
    let lock = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(runtime.join("registry.lock"))
        .unwrap();
    lock.lock_exclusive().unwrap();
    assert!(takeover_registry_observation(list_running_sessions_in(&runtime)).is_none());
    FileExt::unlock(&lock).unwrap();
    assert!(
        takeover_registry_observation(list_running_sessions_in(&runtime))
            .unwrap()
            .is_empty()
    );
    fs::write(runtime.join("registry.json"), b"broken").unwrap();
    assert!(
        std::panic::catch_unwind(|| {
            takeover_registry_observation(list_running_sessions_in(&runtime))
        })
        .is_err(),
        "corrupt inventory must fail immediately, not poll"
    );
    fs::remove_dir_all(runtime).unwrap();
}

fn churn_setting(name: &str, default: usize, max: usize) -> usize {
    let value = std::env::var(name)
        .map(|value| {
            value
                .parse::<usize>()
                .expect("churn setting must be an integer")
        })
        .unwrap_or(default);
    assert!((1..=max).contains(&value), "{name} must be 1..={max}");
    value
}

fn bounded_poll(mut ready: impl FnMut() -> bool, phase: &str) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !ready() {
        assert!(std::time::Instant::now() < deadline, "timed out: {phase}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn read_session_until(session: &festerm_sessiond::PersistentSession, marker: &str) -> String {
    use festerm_session::{Session, SessionEvent, SessionTryReceiveError};
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut output = Vec::new();
    #[cfg(windows)]
    let mut replied_through = 0;
    loop {
        if let Some(terminal) = session.take_recovered_terminal() {
            let text = terminal_text(&terminal);
            if text.contains(marker) {
                return text;
            }
        }
        match session.try_recv_event() {
            Ok(SessionEvent::Output(bytes)) => output.extend(bytes),
            Ok(_) | Err(SessionTryReceiveError::Empty) => {}
            Err(error) => panic!("client closed before {marker}: {error:?}"),
        }
        assert!(output.len() <= 1024 * 1024);
        #[cfg(windows)]
        if matches!(marker, "PID:" | "WMI_INDEPENDENT_OK") {
            reply_to_cursor_queries(&output, &mut replied_through, |reply| {
                session.try_send_input(reply).unwrap()
            });
        }
        let text = String::from_utf8_lossy(&output);
        let complete = if marker == "PID:" {
            text.split_once("PID:")
                .and_then(|(_, tail)| tail.split_once(":END"))
                .is_some_and(|(pid, _)| pid.parse::<u32>().is_ok())
        } else if marker == "TUNNEL_DEFAULT_OK:" {
            // The command splits the start marker, so echoed input cannot
            // satisfy this complete response from the interactive shell.
            text.split_once(marker)
                .is_some_and(|(_, tail)| tail.contains(":END"))
        } else {
            text.contains(marker)
        };
        if complete {
            return String::from_utf8(output).unwrap();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "missing {marker}: {}",
            String::from_utf8_lossy(&output)
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "isolated native churn; included in the optional-validation runner"]
fn native_discovery_churn_reconnect_pins_generation_and_explicit_registry() {
    use festerm_session::{noop_session_event_notifier, Session, SessionLifecycle};
    use festerm_sessiond::{list_unattached_sessions_in, PersistentSession};
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("reconnect");
    let name = format!("reconnect-{}", std::process::id());
    let _cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime.clone(),
        name: name.clone(),
    };
    let registry = runtime
        .join(if cfg!(windows) { "fesTerm" } else { "festerm" })
        .join("sessiond");
    let shell = pty_test_child(&executable);
    let args = [
        "report-pid",
        "read-line",
        "echo:BEFORE",
        "read-line",
        "report-pid",
        "echo:AFTER",
        "spin",
    ];
    #[cfg(unix)]
    launch_session_with(&executable, &runtime, &name, &shell, &args);
    #[cfg(windows)]
    let mut first_child = launch_session_with(&executable, &runtime, &name, &shell, &args);
    let inventory = || list_unattached_sessions_in(&registry).unwrap();
    bounded_poll(|| inventory().len() == 1, "reconnect discovery");
    let selected = inventory().remove(0);
    let session = PersistentSession::resume_discovered_in(
        &selected,
        &registry,
        noop_session_event_notifier(),
    )
    .unwrap();
    let id = session.id();
    let output = read_session_until(&session, "PID:");
    let pid = output
        .split_once("PID:")
        .unwrap()
        .1
        .split_once(":END")
        .unwrap()
        .0;
    session.try_send_input(&test_input("original")).unwrap();
    read_session_until(&session, "BEFORE:original");

    let mut takeover = connect(&selected.endpoint, selected_admission(&selected, true));
    assert!(terminal_contains(&takeover.snapshot, b"BEFORE:original"));
    bounded_poll(|| session.reconnect_available(), "takeover disconnect");
    // A stale Launcher selection cannot steal, but this tab's explicit
    // reconnect must retain the existing same-generation takeover policy.
    assert!(PersistentSession::resume_discovered_in(
        &selected,
        &registry,
        noop_session_event_notifier()
    )
    .is_err());
    session.try_reconnect().unwrap();
    read_session_until(&session, "BEFORE:original");
    assert_contains(&mut takeover, STOLEN_NOTICE);
    drop(takeover);
    assert_eq!(session.id(), id);
    session.try_send_input(&test_input("reconnected")).unwrap();
    let output = read_session_until(&session, "AFTER:reconnected");
    assert!(output.contains(&format!("PID:{pid}:END")), "{output}");

    // Leave A reconnectable rather than naturally exited, then replace its
    // name with B while keeping B's client attached throughout the attempt.
    let takeover = connect(&selected.endpoint, selected_admission(&selected, true));
    assert!(terminal_contains(&takeover.snapshot, b"AFTER:reconnected"));
    bounded_poll(
        || session.reconnect_available(),
        "second takeover disconnect",
    );
    kill_for_cleanup(&executable, &runtime, &name).unwrap();
    drop(takeover);
    bounded_poll(|| inventory().is_empty(), "generation A removal");
    assert_generation_artifacts_removed(&registry, &selected);
    #[cfg(windows)]
    first_child.wait().unwrap();
    let args = [
        "report-pid",
        "read-line",
        "report-pid",
        "echo:REPLACEMENT",
        "spin",
    ];
    #[cfg(unix)]
    launch_session_with(&executable, &runtime, &name, &shell, &args);
    #[cfg(windows)]
    let mut replacement_child = launch_session_with(&executable, &runtime, &name, &shell, &args);
    bounded_poll(|| inventory().len() == 1, "generation B discovery");
    let replacement = inventory().remove(0);
    assert_ne!(replacement.endpoint, selected.endpoint);
    let client = PersistentSession::resume_discovered_in(
        &replacement,
        &registry,
        noop_session_event_notifier(),
    )
    .unwrap();
    let output = read_session_until(&client, "PID:");
    let replacement_pid = output
        .split_once("PID:")
        .unwrap()
        .1
        .split_once(":END")
        .unwrap()
        .0;
    session.try_reconnect().unwrap();
    bounded_poll(
        || matches!(session.lifecycle(), SessionLifecycle::Disconnected(error) if error.message().contains("changed")),
        "replacement reconnect rejection",
    );
    assert!(format!("{:?}", session.lifecycle()).contains("changed"));
    assert_eq!(session.id(), id);
    client.try_send_input(&test_input("unaffected")).unwrap();
    let output = read_session_until(&client, "REPLACEMENT:unaffected");
    assert!(
        output.contains(&format!("PID:{replacement_pid}:END")),
        "{output}"
    );
    assert!(matches!(client.lifecycle(), SessionLifecycle::Running));
    assert!(
        inventory().is_empty(),
        "B remains attached; no replacement shell"
    );
    drop(client);
    drop(session);
    kill_for_cleanup(&executable, &runtime, &name).unwrap();
    assert_generation_artifacts_removed(&registry, &replacement);
    #[cfg(windows)]
    replacement_child.wait().unwrap();
}

#[test]
#[ignore = "isolated native churn; included in the optional-validation runner"]
fn native_discovery_churn_prunes_forcibly_terminated_generation_artifacts() {
    use festerm_session::{noop_session_event_notifier, Session};
    use festerm_sessiond::{list_unattached_sessions_in, PersistentSession};
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let runtime = short_runtime_root("forced");
    let _cleanup = BatchCleanup {
        executable: executable.clone(),
        runtime: runtime.clone(),
        names: vec!["owned-force".into(), "unrelated-sentinel".into()],
    };
    let shell = pty_test_child(&executable);
    let args = ["report-pid", "read-line", "echo:ALIVE", "spin"];
    #[cfg(unix)]
    for name in ["owned-force", "unrelated-sentinel"] {
        launch_session_with(&executable, &runtime, name, &shell, &args);
    }
    #[cfg(windows)]
    let (mut forced_child, mut sentinel_child) = (
        launch_session_with(&executable, &runtime, "owned-force", &shell, &args),
        launch_session_with(&executable, &runtime, "unrelated-sentinel", &shell, &args),
    );
    let registry = runtime
        .join(if cfg!(windows) { "fesTerm" } else { "festerm" })
        .join("sessiond");
    let inventory = list_unattached_sessions_in(&registry).unwrap();
    assert_eq!(inventory.len(), 2);
    let selected = inventory
        .iter()
        .find(|session| session.name == "owned-force")
        .unwrap();
    let sentinel = inventory
        .iter()
        .find(|session| session.name == "unrelated-sentinel")
        .unwrap();
    let client =
        PersistentSession::resume_discovered_in(selected, &registry, noop_session_event_notifier())
            .unwrap();
    read_session_until(&client, "PID:");
    #[cfg(unix)]
    nix::sys::signal::kill(
        nix::unistd::Pid::from_raw(i32::try_from(selected.pid).unwrap()),
        nix::sys::signal::Signal::SIGKILL,
    )
    .unwrap();
    #[cfg(windows)]
    {
        forced_child.kill().unwrap();
        forced_child.wait().unwrap();
    }
    bounded_poll(
        || {
            !festerm_sessiond::daemon_generation_is_live(
                &registry,
                selected.pid,
                selected.created_at_unix_ms,
                &selected.endpoint,
            )
            .unwrap()
        },
        "forced daemon exit",
    );
    let lease = registry.join(format!(
        "lease-{}-{}",
        selected.pid, selected.created_at_unix_ms
    ));
    assert!(
        lease.exists(),
        "forced termination should leave an artifact for prune to remove"
    );
    let mut command = daemon_command(&executable, &runtime);
    command.arg("list");
    #[cfg(unix)]
    let output = run_start_command(command);
    #[cfg(windows)]
    let output = command.output().unwrap();
    assert_success("prune", &output);
    assert_generation_artifacts_removed(&registry, selected);
    let remaining = list_unattached_sessions_in(&registry).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].endpoint, sentinel.endpoint);
    let live =
        PersistentSession::resume_discovered_in(sentinel, &registry, noop_session_event_notifier())
            .unwrap();
    read_session_until(&live, "PID:");
    live.try_send_input(&test_input("unaffected")).unwrap();
    read_session_until(&live, "ALIVE:unaffected");
    drop(live);
    drop(client);
    kill_for_cleanup(&executable, &runtime, &sentinel.name).unwrap();
    assert_generation_artifacts_removed(&registry, sentinel);
    #[cfg(windows)]
    sentinel_child.wait().unwrap();
}

trait ClientStream: Read + Write {}
impl<T: Read + Write> ClientStream for T {}

struct ConnectedClient {
    snapshot: Terminal,
    stream: Box<dyn ClientStream>,
    pending: Vec<u8>,
}

impl Read for ConnectedClient {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.pending.is_empty() {
            let mut header = [0u8; 9];
            self.stream.read_exact(&mut header)?;
            if &header[..4] != b"FSO1" {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid daemon output frame",
                ));
            }
            let length = u32::from_be_bytes(header[5..9].try_into().unwrap()) as usize;
            let mut payload = vec![0; length];
            self.stream.read_exact(&mut payload)?;
            match header[4] {
                1 => self.pending = payload,
                2 | 5 => continue,
                3 => self.pending = STOLEN_NOTICE.to_vec(),
                4 => self.pending = EXITED_NOTICE.to_vec(),
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "unknown daemon output frame",
                    ))
                }
            }
        }
        let count = buf.len().min(self.pending.len());
        buf[..count].copy_from_slice(&self.pending[..count]);
        self.pending.drain(..count);
        Ok(count)
    }
}

impl Write for ConnectedClient {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

struct BatchCleanup {
    executable: PathBuf,
    runtime: PathBuf,
    names: Vec<String>,
}

impl Drop for BatchCleanup {
    fn drop(&mut self) {
        let mut errors = Vec::new();
        for name in &self.names {
            if let Err(error) = kill_for_cleanup(&self.executable, &self.runtime, name) {
                errors.push(error);
            }
        }
        finish_cleanup(&self.runtime, errors);
    }
}

fn finish_cleanup(root: &Path, mut errors: Vec<String>) {
    if errors.is_empty() {
        if let Err(error) = fs::remove_dir_all(root) {
            if error.kind() != io::ErrorKind::NotFound {
                errors.push(error.to_string());
            }
        }
    }
    if !errors.is_empty() {
        eprintln!(
            "cleanup incomplete; retained {}: {errors:?}",
            root.display()
        );
        assert!(
            std::thread::panicking(),
            "native cleanup failed: {errors:?}"
        );
    }
}

fn kill_for_cleanup(executable: &Path, runtime: &Path, name: &str) -> Result<(), String> {
    use std::process::Stdio;
    let mut child = daemon_command(executable, runtime)
        .args(["kill", "--name", name])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let output = child
                    .wait_with_output()
                    .map_err(|error| error.to_string())?;
                let message = String::from_utf8_lossy(&output.stderr);
                return if output.status.success() || message.contains("is not registered") {
                    Ok(())
                } else {
                    Err(format!("kill {name}: {message}"))
                };
            }
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("kill {name} exceeded cleanup deadline"));
            }
        }
    }
}

struct SessionCleanup {
    executable: PathBuf,
    runtime_root: PathBuf,
    name: String,
}

impl Drop for SessionCleanup {
    fn drop(&mut self) {
        let errors = kill_for_cleanup(&self.executable, &self.runtime_root, &self.name)
            .err()
            .into_iter()
            .collect();
        finish_cleanup(&self.runtime_root, errors);
    }
}

#[test]
#[ignore = "native daemon smoke; run through native-smoke.yml or the VM optional-validation mode"]
fn native_daemon_survives_launcher_and_supports_input_replay_and_takeover() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let suffix = format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let name = format!("native-{suffix}");
    let runtime_root = short_runtime_root(&suffix);
    fs::create_dir_all(&runtime_root).unwrap();
    let _cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime_root.clone(),
        name: name.clone(),
    };

    #[cfg(unix)]
    launch_session(&executable, &runtime_root, &name);
    #[cfg(windows)]
    let mut daemon = launch_session(&executable, &runtime_root, &name);
    eprintln!("sessiond-native phase=launched");

    let registry = runtime_root.join("festerm").join("sessiond");
    let registry_path = registry.join("registry.json");
    let endpoint = registry_endpoint(&registry_path, &name);
    let registry_document: serde_json::Value =
        serde_json::from_slice(&fs::read(&registry_path).unwrap()).unwrap();
    let record = &registry_document["sessions"][&name];
    assert_eq!(
        record["protocol_version"].as_u64(),
        Some(u64::from(festerm_sessiond::PROTOCOL_VERSION))
    );
    assert_native_permissions(&registry, &endpoint);

    let mut first = connect(&endpoint, registry_admission(&registry_path, &name, false));
    eprintln!("sessiond-native phase=first-connected");
    #[cfg(windows)]
    assert_windows_ready(&mut first);
    eprintln!("sessiond-native phase=initial-output");
    send_input(&mut first, &test_input("first-marker")).unwrap();
    eprintln!("sessiond-native phase=first-input-sent");
    assert_contains(&mut first, b"first-marker");
    eprintln!("sessiond-native phase=first-output");

    let mut second = connect(&endpoint, registry_admission(&registry_path, &name, true));
    eprintln!("sessiond-native phase=second-connected");
    assert_contains(&mut first, STOLEN_NOTICE);
    assert_eof(&mut first);
    assert!(terminal_contains(&second.snapshot, b"first-marker"));
    eprintln!("sessiond-native phase=takeover");

    send_input(&mut second, &test_input("second-marker")).unwrap();
    assert_contains(&mut second, b"second-marker");
    eprintln!("sessiond-native phase=second-output");

    let output = daemon_command(&executable, &runtime_root)
        .args(["kill", "--name", &name])
        .output()
        .unwrap();
    assert_success("kill", &output);
    eprintln!("sessiond-native phase=killed");
    let output = daemon_command(&executable, &runtime_root)
        .arg("list")
        .output()
        .unwrap();
    assert_success("list", &output);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        "no live sessions"
    );
    #[cfg(windows)]
    let _terminated_status = daemon.wait().unwrap();
}

#[test]
#[ignore = "native daemon smoke; run through native-smoke.yml or the VM optional-validation mode"]
fn native_daemon_snapshot_matches_fresh_terminal_after_large_output() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let suffix = format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let name = format!("native-snapshot-{suffix}");
    let runtime_root = short_runtime_root(&suffix);
    fs::create_dir_all(&runtime_root).unwrap();
    let _cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime_root.clone(),
        name: name.clone(),
    };

    let shell = pty_test_child(&executable);
    let scrollback_limit = 4 * 1024 * 1024usize;
    let repeat_count = 120_000usize;
    let repeat_text = "0123456789";
    // ConPTY enables focus reporting with mouse input. Request it explicitly
    // so the raw fixture and the PTY stream have the same mode on every platform.
    let prefix = b"\x1b[?1049h\x1b[?1000h\x1b[?1004h\x1b[?1006h\x1b[?2004h\x1b[HREADY:";
    let suffix_bytes = b"\x1b[3;5HEND";
    let start_marker = runtime_root.join("start-burst");
    let arguments = [
        format!("emit-bytes-hex:{}", hex_encode_bytes(prefix)),
        format!("wait-for-file:{}", start_marker.display()),
        format!("emit-repeat:{repeat_count}:{repeat_text}"),
        format!("emit-bytes-hex:{}", hex_encode_bytes(suffix_bytes)),
        "spin".to_owned(),
    ];
    let argument_refs: Vec<_> = arguments.iter().map(String::as_str).collect();

    #[cfg(unix)]
    launch_session_with_scrollback(
        &executable,
        &runtime_root,
        &name,
        &shell,
        &argument_refs,
        scrollback_limit,
    );
    #[cfg(windows)]
    let mut daemon = launch_session_with_scrollback(
        &executable,
        &runtime_root,
        &name,
        &shell,
        &argument_refs,
        scrollback_limit,
    );

    let registry = runtime_root
        .join(if cfg!(windows) { "fesTerm" } else { "festerm" })
        .join("sessiond");
    let endpoint = registry_endpoint(&registry.join("registry.json"), &name);

    let admission = registry_admission(&registry.join("registry.json"), &name, true);
    let (pid, generation) = (admission.pid, admission.generation);
    let mut first = connect(&endpoint, admission);
    #[cfg(windows)]
    assert_windows_ready(&mut first);
    #[cfg(unix)]
    if !terminal_contains(&first.snapshot, b"READY") {
        assert_contains(&mut first, b"READY");
    }
    bounded_poll(
        || {
            festerm_sessiond::list_running_sessions_in(&registry)
                .unwrap()
                .into_iter()
                .any(|entry| {
                    entry.session.pid == pid
                        && entry.session.created_at_unix_ms == generation
                        && entry.attached_by == Some(festerm_sessiond::AttachKind::Local)
                })
        },
        "small READY attachment adopted by exact fixture generation",
    );
    // Exercise recovery AFTER the burst, not candidate overflow during it.
    // The existing file gate adds no PTY input echo to the expected snapshot.
    drop(
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&start_marker)
            .unwrap(),
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut output = Vec::new();
    let mut buffer = [0u8; 4096];
    let mut end_seen = false;
    while !end_seen {
        assert!(
            std::time::Instant::now() < deadline,
            "large-output END deadline"
        );
        let count = first.read(&mut buffer).expect("live burst output");
        assert_ne!(count, 0, "live attachment ended before burst END");
        let scan_from = output.len().saturating_sub(2);
        output.extend_from_slice(&buffer[..count]);
        assert!(
            output.len() <= 2 * 1024 * 1024,
            "bounded fixture burst output"
        );
        end_seen = output[scan_from..].windows(3).any(|bytes| bytes == b"END");
    }
    // Keep the initial client alive: exactly one final takeover, after END.
    let client = connect(
        &endpoint,
        registry_admission(&registry.join("registry.json"), &name, true),
    );
    assert!(client.snapshot.modes().alternate_screen());
    assert_ne!(
        client.snapshot.modes().mouse_tracking(),
        MouseTrackingMode::None
    );
    assert!(client.snapshot.modes().sgr_mouse());
    assert!(client.snapshot.modes().focus_reporting());
    assert!(client.snapshot.modes().bracketed_paste());

    let mut expected = Terminal::with_scrollback_limit(
        festerm_core::Dimensions::new(80, 24).unwrap(),
        scrollback_limit,
    )
    .unwrap();
    expected.ingest(prefix);
    for _ in 0..repeat_count {
        expected.ingest(repeat_text.as_bytes());
    }
    expected.ingest(suffix_bytes);
    let expected = expected.recovery_clone();
    assert_eq!(client.snapshot, expected);

    let _ = daemon_command(&executable, &runtime_root)
        .args(["kill", "--name", &name])
        .output()
        .unwrap();
    #[cfg(windows)]
    let _ = daemon.wait();
    drop(client);
}

/// Regression test for the Windows handle-inheritance leak fixed alongside
/// this test: `connect_or_start` (crates/festerm-sessiond/src/lib.rs) spawns
/// `festerm-sessiond start` with a piped stderr and reads it via
/// `Command::output()`, which blocks until that pipe reaches EOF. Before the
/// fix, `run_start`'s own spawn of the detached "daemon" grandchild (which
/// redirects its own stdio to NUL) forced `bInheritHandles = TRUE`, which
/// duplicated the caller's inherited stderr-pipe write handle into that
/// long-lived, never-exiting daemon -- so the pipe never reached EOF and
/// `output()` hung forever.
///
/// The other test above deliberately manages the Windows daemon process
/// itself (spawning the "daemon" subcommand directly with all-NUL stdio) and
/// so never exercises this "start" + piped-stderr path at all. This test
/// exercises exactly that path, bounded by an explicit watchdog timeout so a
/// regression fails the test instead of hanging the test binary (and CI)
/// indefinitely the way it hung fesTerm's own UI thread.
#[cfg(windows)]
#[test]
#[ignore = "native daemon smoke; run through native-smoke.yml or the VM optional-validation mode"]
fn native_windows_packaged_helper_can_be_replaced_while_staged_daemon_remains_usable() {
    use std::{process::Stdio, thread};

    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let suffix = format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let name = format!("native-start-{suffix}");
    let runtime_root = short_runtime_root(&suffix);
    fs::create_dir_all(&runtime_root).unwrap();
    let package_directory = runtime_root.join("package");
    fs::create_dir(&package_directory).unwrap();
    let packaged_helper = package_directory.join("festerm-sessiond.exe");
    fs::copy(&executable, &packaged_helper).unwrap();
    let _cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime_root.clone(),
        name: name.clone(),
    };

    // Mirrors `connect_or_start`'s exact stdio configuration: stdin
    // discarded, stdout discarded, stderr piped and read to completion via
    // `output()` (which also waits for the child to exit).
    let mut command = daemon_command(&packaged_helper, &runtime_root);
    command
        .args(["start", "--name", &name, "--shell"])
        .arg(test_shell(&executable));
    for argument in test_shell_arguments() {
        command.arg("--arg").arg(argument);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let (result_tx, result_rx) = std::sync::mpsc::channel();
    let handle = thread::spawn(move || {
        let result = command.output();
        let _ = result_tx.send(());
        result
    });

    const HANG_TIMEOUT: Duration = Duration::from_secs(15);
    if result_rx.recv_timeout(HANG_TIMEOUT).is_err() {
        panic!(
            "festerm-sessiond start with piped stderr did not complete within {HANG_TIMEOUT:?}; \
             this is the leaked-handle hang this test guards against"
        );
    }
    let output = handle
        .join()
        .expect("the start command's watcher thread must not panic")
        .expect("spawning festerm-sessiond start must succeed");
    assert_success("start", &output);

    let registry = runtime_root.join("fesTerm").join("sessiond");
    let registry_document: serde_json::Value =
        serde_json::from_slice(&fs::read(registry.join("registry.json")).unwrap()).unwrap();
    let record = &registry_document["sessions"][&name];
    let helper_identity = record["helper_identity"].as_str().unwrap();
    assert_eq!(
        helper_identity,
        format!(
            "festerm-sessiond-{}-{}.exe",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::ARCH
        )
    );
    let staged_helper = registry
        .join("helpers")
        .join(
            Path::new(helper_identity)
                .file_stem()
                .expect("helper identity has a generation name"),
        )
        .join(helper_identity);
    assert!(
        staged_helper.is_file(),
        "the daemon helper must be staged in its generation directory: {}",
        staged_helper.display()
    );

    fs::remove_file(&packaged_helper)
        .expect("the package-owned helper must not be locked by the staged daemon");
    fs::copy(&executable, &packaged_helper)
        .expect("an installer must be able to replace the package-owned helper");

    let endpoint = record["socket"].as_str().unwrap();
    let mut client = connect(
        endpoint,
        Admission {
            pid: record["pid"].as_u64().unwrap() as u32,
            generation: u128::from(record["created_at_unix_ms"].as_u64().unwrap()),
            takeover: false,
        },
    );
    assert_windows_ready(&mut client);
    send_input(&mut client, &test_input("after-package-replacement")).unwrap();
    assert_contains(&mut client, b"after-package-replacement");
}

#[cfg(windows)]
#[test]
#[ignore = "native daemon smoke; run through native-smoke.yml or the VM optional-validation mode"]
fn native_windows_versioned_helper_installs_beside_a_live_legacy_daemon() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let suffix = format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let name = format!("legacy-upgrade-{suffix}");
    let runtime_root = short_runtime_root(&suffix);
    fs::create_dir_all(&runtime_root).unwrap();
    let package_directory = runtime_root.join("package");
    fs::create_dir(&package_directory).unwrap();
    let legacy_helper = package_directory.join("festerm-sessiond.exe");
    fs::copy(&executable, &legacy_helper).unwrap();
    let _cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime_root.clone(),
        name: name.clone(),
    };

    let mut legacy_daemon = launch_session_with(
        &legacy_helper,
        &runtime_root,
        &name,
        &test_shell(&executable),
        &test_shell_arguments(),
    );
    assert!(legacy_daemon.try_wait().unwrap().is_none());

    let versioned_helper = package_directory.join(format!(
        "festerm-sessiond-{}.exe",
        env!("CARGO_PKG_VERSION")
    ));
    fs::copy(&executable, &versioned_helper)
        .expect("a versioned helper must install without replacing the live legacy image");
    assert!(versioned_helper.is_file());

    let registry = runtime_root.join("fesTerm").join("sessiond");
    let endpoint = registry_endpoint(&registry.join("registry.json"), &name);
    let mut client = connect(
        &endpoint,
        registry_admission(&registry.join("registry.json"), &name, false),
    );
    assert_windows_ready(&mut client);
    send_input(&mut client, &test_input("after-side-by-side-install")).unwrap();
    assert_contains(&mut client, b"after-side-by-side-install");
}

/// Regression test for the Windows zombie daemon reported in September 2026.
///
/// A ConPTY keeps its pseudoconsole (and the `conhost` process behind it) open
/// for as long as the daemon holds the master handle, so the pseudoterminal
/// reader never reports end of file when the shell exits. The daemon used to
/// rely on that end of file alone, so when the shell exited it kept running
/// forever: it stayed in the registry, `process_alive` still reported it, and
/// the Launcher went on offering a session that could be attached but would
/// never respond again. Killing the daemon by hand was the only way out.
///
/// This test drives a shell that exits by itself and asserts that the daemon
/// notices, tells the client, exits, and deregisters.
#[test]
#[ignore = "native daemon smoke; run through native-smoke.yml or the VM optional-validation mode"]
fn native_daemon_exits_and_deregisters_when_its_shell_exits() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let suffix = format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let name = format!("native-exit-{suffix}");
    let runtime_root = short_runtime_root(&suffix);
    fs::create_dir_all(&runtime_root).unwrap();
    let _cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime_root.clone(),
        name: name.clone(),
    };

    let shell = exiting_test_shell(&executable);
    let arguments = exiting_test_shell_arguments();
    #[cfg(unix)]
    launch_session_with(&executable, &runtime_root, &name, &shell, &arguments);
    #[cfg(windows)]
    let mut daemon = launch_session_with(&executable, &runtime_root, &name, &shell, &arguments);

    let registry = runtime_root.join("festerm").join("sessiond");
    let endpoint = registry_endpoint(&registry.join("registry.json"), &name);
    let selected = festerm_sessiond::list_unattached_sessions_in(&registry)
        .unwrap()
        .into_iter()
        .find(|session| session.name == name)
        .unwrap();
    let identity = festerm_sessiond::NativeSessionIdentity {
        name: name.clone(),
        pid: selected.pid,
        created_at_unix_ms: selected.created_at_unix_ms,
        endpoint: endpoint.clone(),
    };
    let mut client = connect(
        &endpoint,
        registry_admission(&registry.join("registry.json"), &name, false),
    );
    #[cfg(windows)]
    assert_windows_ready(&mut client);

    // The shell consumes this line and exits.
    send_input(&mut client, &test_input("goodbye")).unwrap();
    assert_contains(&mut client, EXITED_NOTICE);
    drop(client);

    #[cfg(windows)]
    wait_for(
        Duration::from_secs(15),
        "the daemon did not exit after its shell exited",
        || daemon.try_wait().unwrap().is_some(),
    );

    wait_for(
        Duration::from_secs(15),
        "the exited session stayed in the registry, so the Launcher would keep offering it",
        || {
            let output = daemon_command(&executable, &runtime_root)
                .arg("list")
                .output()
                .unwrap();
            assert_success("list", &output);
            String::from_utf8(output.stdout).unwrap().trim() == "no live sessions"
        },
    );
    let history = festerm_sessiond::lifecycle::history(&registry, &identity).unwrap();
    assert!(history.iter().any(|entry| matches!(
        entry.event,
        festerm_sessiond::lifecycle::Event::ShellExited { code: 0 }
    )));
    assert!(!festerm_sessiond::lifecycle::unexpected_exit(&history));
}

/// A client that stops reading for a moment must not be disconnected.
///
/// The GUI drains session output on its frame loop, so a busy frame (or any
/// burst larger than the daemon's queue) briefly stops it reading the
/// transport. That is ordinary backpressure and has to slow the shell down,
/// not tear the session down: users saw an actively streaming session drop to
/// `Disconnected` in the middle of their work because the daemon abandoned a
/// client that was merely slow.
#[test]
#[ignore = "native daemon smoke; run through native-smoke.yml or the VM optional-validation mode"]
fn native_daemon_keeps_a_slow_client_through_a_large_output_burst() {
    let executable = PathBuf::from(env!("CARGO_BIN_EXE_festerm-sessiond"));
    let suffix = format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let name = format!("native-slow-{suffix}");
    let runtime_root = short_runtime_root(&suffix);
    fs::create_dir_all(&runtime_root).unwrap();
    let _cleanup = SessionCleanup {
        executable: executable.clone(),
        runtime_root: runtime_root.clone(),
        name: name.clone(),
    };

    let shell = flooding_test_shell(&executable);
    let arguments = flooding_test_shell_arguments();
    #[cfg(unix)]
    launch_session_with(&executable, &runtime_root, &name, &shell, &arguments);
    #[cfg(windows)]
    let mut daemon = launch_session_with(&executable, &runtime_root, &name, &shell, &arguments);

    let registry = runtime_root.join("festerm").join("sessiond");
    let endpoint = registry_endpoint(&registry.join("registry.json"), &name);
    let mut client = connect(
        &endpoint,
        registry_admission(&registry.join("registry.json"), &name, false),
    );
    #[cfg(windows)]
    assert_windows_ready(&mut client);

    // Release the burst, then stop reading for long enough to overrun every
    // buffer between the shell and this client.
    send_input(&mut client, &test_input("go")).unwrap();
    std::thread::sleep(Duration::from_secs(5));

    // The session must still be attached and still delivering the burst.
    assert_contains(&mut client, b"FLOOD-COMPLETE");

    // The test shell ends in `spin`, so the daemon only goes away when the
    // session is killed. Reap it here rather than leaving a zombie behind for
    // the rest of the suite.
    #[cfg(windows)]
    {
        drop(client);
        let _ = daemon_command(&executable, &runtime_root)
            .args(["kill", "--name", &name])
            .output();
        let _ = daemon.wait();
    }
}

fn wait_for(timeout: Duration, message: &str, mut condition: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if condition() {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "{message}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(unix)]
fn launch_session(executable: &Path, runtime_root: &Path, name: &str) {
    launch_session_with(
        executable,
        runtime_root,
        name,
        &test_shell(executable),
        &test_shell_arguments(),
    )
}

#[cfg(unix)]
fn launch_session_with(
    executable: &Path,
    runtime_root: &Path,
    name: &str,
    shell: &Path,
    arguments: &[&str],
) {
    launch_session_with_scrollback(
        executable,
        runtime_root,
        name,
        shell,
        arguments,
        festerm_core::DEFAULT_SCROLLBACK_LIMIT_BYTES,
    );
}

#[cfg(unix)]
fn launch_session_with_scrollback(
    executable: &Path,
    runtime_root: &Path,
    name: &str,
    shell: &Path,
    arguments: &[&str],
    scrollback_limit_bytes: usize,
) {
    let mut command = daemon_command(executable, runtime_root);
    command
        .args(["start", "--name", name, "--shell"])
        .arg(shell)
        .args([
            "--scrollback-limit-bytes",
            &scrollback_limit_bytes.to_string(),
        ]);
    for argument in arguments {
        command.arg("--arg").arg(argument);
    }
    let output = run_start_command(command);
    assert!(
        output.status.success(),
        "start failed: {}; startup journal: {:?}",
        String::from_utf8_lossy(&output.stderr),
        native_startup_evidence(runtime_root, name),
    );
}

/// Failure-only projection of the existing finite diagnostic journal. Opening
/// the validated private directory never creates/repairs it, and no registry,
/// shell arguments or terminal bytes enter this output.
#[cfg(unix)]
fn native_startup_evidence(
    runtime_root: &Path,
    name: &str,
) -> Option<Vec<festerm_sessiond::lifecycle::Entry>> {
    festerm_ssh::PersistentSessionName::new(name).ok()?;
    let directory = festerm_sessiond::private_storage::private_directory(
        &runtime_registry_root(runtime_root).join("lifecycle"),
        false,
    )
    .ok()?;
    let bytes = festerm_sessiond::private_storage::read_private(
        &directory,
        Path::new(&format!("{name}.json")),
        32 * 1024,
    )
    .ok()?;
    let entries: Vec<festerm_sessiond::lifecycle::Entry> = serde_json::from_slice(&bytes).ok()?;
    (entries.len() <= 64).then_some(entries)
}

#[cfg(unix)]
#[test]
fn native_startup_evidence_is_bounded_typed_and_read_only() {
    let runtime = short_runtime_root("startup-evidence");
    let registry = runtime_registry_root(&runtime);
    assert!(native_startup_evidence(&runtime, "public-startup").is_none());
    assert!(!registry.exists(), "missing evidence must not create state");
    festerm_sessiond::prepare_native_runtime(&registry).unwrap();
    festerm_sessiond::lifecycle::record_actor(
        &registry,
        "public-startup",
        7,
        11,
        festerm_sessiond::lifecycle::Event::Failure {
            stage: festerm_sessiond::lifecycle::FailureStage::ShellSpawn,
            os_code: Some(5),
            recovery: None,
            registration: None,
        },
    )
    .unwrap();
    let journal = registry.join("lifecycle/public-startup.json");
    let original = fs::read(&journal).unwrap();
    let evidence = native_startup_evidence(&runtime, "public-startup").unwrap();
    assert_eq!(evidence.len(), 1);
    assert_eq!(evidence[0].pid, 7);
    assert_eq!(evidence[0].generation, 11);
    assert!(matches!(
        evidence[0].event,
        festerm_sessiond::lifecycle::Event::Failure {
            stage: festerm_sessiond::lifecycle::FailureStage::ShellSpawn,
            ..
        }
    ));
    assert_eq!(fs::read(&journal).unwrap(), original);
    assert!(native_startup_evidence(&runtime, "../private-canary").is_none());
    fs::write(&journal, b"private-canary-argv-terminal-not-json").unwrap();
    assert!(native_startup_evidence(&runtime, "public-startup").is_none());
    fs::write(&journal, vec![b'x'; 32 * 1024 + 1]).unwrap();
    assert!(native_startup_evidence(&runtime, "public-startup").is_none());
    let oversized = serde_json::to_vec(&vec![evidence[0].clone(); 65]).unwrap();
    fs::write(&journal, oversized).unwrap();
    assert!(native_startup_evidence(&runtime, "public-startup").is_none());
    fs::remove_dir_all(runtime).unwrap();
}

fn run_start_command(mut command: Command) -> Output {
    let mut child = command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("native start deadline exceeded");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().unwrap()
}

#[cfg(windows)]
fn launch_session(executable: &Path, runtime_root: &Path, name: &str) -> std::process::Child {
    launch_session_with(
        executable,
        runtime_root,
        name,
        &test_shell(executable),
        &test_shell_arguments(),
    )
}

#[cfg(windows)]
fn launch_session_with(
    executable: &Path,
    runtime_root: &Path,
    name: &str,
    shell: &Path,
    arguments: &[&str],
) -> std::process::Child {
    launch_session_with_scrollback(
        executable,
        runtime_root,
        name,
        shell,
        arguments,
        festerm_core::DEFAULT_SCROLLBACK_LIMIT_BYTES,
    )
}

#[cfg(windows)]
fn launch_session_with_scrollback(
    executable: &Path,
    runtime_root: &Path,
    name: &str,
    shell: &Path,
    arguments: &[&str],
    scrollback_limit_bytes: usize,
) -> std::process::Child {
    use std::{process::Stdio, thread};

    let mut command = daemon_command(executable, runtime_root);
    command
        .args(["daemon", "--name", name, "--shell"])
        .arg(shell)
        .args([
            "--scrollback-limit-bytes",
            &scrollback_limit_bytes.to_string(),
        ]);
    for argument in arguments {
        command.arg("--arg").arg(argument);
    }
    let mut daemon = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let registry = runtime_root
        .join("fesTerm")
        .join("sessiond")
        .join("registry.json");
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        if fs::read(&registry)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .is_some_and(|value| value["sessions"].get(name).is_some())
        {
            return daemon;
        }
        assert!(
            daemon.try_wait().unwrap().is_none(),
            "daemon exited before registering"
        );
        assert!(
            std::time::Instant::now() < deadline,
            "daemon did not register within two seconds"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

fn daemon_command(executable: &Path, runtime_root: &Path) -> Command {
    let mut command = Command::new(executable);
    #[cfg(unix)]
    command.env("XDG_STATE_HOME", runtime_root);
    #[cfg(windows)]
    command.env("LOCALAPPDATA", runtime_root);
    command
}

fn native_test_runtime_leaf(pid: u32, index: usize, millis: u128) -> String {
    format!("f{pid:x}-{index:x}-{millis:x}")
}

#[cfg(unix)]
#[test]
fn native_test_runtime_leaf_fits_macos_ci_socket_paths() {
    let leaf = native_test_runtime_leaf(u32::MAX, 255, 9_999_999_999_999);
    let probe = PathBuf::from("/Users/runner/work/fesTerm/.f")
        .join(leaf)
        .join("festerm/sessiond/4294967295-9999999999999.sock");
    assert!(probe.as_os_str().as_encoded_bytes().len() < 104);
    std::os::unix::net::SocketAddr::from_pathname(probe).unwrap();
}

fn short_runtime_root(_suffix: &str) -> PathBuf {
    static NEXT_ROOT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let index = NEXT_ROOT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (base, leaf) = match std::env::var_os("FESTERM_SESSIOND_TEST_RUNTIME_ROOT") {
        Some(root) => (
            PathBuf::from(root),
            format!("{}-{index}", std::process::id()),
        ),
        None => {
            #[cfg(windows)]
            let base = std::env::temp_dir();
            #[cfg(unix)]
            let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .and_then(Path::parent)
                .and_then(Path::parent)
                .expect("crate lives under /Users/fes/src workspace during native tests")
                .join(".f");
            (
                base,
                native_test_runtime_leaf(
                    std::process::id(),
                    index,
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_millis(),
                ),
            )
        }
    };
    let root = base.join(leaf);
    #[cfg(unix)]
    {
        let probe = root.join(format!(
            "festerm/sessiond/{}-{}.sock",
            u32::MAX,
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        std::os::unix::net::SocketAddr::from_pathname(&probe).unwrap_or_else(|error| {
            panic!(
                "native test runtime {} cannot fit a generation socket ({} path bytes): {error}; set FESTERM_SESSIOND_TEST_RUNTIME_ROOT to a short private directory",
                root.display(), probe.as_os_str().as_encoded_bytes().len()
            )
        });
    }
    fs::create_dir_all(&base).expect("native test runtime base can be created");
    let mut builder = fs::DirBuilder::new();
    builder.recursive(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(&root)
        .expect("native test runtime must be a new owned directory");
    eprintln!("sessiond-native runtime={}", root.display());
    root
}

#[cfg(unix)]
fn test_shell(_daemon: &Path) -> PathBuf {
    PathBuf::from("/bin/cat")
}

#[cfg(windows)]
fn test_shell(daemon: &Path) -> PathBuf {
    pty_test_child(daemon)
}

/// The workspace's deterministic PTY child, which understands the `emit:` /
/// `read-line` / `emit-frames:` / `spin` protocol used by the flooding test.
///
/// It is an ordinary cross-platform binary, not a Windows-only helper; both
/// the Linux and macOS smoke jobs `cargo build --workspace` before running
/// this suite, so it sits next to the daemon on every platform.
fn pty_test_child(daemon: &Path) -> PathBuf {
    daemon
        .parent()
        .expect("daemon executable has a parent directory")
        .join(format!(
            "festerm-pty-test-child{}",
            std::env::consts::EXE_SUFFIX
        ))
}

#[cfg(unix)]
fn test_shell_arguments() -> Vec<&'static str> {
    Vec::new()
}

/// A shell that exits on its own once it has consumed a single line of input,
/// used to exercise the daemon's shell-exit shutdown path.
#[cfg(unix)]
fn exiting_test_shell(_daemon: &Path) -> PathBuf {
    PathBuf::from("/bin/sh")
}

#[cfg(unix)]
fn exiting_test_shell_arguments() -> Vec<&'static str> {
    vec!["-c", "read line; exit 0"]
}

#[cfg(windows)]
fn exiting_test_shell(daemon: &Path) -> PathBuf {
    test_shell(daemon)
}

#[cfg(windows)]
fn exiting_test_shell_arguments() -> Vec<&'static str> {
    vec!["emit:READY", "read-line", "exit:0"]
}

/// Waits for a line, then emits far more output than the daemon's client queue
/// and the transport buffers can hold before announcing completion.
///
/// These arguments are the PTY test child's protocol, not a shell's, so the
/// flooding test has to launch `pty_test_child` on every platform. `/bin/cat`
/// -- what `test_shell` hands the other Unix tests -- treats them as filenames
/// to open, fails to find them and exits immediately, which the daemon
/// correctly reports as "exited during startup".
fn flooding_test_shell(daemon: &Path) -> PathBuf {
    pty_test_child(daemon)
}

fn flooding_test_shell_arguments() -> Vec<&'static str> {
    vec![
        "emit:READY",
        "read-line",
        "emit-frames:20000:0",
        "emit:FLOOD-COMPLETE",
        "spin",
    ]
}

#[cfg(windows)]
fn test_shell_arguments() -> Vec<&'static str> {
    vec![
        "emit:READY",
        "read-line",
        "echo:INPUT",
        "read-line",
        "echo:INPUT",
        "spin",
    ]
}

/// Runs `child` with canonical echo disabled. Once a slow reader fills the PTY
/// output queue, macOS may drop echoed input and splice it into a child write,
/// so tests asserting exact child-output order must not depend on echo.
#[cfg(unix)]
fn without_terminal_echo(child: &Path, arguments: &[&str]) -> Vec<String> {
    let mut wrapped = vec![
        "-c".to_owned(),
        "stty -echo && exec \"$0\" \"$@\"".to_owned(),
        child.to_str().unwrap().to_owned(),
    ];
    wrapped.extend(arguments.iter().map(|argument| (*argument).to_owned()));
    wrapped
}

#[cfg(unix)]
fn test_input(marker: &str) -> Vec<u8> {
    format!("{marker}\n").into_bytes()
}

#[cfg(windows)]
fn test_input(marker: &str) -> Vec<u8> {
    format!("{marker}\r\n").into_bytes()
}

struct Admission {
    pid: u32,
    generation: u128,
    takeover: bool,
}

fn registry_admission(path: &Path, name: &str, takeover: bool) -> Admission {
    let registry: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let record = &registry["sessions"][name];
    Admission {
        pid: record["pid"].as_u64().unwrap() as u32,
        generation: u128::from(record["created_at_unix_ms"].as_u64().unwrap()),
        takeover,
    }
}

fn selected_admission(selected: &festerm_sessiond::UnattachedSession, takeover: bool) -> Admission {
    Admission {
        pid: selected.pid,
        generation: selected.created_at_unix_ms,
        takeover,
    }
}

// A protocol-3 daemon sends nothing until it has admitted the client.
fn admit(stream: &mut dyn ClientStream, admission: Admission) {
    let request = festerm_sessiond::encode_admission(
        admission.pid,
        admission.generation,
        admission.takeover,
        768 * 1024 * 1024,
    );
    stream.write_all(&request).unwrap();
    #[cfg(not(windows))]
    stream.flush().unwrap();
    let mut reply = [0u8];
    stream.read_exact(&mut reply).unwrap();
    assert_eq!(reply, [1], "daemon refused admission");
}

fn registry_endpoint(path: &Path, name: &str) -> String {
    let registry: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    registry["sessions"][name]["socket"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[derive(Clone)]
struct BridgeSelection {
    name: String,
    pid: u32,
    generation: u128,
    endpoint: String,
}

fn bridge_selection(runtime_root: &Path, name: &str) -> BridgeSelection {
    let registry = runtime_registry_root(runtime_root).join("registry.json");
    let document: serde_json::Value = serde_json::from_slice(&fs::read(registry).unwrap()).unwrap();
    let record = &document["sessions"][name];
    BridgeSelection {
        name: name.to_owned(),
        pid: record["pid"].as_u64().unwrap().try_into().unwrap(),
        generation: record["created_at_unix_ms"].as_u64().unwrap().into(),
        endpoint: record["socket"].as_str().unwrap().to_owned(),
    }
}

fn bridge_command(
    executable: &Path,
    runtime_root: &Path,
    selection: &BridgeSelection,
    omit_takeover: bool,
) -> Command {
    let mut command = daemon_command(executable, runtime_root);
    command.args([
        "bridge",
        "--name",
        &selection.name,
        "--pid",
        &selection.pid.to_string(),
        "--generation",
        &selection.generation.to_string(),
        "--protocol",
        &festerm_sessiond::PROTOCOL_VERSION.to_string(),
        "--snapshot-schema",
        &festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION.to_string(),
    ]);
    if !omit_takeover {
        command.arg("--allow-takeover");
    }
    command
}

fn spawn_bridge(
    executable: &Path,
    runtime_root: &Path,
    selection: &BridgeSelection,
) -> std::process::Child {
    bridge_command(executable, runtime_root, selection, false)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap()
}

#[cfg(unix)]
fn spawn_bridge_with_bounded_output(
    executable: &Path,
    runtime_root: &Path,
    selection: &BridgeSelection,
) -> (std::process::Child, UnixStream) {
    let (stdout, child_stdout) = UnixStream::pair().unwrap();
    stdout
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let child = bridge_command(executable, runtime_root, selection, false)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::from(std::os::fd::OwnedFd::from(
            child_stdout,
        )))
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    (child, stdout)
}

fn runtime_registry_root(runtime_root: &Path) -> PathBuf {
    runtime_root
        .join(if cfg!(windows) { "fesTerm" } else { "festerm" })
        .join("sessiond")
}

fn discovery_endpoint(registry: &Path, pid: u32, generation: u128) -> String {
    #[cfg(unix)]
    {
        registry
            .join(format!("{pid}-{generation}.sock"))
            .to_string_lossy()
            .into_owned()
    }
    #[cfg(windows)]
    {
        let _ = registry;
        format!(r"\\.\pipe\festerm-sessiond-{pid}-{generation}")
    }
}

fn create_discovery_endpoint(endpoint: &str) {
    #[cfg(unix)]
    {
        fs::write(endpoint, b"").unwrap();
    }
    #[cfg(windows)]
    {
        let _ = endpoint;
    }
}

fn lock_discovery_lease(registry: &Path, pid: u32, generation: u128) -> fs::File {
    let lease = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(registry.join(format!("lease-{pid}-{generation}")))
        .unwrap();
    lease.lock_exclusive().unwrap();
    lease
}

fn hex_encode_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn read_recovery_terminal(mut stream: &mut dyn ClientStream) -> Terminal {
    festerm_sessiond::read_attach_recovery_terminal(
        &mut stream,
        festerm_sessiond::PROTOCOL_VERSION,
        festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION,
        std::time::Instant::now() + Duration::from_secs(5),
    )
    .unwrap()
    .expect("current protocol carries a recovery snapshot")
}

fn read_bridge_snapshot(stream: &mut impl Read) -> Terminal {
    festerm_sessiond::read_attach_recovery_terminal(
        stream,
        festerm_sessiond::PROTOCOL_VERSION,
        festerm_sessiond::RECOVERY_SNAPSHOT_SCHEMA_VERSION,
        std::time::Instant::now() + Duration::from_secs(5),
    )
    .unwrap()
    .expect("current bridge carries a recovery snapshot")
}

fn write_resize_frame(stream: &mut impl Write, cols: u16, rows: u16) -> io::Result<()> {
    let payload: Vec<_> = [cols, rows, 0, 0]
        .into_iter()
        .flat_map(u16::to_be_bytes)
        .collect();
    write_bridge_client_frame(stream, 2, &payload)
}

fn acknowledge_bridge_recovery(stream: &mut impl Write) -> io::Result<()> {
    write_bridge_client_frame(stream, 4, &[])
}

fn write_bridge_client_frame(stream: &mut impl Write, kind: u8, payload: &[u8]) -> io::Result<()> {
    stream.write_all(FRAME_MAGIC)?;
    stream.write_all(&[kind])?;
    stream.write_all(&(payload.len() as u32).to_be_bytes())?;
    stream.write_all(payload)?;
    stream.flush()
}

fn read_bridge_frame(stream: &mut impl Read) -> (u8, Vec<u8>) {
    let mut header = [0u8; 9];
    stream.read_exact(&mut header).unwrap();
    assert_eq!(&header[..4], b"FSO1");
    let kind = header[4];
    let length = usize::try_from(u32::from_be_bytes(header[5..9].try_into().unwrap())).unwrap();
    assert!(length <= 64 * 1024);
    let mut payload = vec![0; length];
    stream.read_exact(&mut payload).unwrap();
    (kind, payload)
}

fn wait_for_bridge_ready(stream: &mut impl Read, snapshot: &mut Terminal) {
    for _ in 0..128 {
        if terminal_contains(snapshot, b"READY") {
            return;
        }
        let (kind, payload) = read_bridge_frame(stream);
        match kind {
            1 => snapshot.ingest(&payload),
            2 | 5 => {}
            _ => panic!("bridge ended before READY: frame kind {kind}"),
        }
    }
    assert!(
        terminal_contains(snapshot, b"READY"),
        "missing bridge READY"
    );
}

#[test]
fn bridge_ready_accepts_snapshot_and_fragmented_output() {
    let mut snapshot = Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap()).unwrap();
    snapshot.ingest(b"RE");
    let mut frames = io::Cursor::new(b"FSO1\x01\0\0\0\x01AFSO1\x01\0\0\0\x02DY");
    wait_for_bridge_ready(&mut frames, &mut snapshot);
    assert!(terminal_contains(&snapshot, b"READY"));
    wait_for_bridge_ready(&mut io::empty(), &mut snapshot);
}

fn read_bridge_frame_until(
    stream: &mut impl Read,
    mut accept: impl FnMut(u8, &[u8]) -> bool,
) -> Vec<u8> {
    let mut retained = Vec::new();
    for _ in 0..128 {
        let (kind, payload) = read_bridge_frame(stream);
        if kind == 1 {
            retained.extend_from_slice(&payload);
        }
        if accept(kind, &payload) || (kind == 1 && accept(kind, &retained)) {
            return if kind == 1 { retained } else { payload };
        }
    }
    panic!("expected bridge frame did not arrive");
}

fn validate_pending_marker_order(bytes: &[u8]) -> Result<(), String> {
    let markers = (0..96)
        .map(|index| format!("INPUT:pending-chunk-{index:02}"))
        .chain(std::iter::once("INPUT:before-candidate-adopts".to_owned()));
    let mut previous_end = 0;
    for marker in markers {
        // Match child output, not the terminal's ordinary input echo.
        let mut positions = bytes
            .windows(marker.len())
            .enumerate()
            .filter_map(|(offset, window)| (window == marker.as_bytes()).then_some(offset));
        let offset = positions
            .next()
            .ok_or_else(|| format!("missing {marker}"))?;
        if positions.next().is_some() {
            return Err(format!("duplicate {marker}"));
        }
        if offset < previous_end {
            return Err(format!("out-of-order {marker}"));
        }
        previous_end = offset + marker.len();
    }
    Ok(())
}

#[test]
fn pending_marker_order_accepts_ordered_child_output_amid_terminal_bytes() {
    let mut output = b"\x1b[?25l".to_vec();
    for index in 0..96 {
        output.extend_from_slice(
            format!("pending-chunk-{index:02}\r\nINPUT:pending-chunk-{index:02}\r\n").as_bytes(),
        );
    }
    output.extend_from_slice(b"\x1b[0mINPUT:before-candidate-adopts\r\n\x1b[?25h");
    assert_eq!(validate_pending_marker_order(&output), Ok(()));
}

#[test]
fn pending_marker_order_rejects_reordered_chunks_and_early_final_marker() {
    let ordered: Vec<_> = (0..96)
        .map(|index| format!("INPUT:pending-chunk-{index:02}\r\n"))
        .chain(std::iter::once(
            "INPUT:before-candidate-adopts\r\n".to_owned(),
        ))
        .collect();
    for pair in [(0, 1), (47, 48), (95, 96)] {
        let mut reordered = ordered.clone();
        reordered.swap(pair.0, pair.1);
        assert!(
            validate_pending_marker_order(reordered.concat().as_bytes())
                .unwrap_err()
                .starts_with("out-of-order"),
            "accepted swapped markers {pair:?}"
        );
    }
}

#[test]
fn pending_marker_order_rejects_duplicate_chunks_and_replayed_final_marker() {
    let mut output = (0..96)
        .map(|index| format!("INPUT:pending-chunk-{index:02}\r\n"))
        .collect::<String>();
    output.push_str("INPUT:before-candidate-adopts\r\n");
    for marker in [
        "INPUT:pending-chunk-00",
        "INPUT:pending-chunk-95",
        "INPUT:before-candidate-adopts",
    ] {
        let replayed = format!("{output}{marker}\r\n");
        assert_eq!(
            validate_pending_marker_order(replayed.as_bytes()),
            Err(format!("duplicate {marker}"))
        );
    }
}

#[test]
fn pending_marker_order_rejects_missing_chunks_and_missing_final_marker() {
    let ordered: Vec<_> = (0..96)
        .map(|index| format!("INPUT:pending-chunk-{index:02}"))
        .chain(std::iter::once("INPUT:before-candidate-adopts".to_owned()))
        .collect();
    for missing in [0, 47, 95, 96] {
        let mut incomplete = ordered.clone();
        let marker = incomplete.remove(missing);
        assert_eq!(
            validate_pending_marker_order(incomplete.join("\r\n").as_bytes()),
            Err(format!("missing {marker}"))
        );
    }
}

fn terminal_contains(terminal: &Terminal, expected: &[u8]) -> bool {
    let expected = String::from_utf8_lossy(expected);
    terminal_text(terminal).contains(expected.as_ref())
}

fn terminal_text(terminal: &Terminal) -> String {
    let mut text = String::new();
    if !terminal.modes().alternate_screen() {
        for row in 0..terminal.scrollback_stats().physical_rows() {
            for cell in terminal.scrollback_physical_row(row).into_iter().flatten() {
                text.push_str(cell.text());
            }
            text.push('\n');
        }
    }
    for row in 0..terminal.dimensions().rows() {
        for column in 0..terminal.dimensions().columns() {
            if let Some(cell) = terminal.cell_ref(column, row) {
                text.push_str(cell.text());
            }
        }
        text.push('\n');
    }
    text
}

fn connect_with_ready_snapshot(endpoint: &str, admission: &Admission) -> ConnectedClient {
    let fresh = || {
        connect(
            endpoint,
            Admission {
                pid: admission.pid,
                generation: admission.generation,
                takeover: admission.takeover,
            },
        )
    };
    let client = fresh();
    #[cfg(unix)]
    if !terminal_contains(&client.snapshot, b"READY") {
        let mut probe = client;
        assert_contains(&mut probe, b"READY");
        let attachment = || {
            festerm_sessiond::list_running_sessions_in(Path::new(endpoint).parent().unwrap())
                .ok()?
                .into_iter()
                .find(|session| {
                    session.session.pid == admission.pid
                        && session.session.created_at_unix_ms == admission.generation
                })
                .map(|session| session.attached_by)
        };
        bounded_poll(
            || attachment() == Some(Some(festerm_sessiond::AttachKind::Local)),
            "READY probe committed to exact fixture generation",
        );
        drop(probe);
        bounded_poll(
            || attachment() == Some(None),
            "READY probe detached from exact fixture generation",
        );
        return fresh();
    }
    client
}

#[cfg(unix)]
fn connect(endpoint: &str, admission: Admission) -> ConnectedClient {
    let stream = UnixStream::connect(endpoint).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut stream: Box<dyn ClientStream> = Box::new(stream);
    admit(&mut *stream, admission);
    let snapshot = read_recovery_terminal(&mut *stream);
    acknowledge_recovery(&mut *stream).unwrap();
    ConnectedClient {
        snapshot,
        stream,
        pending: Vec::new(),
    }
}

#[cfg(windows)]
fn connect(endpoint: &str, admission: Admission) -> ConnectedClient {
    // Bundled ConPTY spawns a separate OpenConsole.exe host process for the
    // child shell. On a cold GitHub Actions Windows runner, that host's own
    // startup (plus first-write scheduling for the test child's `READY`
    // marker) can comfortably exceed 2s, even though the daemon's own
    // accept/replay/forwarding path (verified via FESTERM_SESSIOND_TRACE_FILE
    // tracing) completes well within that window. Use a longer timeout here
    // so the test tolerates legitimate ConPTY/process startup latency instead
    // of racing it.
    let mut stream = festerm_windows_security::named_pipe::Pipe::connect(
        endpoint,
        Duration::from_secs(10),
        &std::sync::atomic::AtomicBool::new(false),
    )
    .unwrap();
    stream.set_read_timeout(Duration::from_secs(10));
    stream.set_write_timeout(Duration::from_secs(10));
    let mut stream: Box<dyn ClientStream> = Box::new(stream);
    admit(&mut *stream, admission);
    let snapshot = read_recovery_terminal(&mut *stream);
    acknowledge_recovery(&mut *stream).unwrap();
    ConnectedClient {
        snapshot,
        stream,
        pending: Vec::new(),
    }
}

fn acknowledge_recovery(stream: &mut dyn ClientStream) -> io::Result<()> {
    stream.write_all(FRAME_MAGIC)?;
    stream.write_all(&[4])?;
    stream.write_all(&0u32.to_be_bytes())?;
    #[cfg(not(windows))]
    stream.flush()?;
    Ok(())
}

fn send_input(stream: &mut dyn ClientStream, bytes: &[u8]) -> io::Result<()> {
    stream.write_all(FRAME_MAGIC)?;
    stream.write_all(&[FRAME_INPUT])?;
    stream.write_all(&(bytes.len() as u32).to_be_bytes())?;
    stream.write_all(bytes)?;
    #[cfg(not(windows))]
    stream.flush()?;
    Ok(())
}

#[cfg(windows)]
fn assert_windows_ready(stream: &mut ConnectedClient) {
    if terminal_contains(&stream.snapshot, b"READY") {
        return;
    }
    let mut received = Vec::new();
    let mut replied_through = 0;
    let mut buffer = [0u8; 4096];
    while !received.windows(5).any(|window| window == b"READY") {
        let count = stream.read(&mut buffer).unwrap();
        assert_ne!(count, 0, "stream closed before READY arrived");
        received.extend_from_slice(&buffer[..count]);
        reply_to_cursor_queries(&received, &mut replied_through, |reply| {
            send_input(stream, reply).unwrap()
        });
    }
}

#[cfg(any(windows, test))]
fn reply_to_cursor_queries(
    received: &[u8],
    replied_through: &mut usize,
    mut send: impl FnMut(&[u8]),
) {
    let query_count = received[*replied_through..]
        .windows(4)
        .filter(|sequence| *sequence == b"\x1b[6n")
        .count();
    for _ in 0..query_count {
        send(b"\x1b[1;1R");
    }
    *replied_through = received.len().saturating_sub(3);
}

#[test]
fn cursor_query_guard_replies_once_to_fragmented_queries() {
    let mut received = b"\x1b[6".to_vec();
    let mut replied = 0;
    let mut replies = Vec::new();
    reply_to_cursor_queries(&received, &mut replied, |reply| {
        replies.push(reply.to_vec())
    });
    assert!(replies.is_empty());
    received.extend_from_slice(b"nPID:42:END");
    reply_to_cursor_queries(&received, &mut replied, |reply| {
        replies.push(reply.to_vec())
    });
    reply_to_cursor_queries(&received, &mut replied, |reply| {
        replies.push(reply.to_vec())
    });
    assert_eq!(replies, vec![b"\x1b[1;1R".to_vec()]);
    received.extend_from_slice(b"\x1b[6n");
    reply_to_cursor_queries(&received, &mut replied, |reply| {
        replies.push(reply.to_vec())
    });
    assert_eq!(replies.len(), 2);
}

fn assert_contains(stream: &mut dyn ClientStream, expected: &[u8]) {
    let mut received = Vec::new();
    let mut buffer = [0u8; 4096];
    while !received
        .windows(expected.len())
        .any(|window| window == expected)
    {
        let count = stream.read(&mut buffer).unwrap_or_else(|error| {
            panic!(
                "reading until {:?} failed: {error}; received so far: {:?}",
                String::from_utf8_lossy(expected),
                String::from_utf8_lossy(&received)
            )
        });
        assert_ne!(count, 0, "stream closed before expected marker arrived");
        received.extend_from_slice(&buffer[..count]);
    }
}

fn assert_eof(stream: &mut dyn ClientStream) {
    let mut byte = [0u8; 1];
    match stream.read(&mut byte) {
        Ok(0) => {}
        Err(error) if is_eof_error(&error) => {}
        result => panic!("expected EOF after takeover, got {result:?}"),
    }
}

#[test]
fn framed_client_accepts_eof_after_stolen_notice() {
    let mut client = ConnectedClient {
        snapshot: Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap()).unwrap(),
        stream: Box::new(io::Cursor::new(b"FSO1\x03\0\0\0\0".to_vec())),
        pending: Vec::new(),
    };
    assert_contains(&mut client, STOLEN_NOTICE);
    assert_eof(&mut client);
    assert!(!is_eof_error(&io::Error::from(io::ErrorKind::TimedOut)));
    assert!(!is_eof_error(&io::Error::from(io::ErrorKind::InvalidData)));
}

#[cfg(unix)]
fn is_eof_error(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::UnexpectedEof
}

#[cfg(windows)]
fn is_eof_error(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::UnexpectedEof || matches!(error.raw_os_error(), Some(109 | 233))
}

#[cfg(unix)]
fn assert_native_permissions(registry: &Path, endpoint: &str) {
    assert_eq!(
        fs::metadata(registry).unwrap().permissions().mode() & 0o777,
        0o700
    );
    for path in [
        registry.join("registry.json"),
        registry.join("registry.lock"),
        PathBuf::from(endpoint),
        registry.join(format!(
            "lease-{}",
            Path::new(endpoint).file_stem().unwrap().to_string_lossy()
        )),
    ] {
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[cfg(windows)]
fn assert_native_permissions(_registry: &Path, _endpoint: &str) {}

fn assert_success(operation: &str, output: &Output) {
    assert!(
        output.status.success(),
        "{operation} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
