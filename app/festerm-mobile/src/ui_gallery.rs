//! Review images of the actual mobile UI, never native iOS acceptance.
//! Only offline fixtures, navigation and synthetic trust/auth prompts are used: no sockets,
//! credentials, clipboard reads or personal filesystem resources.

use super::*;
use crate::files_fixture::{fixture_entry, transfer_rows, FixtureFs, FixtureTransfers};
use crate::model::{
    Capabilities, ChromeModel, ConnectionLine, DevTunnelChoices, ProfileKind, Reattachable,
    StaticSessions, SurfaceKind, SurfaceState, SurfaceSummary,
};
use egui_kittest::Harness;
use festerm_mobile_profiles::{RemoteSession, SshAuth, SshProfile};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, process::Command, sync::Arc, time::Duration};

fn git_fact(arguments: &[&str]) -> String {
    let output = Command::new("git")
        .args(arguments)
        .current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .output()
        .expect("git source attribution");
    assert!(output.status.success(), "git source attribution failed");
    String::from_utf8(output.stdout)
        .expect("UTF-8 git attribution")
        .trim()
        .to_owned()
}

const STATES: &[&str] = &[
    "profiles",
    "profiles-empty",
    "terminal",
    "terminal-devtunnel",
    "keyboard-hold",
    "keyboard-shell",
    "keyboard-symbols",
    "keyboard-preview",
    "sessions-sheet",
    "keys-panel",
    "keys-fkeys",
    "keys-symbols",
    "arrow-helper",
    "editor-new",
    "editor-devtunnel",
    "host-trust",
    "changed-host",
    "authentication",
    "disconnected",
    "editor-edit",
    "auth-key",
    "settings",
    "settings-diagnostics",
    "settings-diagnostics-details",
    "files",
    "files-transfers",
    "files-conflict",
    "unlock",
    "unlock-waiting",
    "unlock-failure",
    "unlock-unavailable",
    "unlock-passcode",
    "signin",
    "taken-over",
    "host-setup",
    "host-setup-linux",
    "host-script",
    "sessions",
    "terminal-menu",
    "terminal-tab-menu",
    "editor-sftp",
    "editor-error",
    "editor-delete",
    "auth-password",
    "auth-key-passphrase",
    "tunnel-rename",
    "tunnel-delete",
    "settings-bottom",
    "settings-lock-bottom",
    "recording-settings",
    "files-selected",
    "files-filter",
    "files-error",
    "files-connecting",
    "files-password",
    "files-host-trust",
    "files-options",
    "signin-loading",
    "signin-error",
    "host-setup-windows",
    "host-script-windows",
    "host-script-linux",
    "recording-consent",
    "recording-consent-bottom",
    "recording-message",
    "recording-library-empty",
    "recording-library-error",
    "recording-library-options",
    "recording-library-confirm",
    "recording-library-complete",
    "recording-export",
    "recording-library-incomplete",
    "recording-library-source-confirm",
    "recording-library-retry",
    "editor-field-menu",
    "editor-devtunnel-new",
    "settings-tunnel-accounts",
    "settings-legacy-setup",
    "tunnel-checking",
    "tunnel-attaching",
    "tunnel-host-verify",
    "tunnel-host-changed",
    "signin-copied",
    "signin-copy-failed",
    "signin-browser-failed",
];
const EXTRA_STATES: &[&str] = &[
    "terminal-close",
    "terminal-close-plain",
    "terminal-close-host",
    "recording-consent-sessions",
    "recording-consent-sessions-bottom",
    "recording-preparing",
    "recording-active",
    "recording-finalizing",
    "recording-export-preparing",
    "recording-export-progress",
    "recording-export-error",
    "recording-export-cancel-late",
    "recording-export-calculating",
    "recording-export-calculated",
    "recording-library-scanning",
    "recording-library-staging",
    "recording-library-staging-confirm",
    "recording-library-journal",
    "recording-library-journal-published",
    "recording-library-journal-confirm",
    "recording-library-retry-recovered",
];

#[cfg(all(feature = "host-clients", unix))]
const HOST_STATES: &[&str] = &[
    "hosts-before-discovery",
    "hosts-found",
    "hosts-sessions",
    "hosts-session-polish",
    "hosts-session-menu",
    "hosts-takeover",
    "hosts-unavailable",
    "hosts-unknown",
    "hosts-approval-unavailable",
    "hosts-timeout",
    "hosts-new",
    "hosts-save-session",
    "hosts-profile",
    "hosts-owner",
    "hosts-receipt",
    "hosts-import",
    "hosts-recovery",
    "hosts-originals",
    "hosts-forget-create",
    "hosts-forget-end",
    "hosts-end",
    "hosts-original-review",
    "hosts-working",
    "hosts-signed-out",
    "hosts-accounts-menu",
    "hosts-empty",
    "hosts-duplicate-names",
    "hosts-loading-sessions",
    "hosts-connecting-profile",
    "hosts-inventory-empty",
    "hosts-creation-off",
    "hosts-launch-review",
    "hosts-profile-host-choice",
    "hosts-use-host",
    "hosts-terminate",
];

/// Terminal screens with the transient Find & Connect result notice.
#[cfg(all(feature = "host-clients", unix))]
const HOST_NOTICE_STATES: &[&str] = &[
    "hosts-result-notice",
    "hosts-result-notice-resumed",
    "hosts-result-notice-recreated",
];

/// Host states also captured at the 320 × 568 small-phone viewport.
#[cfg(all(feature = "host-clients", unix))]
const HOST_NARROW_STATES: &[&str] = &[
    "hosts-sessions",
    "hosts-session-menu",
    "hosts-takeover",
    "hosts-terminate",
];

fn fixture_rows() -> Vec<model::Profile> {
    [
        ("prod-web", ProfileKind::Ssh, "web.example.net", "deploy"),
        ("build-box", ProfileKind::DevTunnel, "build-tunnel", "dev"),
        ("staging-db", ProfileKind::Ssh, "db.example.net", "ops"),
        (
            "release-files",
            ProfileKind::Sftp,
            "files.example.net",
            "ops",
        ),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (name, kind, host, user))| model::Profile {
        id: format!("fixture-{index}"),
        name: name.to_owned(),
        kind,
        detail: model::profile_detail(kind, host, user),
        last_used: None,
    })
    .collect()
}

fn fixture_ssh(auth: SshAuth, remote_session: RemoteSession) -> SshProfile {
    SshProfile {
        host: "web.example.net".to_owned(),
        port: 22,
        username: "deploy".to_owned(),
        auth,
        remote_session,
        recovery: Default::default(),
    }
}

fn fixture_spec() -> profiles::SessionSpec {
    profiles::SessionSpec {
        profile: None,
        name: "prod-web".to_owned(),
        ssh: fixture_ssh(
            SshAuth::Ask,
            RemoteSession::Tmux {
                name: "work".to_owned(),
            },
        ),
    }
}

fn fixture_sessions(current: u64) -> StaticSessions {
    let surface = |id, title: &str, kind, detail: &str, status: &str, state| SurfaceSummary {
        id,
        title: title.to_owned(),
        kind,
        detail: detail.to_owned(),
        state,
        status: status.to_owned(),
        current: id == current,
        unread: id == 2 && current != 2,
    };
    StaticSessions {
        surfaces: vec![
            surface(
                1,
                "prod-web",
                SurfaceKind::Ssh,
                "SSH · deploy@web.example.net",
                "Connected · tmux / work",
                SurfaceState::Connected,
            ),
            surface(
                2,
                "build-box",
                SurfaceKind::DevTunnel,
                "Dev Tunnel · build-tunnel",
                "Connected · tmux / build",
                SurfaceState::Connected,
            ),
            surface(
                3,
                "release-files",
                SurfaceKind::Files,
                "SFTP · ops@files.example.net",
                "Disconnected · history available",
                SurfaceState::Disconnected,
            ),
        ],
        reattachable: vec![Reattachable {
            title: "tmux / deploy".to_owned(),
            detail: "3 windows · last active 2h ago".to_owned(),
            host: "prod-web".to_owned(),
        }],
    }
}

fn fixture_files(rows: Vec<files::TransferRow>, ctx: &egui::Context) -> files::FilesSession {
    const DAY: i64 = 86_400;
    let base = 1_782_000_000;
    let remote = FixtureFs {
        kind: festerm_sftp::PaneKind::Remote,
        home: "/srv/app/releases",
        entries: vec![
            fixture_entry("current", true, 0, base),
            fixture_entry("previous", true, 0, base - DAY),
            fixture_entry("app-2.4.1.tar.gz", false, 38_400_000, base - 2 * DAY),
            fixture_entry("README.md", false, 4_200, base - 3 * DAY),
            fixture_entry("deploy.log", false, 182_000, base - 4 * DAY),
            fixture_entry("config.yaml", false, 2_100, base - 5 * DAY),
        ],
    };
    let local = FixtureFs {
        kind: festerm_sftp::PaneKind::Local,
        home: "",
        entries: vec![
            fixture_entry("Archive", true, 0, base),
            fixture_entry("release-notes.md", false, 6_100, base - DAY),
            fixture_entry("app-2.4.2.tar.gz", false, 38_900_000, base - 2 * DAY),
            fixture_entry("screenshot.png", false, 912_000, base - 6 * DAY),
        ],
    };
    let mut session = files::FilesSession::ready(
        "release-files".to_owned(),
        "SFTP · ops@files.example.net".to_owned(),
        files::Ready {
            remote_write: true,
            remote: Arc::new(remote),
            local: Arc::new(local),
            local_root: PathBuf::from("/nonexistent-festerm-gallery"),
            transfers: Arc::new(FixtureTransfers::new(rows)),
            start_dir: None,
            initial_remote_listing: None,
        },
        ctx,
    );
    // Listings load on a worker; wait so the capture is deterministic.
    for _ in 0..200 {
        session.poll(ctx);
        let loading = [session.remote.as_ref(), session.local.as_ref()]
            .into_iter()
            .flatten()
            .any(|pane| pane.loading());
        if !loading {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    session
}

fn fixture_terminal_text(lines: &[&str]) -> Terminal {
    let mut terminal = Terminal::with_scrollback_limit(
        Dimensions::new(48, 24).expect("fixed valid dimensions"),
        SCROLLBACK_LIMIT,
    )
    .expect("bounded fixture grid");
    for line in lines {
        terminal.ingest(line.as_bytes());
        terminal.ingest(b"\r\n");
    }
    terminal
}

fn configure(app: &mut MobileApp, state: &str) {
    app.caps = Capabilities::all();
    app.profiles = Some(profiles::testing::profiles());
    app.rows_override = Some(fixture_rows());
    let devtunnel = matches!(state, "terminal-devtunnel");
    app.sessions_override = Some(fixture_sessions(if devtunnel { 2 } else { 1 }));
    app.surface = Surface::Terminal;
    app.chrome_override = Some(if devtunnel {
        ChromeModel {
            title: "build-box".to_owned(),
            subtitle: "Dev Tunnel · host session".to_owned(),
            line: ConnectionLine {
                state: SurfaceState::Connected,
                label: "Connected".to_owned(),
                context: Some("tmux · build".to_owned()),
            },
        }
    } else {
        ChromeModel {
            title: "prod-web".to_owned(),
            subtitle: "SSH · deploy@web.example.net".to_owned(),
            line: ConnectionLine {
                state: SurfaceState::Connected,
                label: "Connected".to_owned(),
                context: Some("tmux · work".to_owned()),
            },
        }
    });
    app.terminal = fixture_terminal_text(&[
        "\x1b[32mdeploy@prod-web\x1b[0m:\x1b[34m~/app\x1b[0m$ git status",
        "On branch main",
        "Your branch is up to date with 'origin/main'.",
        "",
        "nothing to commit, working tree clean",
        "\x1b[32mdeploy@prod-web\x1b[0m:\x1b[34m~/app\x1b[0m$ systemctl status web",
        "\x1b[32m●\x1b[0m web.service - Web frontend",
        "     Active: \x1b[32mactive (running)\x1b[0m since Mon 09:14",
        "   Main PID: 2210 (node)",
        "\x1b[32mdeploy@prod-web\x1b[0m:\x1b[34m~/app\x1b[0m$ ",
    ]);
    match state {
        #[cfg(all(feature = "host-clients", unix))]
        state if HOST_NOTICE_STATES.contains(&state) => {
            app.fixture_ssh_tab(fixture_spec());
            app.tabs.last_mut().unwrap().host = true;
            app.chrome_override = Some(ChromeModel {
                title: "Lab shared".to_owned(),
                subtitle: "Dev Tunnel · Build Mac".to_owned(),
                line: ConnectionLine {
                    state: SurfaceState::Connected,
                    label: "Connected".to_owned(),
                    context: Some("persistent session".to_owned()),
                },
            });
            app.configure_host_notice_gallery(state);
        }
        #[cfg(all(feature = "host-clients", unix))]
        state if HOST_STATES.contains(&state) => app.configure_host_gallery(state),
        "keyboard-hold" | "keyboard-shell" | "keyboard-symbols" | "keyboard-preview"
        | "keyboard-hinge" => {
            if state == "keyboard-hinge" {
                // Surface Duo-style spanned window: two 540 pt screens, 34 pt hinge.
                app.terminal_keyboard.hinge = Some(terminal_keyboard::Hinge {
                    left: 540.0 / 1114.0,
                    right: 574.0 / 1114.0,
                });
            }
            app.select_keyboard(if matches!(state, "keyboard-shell" | "keyboard-hinge") {
                terminal_keyboard::KeyboardKind::ShellRow
            } else {
                terminal_keyboard::KeyboardKind::HoldSymbols
            });
            app.terminal_keyboard.symbols = state == "keyboard-symbols";
        }
        "profiles" => {
            app.surface = Surface::Tabs;
        }
        "profiles-empty" => {
            app.surface = Surface::Tabs;
            app.caps = Capabilities::default();
            app.rows_override = None;
            app.sessions_override = Some(StaticSessions::default());
        }
        "settings" => {
            app.surface = Surface::Tabs;
            app.shell.tab = shell::Tab::Settings;
        }
        "settings-diagnostics" | "settings-diagnostics-details" => {
            app.surface = Surface::Tabs;
            app.shell.tab = shell::Tab::Settings;
            app.shell.diagnostics_open = true;
        }
        "settings-bottom" | "recording-settings" => {
            app.surface = Surface::Tabs;
            app.shell.tab = shell::Tab::Settings;
            if state == "recording-settings" {
                app.shell.recording_settings_open = true;
                app.shell.recording_settings = Some(Default::default());
            }
        }
        "unlock"
        | "unlock-waiting"
        | "unlock-failure"
        | "unlock-unavailable"
        | "unlock-passcode"
        | "settings-lock"
        | "settings-lock-bottom" => {
            use festerm_ios_lock::{
                AppLock, AuthFailure, Availability, BiometryKind, FakeLocker, LockSettings,
                ManualClock,
            };
            let locker = FakeLocker::new(Availability::Available(BiometryKind::FaceId));
            let lock = AppLock::new(None, locker.clone(), Arc::new(ManualClock::new()), || {});
            lock.apply_settings(LockSettings {
                enabled: true,
                ..LockSettings::default()
            })
            .expect("fake locker can authenticate");
            if state.starts_with("unlock") {
                lock.lock_now();
                match state {
                    "unlock-waiting" | "unlock-passcode" => locker.set_deferred(true),
                    "unlock-failure" => locker.push_outcome(Err(AuthFailure::NotRecognized)),
                    "unlock-unavailable" => locker.push_outcome(Err(AuthFailure::Unavailable)),
                    _ => {}
                }
                if state == "unlock-passcode" {
                    lock.begin_passcode_unlock();
                }
            } else {
                app.surface = Surface::Tabs;
                app.shell.tab = shell::Tab::Settings;
            }
            app.lock = Some(app_lock::LockHost::new(lock, None));
        }
        "sessions-sheet" => app.shell.sessions_sheet = true,
        "sessions" => {
            app.surface = Surface::Tabs;
            app.shell.tab = shell::Tab::Sessions;
        }
        "terminal-tab-menu" => {
            app.open_local_tab();
            let id = app.active_tab.expect("offline tab");
            app.request_tab_menu(id);
        }
        "terminal-close" | "terminal-close-plain" | "terminal-close-host" => {
            let mut spec = fixture_spec();
            if state == "terminal-close-plain" {
                spec.ssh.remote_session = RemoteSession::Plain;
            }
            app.fixture_ssh_tab(spec);
            #[cfg(feature = "host-clients")]
            if state == "terminal-close-host" {
                app.tabs.last_mut().unwrap().host = true;
            }
            app.confirm_close = app.active_tab;
        }
        "keys-panel" => app.keys_panel.open = true,
        "keys-fkeys" => {
            app.keys_panel.open = true;
            app.keys_panel.tab = 1;
        }
        "keys-symbols" => {
            app.keys_panel.open = true;
            app.keys_panel.tab = 2;
        }
        "editor-new" => app.editor.open_new(),
        "editor-devtunnel" => {
            app.editor.open_new();
            app.editor.editing = Some("fixture-legacy-tunnel".to_owned());
            app.editor.kind_index = 1;
            app.editor.name = "build-box".to_owned();
            app.tunnel.preview_editor = true;
            app.editor.tunnel_name = "build-tunnel".to_owned();
            app.editor.take_over = true;
            app.editor.auto_reconnect = true;
            app.editor.tunnel = Some(DevTunnelChoices {
                account_login: Some("octo".to_owned()),
                tunnels: vec![
                    super::model::DevTunnelChoice {
                        locator: "build-tunnel.usa".to_owned(),
                        name: Some("build-tunnel".to_owned()),
                        description: Some("Build box".to_owned()),
                    },
                    super::model::DevTunnelChoice {
                        locator: "docs-tunnel.usa".to_owned(),
                        name: Some("docs-tunnel".to_owned()),
                        description: Some("Docs server".to_owned()),
                    },
                ],
                ..DevTunnelChoices::default()
            });
        }
        "host-trust" | "changed-host" | "authentication" => {
            *app.sink.live.connection.borrow_mut() = Some(live_ssh::prompt_fixture(
                state == "changed-host",
                state == "authentication",
            ));
            app.chrome_override = None;
            app.terminal = fixture_terminal_text(&["Connecting…"]);
        }
        "disconnected" => {
            app.fixture_ssh_tab(fixture_spec());
            *app.sink.live.connection.borrow_mut() = Some(live_ssh::disconnected_fixture());
            app.chrome_override = Some(ChromeModel {
                title: "prod-web".to_owned(),
                subtitle: "SSH · deploy@web.example.net".to_owned(),
                line: ConnectionLine {
                    state: SurfaceState::Disconnected,
                    label: "Connection lost".to_owned(),
                    context: Some("tmux · work".to_owned()),
                },
            });
        }
        "signin" => {
            app.editor.open_new();
            app.editor.kind_index = 1;
            app.editor.name = "build-box".to_owned();
            app.editor.take_over = true;
            app.editor.auto_reconnect = true;
            app.tunnel.preview_prompt = Some(festerm_mobile_tunnels::SignInPrompt {
                user_code: "ABCD-1234".to_owned(),
                verification_url: "https://github.com/login/device".to_owned(),
                expires_in: Duration::from_secs(900),
            });
        }
        "signin-loading" | "signin-error" => {
            app.editor.open_new();
            app.editor.kind_index = 1;
            app.tunnel.sign_in = Some(tunnel_link::SignInFlow {
                start: None,
                started: None,
                active: None,
                error: (state == "signin-error").then(|| {
                    "Synthetic sign-in declined or expired. No account was contacted.".to_owned()
                }),
                resume: tunnel_link::Resume::Nothing,
                expected: None,
                effects: tunnel_link::SignInEffects::default(),
            });
        }
        "signin-copied" | "signin-copy-failed" | "signin-browser-failed" => {
            app.surface = Surface::Tabs;
            app.tunnel.preview_prompt = Some(festerm_mobile_tunnels::SignInPrompt {
                user_code: "ABCD-1234".to_owned(),
                verification_url: "https://github.com/login/device".to_owned(),
                expires_in: Duration::from_secs(900),
            });
            app.tunnel.preview_effects = Some(tunnel_link::SignInEffects::preview(
                state != "signin-copy-failed",
                state != "signin-browser-failed",
            ));
        }
        "tunnel-checking" | "tunnel-attaching" | "tunnel-host-verify" | "tunnel-host-changed" => {
            use festerm_mobile_tunnels::{testing, HostTrust, TunnelDescription, TunnelError};
            let ctx = egui::Context::default();
            let directory = testing::FixedDirectory::new();
            let approved = festerm_tunnel_bridge::relay::host_fingerprint(testing::HOST_KEY)
                .expect("synthetic public host key");
            if state == "tunnel-host-changed" {
                *directory.host_key.lock().unwrap() = testing::OTHER_HOST_KEY.to_owned();
            }
            let host = directory.trusted_host();
            let description = |trust| TunnelDescription {
                locator: "build-tunnel.usa".to_owned(),
                fingerprint: festerm_tunnel_bridge::relay::host_fingerprint(&host.public_key)
                    .expect("synthetic public host key"),
                host: host.clone(),
                trust,
                sessions: Vec::new(),
            };
            let stage = match state {
                "tunnel-checking" => tunnel_link::ConnectStage::Describing(
                    tunnel_link::Job::parked(&ctx, Err(TunnelError::Cancelled)),
                ),
                "tunnel-attaching" => tunnel_link::ConnectStage::Attaching(
                    tunnel_link::Job::parked(&ctx, Err(TunnelError::Cancelled)),
                ),
                "tunnel-host-verify" => {
                    tunnel_link::ConnectStage::Verify(description(HostTrust::New))
                }
                _ => tunnel_link::ConnectStage::Verify(description(HostTrust::Changed {
                    approved_fingerprint: approved,
                })),
            };
            app.surface = Surface::Tabs;
            app.tunnel.preview_inert = true;
            app.tunnel.connect = Some(tunnel_link::ConnectFlow {
                spec: profiles::TunnelSpec {
                    profile: festerm_mobile_profiles::ProfileId::generate(),
                    name: "build-box".to_owned(),
                    account: None,
                    tunnel: "build-tunnel.usa".to_owned(),
                    session: None,
                    take_over: true,
                    auto_reconnect: true,
                },
                tab: None,
                client: festerm_mobile_tunnels::ClientId::default(),
                automatic: false,
                stage,
            });
        }
        "settings-tunnel-accounts" | "settings-legacy-setup" => {
            app.surface = Surface::Tabs;
            app.shell.tab = shell::Tab::Settings;
            if state == "settings-tunnel-accounts" {
                let store = app
                    .profiles
                    .as_ref()
                    .expect("fixture profiles")
                    .store_handle();
                for (user, login) in [(7, "sample-dev"), (8, "sample-ops")] {
                    festerm_mobile_tunnels::testing::seed_account(&store, user, login, false);
                }
            }
        }
        "editor-devtunnel-new" => {
            app.editor.open_new();
            app.editor.kind_index = 1;
        }
        "taken-over" => {
            app.fixture_ssh_tab(fixture_spec());
            if let Some(tab) = app.tabs.last_mut() {
                tab.tunnel = Some(profiles::TunnelSpec {
                    profile: festerm_mobile_profiles::ProfileId::generate(),
                    name: "build-box".to_owned(),
                    account: None,
                    tunnel: "build-tunnel".to_owned(),
                    session: None,
                    take_over: true,
                    auto_reconnect: true,
                });
                tab.spec = None;
            }
            *app.sink.live.connection.borrow_mut() = Some(live_ssh::taken_over_fixture());
            app.chrome_override = Some(ChromeModel {
                title: "build-box".to_owned(),
                subtitle: "Dev Tunnel · host session".to_owned(),
                line: ConnectionLine {
                    state: SurfaceState::Disconnected,
                    label: "Taken over by another device".to_owned(),
                    context: Some("host session".to_owned()),
                },
            });
        }
        "host-setup"
        | "host-setup-linux"
        | "host-script"
        | "host-setup-windows"
        | "host-script-windows"
        | "host-script-linux" => {
            app.editor.open_new();
            app.editor.kind_index = 1;
            app.editor.name = "build-box".to_owned();
            app.host_setup.open();
            app.host_setup.platform_index = if state.ends_with("-windows") {
                2
            } else if state.ends_with("-linux") {
                1
            } else {
                0
            };
            app.host_setup.install_dependencies = state == "host-setup-linux";
            app.host_setup.takeover = state != "host-setup-linux";
            app.host_setup.viewing = state.starts_with("host-script");
        }
        "editor-edit" | "editor-delete" => {
            let id = app
                .profiles
                .as_mut()
                .expect("fixture profiles")
                .save_ssh(
                    None,
                    "prod-web",
                    fixture_ssh(
                        SshAuth::Ask,
                        RemoteSession::Tmux {
                            name: "work".to_owned(),
                        },
                    ),
                )
                .expect("save fixture profile");
            app.edit_profile(&id);
            app.editor.confirm_delete = state == "editor-delete";
        }
        state if state.starts_with("files") => {
            app.fixture_ssh_tab(fixture_spec());
            let rows = if matches!(state, "files-transfers" | "files-conflict") {
                transfer_rows(state == "files-conflict")
            } else {
                Vec::new()
            };
            let ctx = egui::Context::default();
            let mut session = fixture_files(rows, &ctx);
            session.transfers_sheet = state == "files-transfers";
            if state == "files-selected" {
                session.remote.as_mut().unwrap().toggle("README.md");
                session.local.as_mut().unwrap().toggle("release-notes.md");
            }
            if state == "files-filter" {
                let pane = session.remote.as_mut().unwrap();
                pane.filter_open = true;
                pane.filter = "app".to_owned();
            }
            session.link = match state {
                "files-error" => files::Link::Failed(
                    "Synthetic connection loss; no server contacted.".to_owned(),
                ),
                "files-connecting" => files::Link::Connecting("Opening SFTP channel…".to_owned()),
                "files-password" => files::Link::Password {
                    target: "ops@files.example.net".to_owned(),
                    retry: true,
                },
                "files-host-trust" => files::Link::HostKey(model::HostVerification {
                    name: "release-files".to_owned(),
                    target: "files.example.net:22".to_owned(),
                    algorithm: "ssh-ed25519".to_owned(),
                    fingerprint: "SHA256:synthetic-review-only".to_owned(),
                    changed_from: None,
                }),
                _ => files::Link::Ready,
            };
            app.files = Some(Box::new(session));
            app.workspace = workspaces::Workspace::Files;
        }
        "auth-key" | "auth-password" | "auth-key-passphrase" => {
            app.editor.open_new();
            app.editor.host = "web.example.net".to_owned();
            app.editor.username = "deploy".to_owned();
            app.editor.auth_mode = forms::AuthMode::Key;
            app.editor.auth_sheet = true;
            app.editor.durable_credentials = true;
            if state == "auth-password" {
                app.editor.auth_mode = forms::AuthMode::Password;
            }
            app.editor.needs_passphrase = state == "auth-key-passphrase";
        }
        "editor-sftp" => {
            app.editor.open_new();
            app.editor.kind_index = 2;
            app.editor.name = "release-files".to_owned();
            app.editor.host = "files.example.net".to_owned();
            app.editor.username = "ops".to_owned();
            app.editor.start_dir = "/srv/app/releases".to_owned();
        }
        "editor-error" => {
            app.editor.open_new();
            app.editor.error = Some("Enter a host name before connecting.".to_owned());
        }
        "editor-field-menu" => {
            app.editor.open_new();
            app.editor.username = "synthetic-user".to_owned();
        }
        "tunnel-rename" | "tunnel-delete" => {
            configure(app, "editor-devtunnel");
            app.editor.tunnel_name = "build-tunnel.usa".to_owned();
            if state == "tunnel-rename" {
                app.editor.renaming_tunnel = Some("build-tunnel.usa".to_owned());
                app.editor.friendly_name_draft = "Build host".to_owned();
            } else {
                app.editor.confirm_delete_tunnel = true;
            }
        }
        state if state.starts_with("recording-") => app.configure_recording_gallery(state),
        _ => {}
    }
}

#[test]
#[ignore = "explicit screenshot generation requires a working headless wgpu adapter"]
fn capture_mobile_ui_gallery() {
    capture_gallery(
        STATES,
        &[
            ("phone", 390.0, 844.0, 0.35),
            ("tablet", 834.0, 1194.0, 0.30),
        ],
    );
}

#[test]
#[ignore = "explicit screenshot generation requires a working headless wgpu adapter"]
fn capture_files_viewport_review() {
    capture_gallery(
        &["files", "files-filter"],
        &[
            ("phone-small", 360.0, 640.0, 0.0),
            ("phone", 390.0, 844.0, 0.0),
            ("phone-large", 430.0, 932.0, 0.0),
            ("landscape", 844.0, 390.0, 0.0),
            ("tablet", 834.0, 1194.0, 0.0),
        ],
    );
}

#[cfg(all(feature = "host-clients", unix))]
#[test]
#[ignore = "explicit screenshot generation requires a working headless wgpu adapter"]
fn capture_host_client_ui_gallery() {
    let states: Vec<&str> = HOST_STATES
        .iter()
        .chain(HOST_NOTICE_STATES)
        .copied()
        .collect();
    capture_gallery(
        &states,
        &[("phone", 390.0, 844.0, 0.0), ("tablet", 834.0, 1194.0, 0.0)],
    );
}

#[cfg(all(feature = "host-clients", unix))]
#[test]
#[ignore = "explicit screenshot generation requires a working headless wgpu adapter"]
fn capture_host_narrow_ui_gallery() {
    capture_gallery(HOST_NARROW_STATES, &[("phone-narrow", 320.0, 568.0, 0.0)]);
}

#[cfg(all(feature = "host-clients", unix))]
#[test]
#[ignore = "headless PNG review only; no native or service acceptance"]
fn capture_host_workflow_ui_review() {
    capture_gallery(
        &[
            "hosts-found",
            "hosts-sessions",
            "hosts-new",
            "hosts-save-session",
        ],
        &[("phone", 390.0, 844.0, 0.0)],
    );
}

#[cfg(all(feature = "host-clients", unix))]
#[test]
#[ignore = "one actual host-detail widget review; no native acceptance"]
fn capture_host_detail_ui_review() {
    capture_gallery(
        &[
            "hosts-sessions",
            "hosts-session-polish",
            "hosts-session-menu",
            "hosts-takeover",
        ],
        &[("narrow", 280.0, 844.0, 0.0), ("phone", 390.0, 844.0, 0.0)],
    );
}

#[cfg(all(feature = "host-clients", unix))]
fn prepare_host_gallery(
    harness: &mut Harness<'_, MobileApp>,
    state: &str,
    width: f32,
    height: f32,
) {
    use egui_kittest::kittest::Queryable;

    harness.run_steps(3);
    if matches!(state, "hosts-owner" | "hosts-receipt") {
        harness
            .get_by_label(if state == "hosts-owner" {
                "Connect this device"
            } else {
                "Owner public key"
            })
            .click();
        harness.run_steps(3);
    }
    if matches!(
        state,
        "hosts-import"
            | "hosts-timeout"
            | "hosts-recovery"
            | "hosts-originals"
            | "hosts-forget-create"
            | "hosts-forget-end"
            | "hosts-end"
    ) {
        harness.get_by_label("Details & recovery").click();
        harness.run_steps(3);
        if state == "hosts-import" {
            scroll_gallery_to(harness, "Import public profiles", width, height);
            harness.get_by_label("Import public profiles").click();
            harness.run_steps(3);
        }
    }
    if state == "hosts-session-menu" {
        harness
            .get_by_label("Session options · Copilot Default — a long development session name")
            .click();
        harness.run_steps(3);
    }
    if state == "hosts-accounts-menu" {
        harness.get_by_role(egui::accesskit::Role::ComboBox).click();
        harness.run_steps(3);
    }
    let anchor = match state {
        "hosts-launch-review" => Some("Launch details"),
        "hosts-owner" => Some("Independent host fingerprint"),
        "hosts-receipt" => Some("Owner public key"),
        "hosts-import" => Some("I reviewed this public metadata"),
        "hosts-recovery" => Some("Review unfinished requests"),
        "hosts-timeout" => Some("The host didn’t respond in time."),
        "hosts-originals" => {
            Some("Synthetic public display only; no protected checkpoint or HOST action exists.")
        }
        "hosts-forget-create" | "hosts-forget-end" => Some("Clear saved retry?"),
        "hosts-end" => Some("Terminate Retained shell on Lab host?"),
        _ => None,
    };
    if let Some(label) = anchor {
        scroll_gallery_to(harness, label, width, height);
    }
}

fn scroll_gallery_to(harness: &mut Harness<'_, MobileApp>, label: &str, width: f32, height: f32) {
    use egui_kittest::kittest::{By, Queryable};

    let top = if label == "Independent host fingerprint" {
        harness
            .get(
                By::new()
                    .label(label)
                    .role(egui::accesskit::Role::TextInput),
            )
            .rect()
            .top()
    } else {
        harness.get_by_label(label).rect().top()
    };
    harness.event(egui::Event::PointerMoved(egui::pos2(
        width * 0.5,
        height * 0.5,
    )));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -(top - 96.0).max(0.0)),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
    });
    harness.run_steps(10);
}

#[cfg(all(feature = "host-clients", unix))]
#[test]
fn gallery_host_review_states_render_current_widgets_without_dispatch() {
    use egui_kittest::kittest::{By, NodeT, Queryable};

    for (width, height) in [(390.0, 844.0), (834.0, 1194.0), (320.0, 568.0)] {
        for &state in HOST_STATES {
            if height == 568.0 && !HOST_NARROW_STATES.contains(&state) {
                continue;
            }
            let mut app = MobileApp::new(Rc::new(Cell::new(Lifecycle {
                active: true,
                ..Default::default()
            })));
            configure(&mut app, state);
            let mut harness = Harness::builder()
                .with_size(egui::vec2(width, height))
                .build_ui_state(
                    |ui, app: &mut MobileApp| app.show_with_occlusion(ui, 0.0),
                    app,
                );
            prepare_host_gallery(&mut harness, state, width, height);
            match state {
                "hosts-owner" => {
                    harness.get(
                        By::new()
                            .label("Independent host fingerprint")
                            .role(egui::accesskit::Role::TextInput),
                    );
                }
                "hosts-receipt" => {
                    harness.get_by_label(
                        "I verified the fingerprint and approved this key on this host",
                    );
                }
                "hosts-unknown" => {
                    harness.get_by_label("Some session states are unknown.");
                }
                "hosts-approval-unavailable" => {
                    harness.get_by_label("Protected owner approval unavailable.");
                }
                "hosts-import" => {
                    harness.get_by_label("I reviewed this public metadata");
                    assert!(harness
                        .get_by_label("Import profiles")
                        .accesskit_node()
                        .is_disabled());
                }
                "hosts-recovery" => {
                    harness.get_by_label("Review unfinished requests");
                }
                "hosts-originals" => {
                    harness
                        .get_by_label("Review start request for Synthetic retained shell")
                        .click();
                    harness.run_steps(3);
                }
                "hosts-forget-create" | "hosts-forget-end" => {
                    harness
                        .get_by_label("Clear this saved retry from this device")
                        .click();
                    harness.run_steps(3);
                    assert!(harness
                        .get_by_label("Clear saved retry")
                        .accesskit_node()
                        .is_disabled());
                    harness
                        .get_all_by_label("Technical details")
                        .last()
                        .unwrap()
                        .click();
                    harness.run_steps(3);
                    assert_eq!(
                        harness
                            .query_all_by_label("Session ID: 00000000-0000-4000-8000-000000000007")
                            .count(),
                        1,
                        "opening the clear-retry details must leave the saved start details closed",
                    );
                }
                "hosts-end" => {
                    harness.get_by_label("Cancel");
                    harness.get_by_label("Terminate");
                }
                "hosts-working" => {
                    harness.get_by_label("Working…");
                }
                "hosts-signed-out" => {
                    harness.get_by_label("Sign in to GitHub").click();
                    harness.run_steps(2);
                    assert!(harness.state().tunnel.sign_in.is_none(), "{state}");
                }
                "hosts-accounts-menu" => {
                    harness.get_by_label("Manage accounts…");
                }
                "hosts-empty" => {
                    harness.get_by_label("No hosts found. Your saved profiles are unchanged.");
                }
                "hosts-duplicate-names" => {
                    harness.get_by_label("Expand Build Mac · festerm-build-mac-7f3a91c2.use");
                    harness.get_by_label("Expand Build Mac · festerm-build-mac-2b8d40e6.euw");
                }
                "hosts-loading-sessions" => {
                    harness.get_by_label("Loading shared sessions…");
                }
                "hosts-connecting-profile" => {
                    harness.get_by_label("Connecting saved profile…");
                }
                "hosts-inventory-empty" => {
                    harness.get_by_label("No running sessions shared by this host.");
                    harness.get_by_label("New host shell");
                    assert!(harness
                        .query_by_label("New shell creation is disabled by this host.")
                        .is_none());
                }
                "hosts-creation-off" => {
                    harness.get_by_label("New shell creation is disabled by this host.");
                    assert!(harness
                        .get_by_label("Start & Connect · Lab shared")
                        .accesskit_node()
                        .is_disabled());
                    assert!(harness.query_by_label("New host shell").is_none());
                }
                "hosts-launch-review" => {
                    harness.get_by_label("Launch details");
                    harness.get_by_label("Confirm this session and saved launch settings");
                }
                "hosts-profile-host-choice" => {
                    harness.get_by_label("Use saved host · Build Mac");
                    harness.get_by_label("Cancel host selection");
                }
                "hosts-use-host" => {
                    harness.get_by_label("Use this host");
                }
                "hosts-terminate" => {
                    harness.get_by_label(
                        "Terminate Copilot Default — a long development session name on Build Mac?",
                    );
                    harness.get_by_label("Cancel");
                    harness.get_by_label("Terminate");
                }
                _ => {}
            }
            assert!(!harness.output().shapes.is_empty(), "{state}");
            assert_eq!(harness.state().sink.diagnostics.byte_count, 0, "{state}");
            assert!(harness.state().tabs.is_empty(), "{state}");
        }
    }
    for (width, height) in [(390.0, 844.0), (834.0, 1194.0)] {
        for (&state, text) in HOST_NOTICE_STATES.iter().zip([
            "Started a new shell.",
            "Resumed the existing session.",
            "Previous session ended. Started a new shell.",
        ]) {
            let mut app = MobileApp::new(Rc::new(Cell::new(Lifecycle {
                active: true,
                ..Default::default()
            })));
            configure(&mut app, state);
            let mut harness = Harness::builder()
                .with_size(egui::vec2(width, height))
                .build_ui_state(
                    |ui, app: &mut MobileApp| app.show_with_occlusion(ui, 0.0),
                    app,
                );
            harness.run_steps(3);
            harness.get_by_label(text);
            assert_eq!(harness.state().tabs.len(), 1, "{state}");
            assert!(harness.state().tunnel.sign_in.is_none(), "{state}");
            assert_eq!(harness.state().sink.diagnostics.byte_count, 0, "{state}");
        }
    }
}

#[test]
fn gallery_surface_catalog_renders_without_native_services() {
    use egui_kittest::kittest::Queryable;
    for (width, height) in [(390.0, 844.0), (834.0, 1194.0)] {
        for &state in STATES.iter().chain(EXTRA_STATES) {
            let mut app = MobileApp::new(Rc::new(Cell::new(Lifecycle {
                active: true,
                ..Default::default()
            })));
            configure(&mut app, state);
            let mut harness = Harness::builder()
                .with_size(egui::vec2(width, height))
                .build_ui_state(
                    |ui, app: &mut MobileApp| app.show_with_occlusion(ui, 0.0),
                    app,
                );
            harness.run_steps(3);
            assert!(!harness.output().shapes.is_empty(), "{state}");
            assert_eq!(harness.state().sink.diagnostics.byte_count, 0, "{state}");
            if state.starts_with("recording-") {
                harness.state().recording_ui.assert_gallery_inert();
                assert!(harness
                    .state()
                    .sink
                    .live
                    .current_recording()
                    .unwrap()
                    .is_none());
                if matches!(
                    state,
                    "recording-active"
                        | "recording-export-progress"
                        | "recording-export-calculated"
                ) {
                    let label = match state {
                        "recording-active" => "Stop recording",
                        "recording-export-progress" => "Cancel export",
                        _ => "Export recording",
                    };
                    harness.get_all_by_label(label).last().unwrap().click();
                    harness.run_steps(2);
                    harness.state().recording_ui.assert_gallery_inert();
                    assert!(harness.state().recording_ui.status.is_none(), "{state}");
                }
            }
            match state {
                "tunnel-rename" => {
                    harness.get_by_label("Save friendly name");
                }
                "tunnel-delete" => {
                    harness.get_by_label("Tap again to delete build-tunnel.usa");
                }
                "recording-consent" => {
                    harness.get_by_label("Record terminal sessions");
                }
                "recording-library-confirm" => {
                    harness.get_by_label("Delete unused export options?");
                    harness.get_by_label("Delete options");
                }
                "recording-library-source-confirm" => {
                    harness.get_by_label("Delete saved recording?");
                    harness.get_by_label("Delete recording");
                }
                "recording-library-staging-confirm" => {
                    harness.get_by_label("Delete temporary videos?");
                    harness.get_by_label("Delete temporary videos");
                }
                "recording-library-journal-confirm" => {
                    harness.get_by_label("Dismiss export notice?");
                    harness.get_by_label("Dismiss notice");
                }
                "signin-copied" => {
                    harness.get_by_label("Code copied. Paste it into GitHub.");
                    harness.get_by_label("Browser opened.");
                }
                "signin-copy-failed" => {
                    harness.get_by_label("Could not copy. Enter the code above.");
                }
                "signin-browser-failed" => {
                    harness.get_by_label("Could not open browser. Try again.");
                }
                "tunnel-checking" | "tunnel-attaching" => {
                    harness.get_by_label(if state == "tunnel-checking" {
                        "Checking host…"
                    } else {
                        "Attaching…"
                    });
                    harness.get_all_by_label("Cancel").last().unwrap().click();
                    harness.run_steps(2);
                }
                "tunnel-host-verify" => {
                    harness.get_by_label("Verify this host");
                }
                "tunnel-host-changed" => {
                    harness.get_by_label("Host key changed");
                }
                #[cfg(feature = "host-clients")]
                "editor-devtunnel-new" => {
                    harness.get_by_label("Choose host & session");
                }
                _ => {}
            }
            if matches!(
                state,
                "signin-copied"
                    | "signin-copy-failed"
                    | "signin-browser-failed"
                    | "tunnel-checking"
                    | "tunnel-attaching"
                    | "tunnel-host-verify"
                    | "tunnel-host-changed"
                    | "settings-tunnel-accounts"
                    | "settings-legacy-setup"
            ) {
                // Previews never start sign-in, listing, attach or trust work.
                let app = harness.state();
                assert!(
                    app.tunnel.sign_in.is_none() && app.tunnel.list.is_none(),
                    "{state}"
                );
                assert!(app.notice.is_none() && app.tabs.is_empty(), "{state}");
                assert_eq!(
                    app.tunnel.connect.is_some(),
                    state.starts_with("tunnel-"),
                    "{state}"
                );
            }
        }
    }
}

#[test]
#[ignore = "explicit screenshot generation requires a working headless wgpu adapter"]
fn capture_split_keyboard_ui_gallery() {
    capture_gallery(
        &[
            "keyboard-hold",
            "keyboard-shell",
            "keyboard-symbols",
            "keyboard-hinge",
            "settings",
        ],
        &[
            ("tablet-landscape", 1194.0, 834.0, 0.0),
            ("dual-screen", 1114.0, 720.0, 0.0),
            ("phone", 390.0, 844.0, 0.0),
        ],
    );
}

#[test]
#[ignore = "explicit screenshot generation requires a working headless wgpu adapter"]
fn capture_close_ui_gallery() {
    capture_gallery(
        EXTRA_STATES,
        &[("phone", 390.0, 844.0, 0.0), ("tablet", 834.0, 1194.0, 0.0)],
    );
}

#[test]
#[ignore = "explicit screenshot generation requires a working headless wgpu adapter"]
fn capture_unlock_ui_gallery() {
    capture_gallery(
        &[
            "unlock",
            "unlock-waiting",
            "unlock-failure",
            "unlock-unavailable",
            "unlock-passcode",
        ],
        &[
            ("phone", 390.0, 844.0, 0.0),
            ("phone-narrow", 320.0, 568.0, 0.0),
            ("phone-short", 844.0, 390.0, 0.0),
            ("tablet", 834.0, 1194.0, 0.0),
        ],
    );
}

/// States whose spinner or progress clock never lets the frame loop go idle.
fn animated(state: &str) -> bool {
    state.starts_with("files-")
        || matches!(
            state,
            "recording-export-calculating"
                | "hosts-working"
                | "hosts-loading-sessions"
                | "hosts-connecting-profile"
        )
}

fn capture_gallery(states: &[&str], viewports: &[(&str, f32, f32, f32)]) {
    let output = PathBuf::from(
        std::env::var_os("FESTERM_MOBILE_UI_OUT")
            .expect("use scripts/capture-mobile-ui.py for fresh attributed output"),
    );
    // Never overwrite an earlier attempt, including a failed one.
    fs::create_dir(&output).expect("capture output must be new, with an existing parent");
    let source = git_fact(&["rev-parse", "HEAD"]);
    let dirty = !git_fact(&["status", "--porcelain", "--untracked-files=normal"]).is_empty();
    let mut images = Vec::new();
    for &(family, width, height, occlusion) in viewports {
        for &state in states {
            let state_occlusion = if state.starts_with("unlock")
                || state.starts_with("hosts-")
                || state.starts_with("files-")
                || state.starts_with("settings-")
                || state.starts_with("editor-")
                || state.starts_with("auth-")
                || state.starts_with("tunnel-")
                || state.starts_with("recording-")
                || matches!(
                    state,
                    "sessions" | "recording-settings" | "terminal-menu" | "terminal-tab-menu"
                )
                || matches!(
                    state,
                    "signin-copied"
                        | "signin-copy-failed"
                        | "signin-browser-failed"
                        | "disconnected"
                        | "profiles"
                        | "profiles-empty"
                        | "settings"
                        | "sessions-sheet"
                        | "editor-new"
                        | "editor-devtunnel"
                        | "host-trust"
                        | "changed-host"
                        | "editor-edit"
                        | "auth-key"
                        | "files"
                        | "files-transfers"
                        | "files-conflict"
                        | "unlock"
                        | "settings-lock"
                        | "host-setup"
                        | "host-setup-linux"
                        | "host-script"
                        | "keyboard-hold"
                        | "keyboard-shell"
                        | "keyboard-symbols"
                        | "keyboard-preview"
                        | "keyboard-hinge"
                ) {
                0.0
            } else {
                occlusion
            };
            let lifecycle = Rc::new(Cell::new(Lifecycle {
                active: true,
                ..Default::default()
            }));
            let mut app = MobileApp::new(lifecycle);
            configure(&mut app, state);
            let mut harness = Harness::builder()
                .with_size(egui::vec2(width, height))
                .build_ui_state(
                    move |ui, app: &mut MobileApp| app.show_with_occlusion(ui, state_occlusion),
                    app,
                );
            // Pin the presentation preference, not the native platform theme.
            harness.ctx.set_theme(egui::ThemePreference::Dark);
            harness
                .ctx
                .all_styles_mut(|style| style.visuals.text_cursor.blink = false);
            harness.remove_cursor();
            #[cfg(all(feature = "host-clients", unix))]
            if HOST_STATES.contains(&state) {
                prepare_host_gallery(&mut harness, state, width, height);
            }
            if state == "files-options" {
                use egui_kittest::kittest::Queryable;
                harness.run_steps(3);
                harness
                    .get_all_by_label("Sort and view options")
                    .next()
                    .unwrap()
                    .click();
            }
            if state == "terminal-menu" {
                use egui_kittest::kittest::Queryable;
                harness.run_steps(3);
                harness.get_by_label("More").click();
            }
            if state == "settings-diagnostics-details" {
                use egui_kittest::kittest::Queryable;
                harness.run_steps(3);
                harness.get_by_label("Technical details").click();
                harness.run_steps(3);
            }
            if matches!(state, "settings-tunnel-accounts" | "settings-legacy-setup") {
                use egui_kittest::kittest::Queryable;
                harness.run_steps(3);
                if state == "settings-legacy-setup" {
                    scroll_gallery_to(&mut harness, "Legacy tunnel setup", width, height);
                    harness.get_by_label("Legacy tunnel setup").click();
                    harness.run_steps(3);
                }
                scroll_gallery_to(
                    &mut harness,
                    if state == "settings-legacy-setup" {
                        "Copy host installer…"
                    } else {
                        "@sample-dev"
                    },
                    width,
                    height,
                );
            } else if state == "settings-lock-bottom" {
                // App lock sits mid-page in Security, so scroll its first
                // row to the top instead of past it to About.
                use egui_kittest::kittest::Queryable;
                harness.run_steps(3);
                let top = harness
                    .get_by_label(festerm_ios_lock::ui_model::PROTECT_LABEL)
                    .rect()
                    .top();
                harness.event(egui::Event::PointerMoved(egui::pos2(
                    width * 0.5,
                    height * 0.5,
                )));
                harness.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -(top - 96.0).max(0.0)),
                    modifiers: egui::Modifiers::NONE,
                    phase: egui::TouchPhase::Move,
                });
                harness.run_steps(10);
            } else if state.ends_with("-bottom")
                || matches!(
                    state,
                    "recording-export-calculating" | "recording-export-calculated"
                )
            {
                harness.run_steps(3);
                harness.event(egui::Event::PointerMoved(egui::pos2(
                    width * 0.5,
                    height * 0.5,
                )));
                harness.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -6000.0),
                    modifiers: egui::Modifiers::NONE,
                    phase: egui::TouchPhase::Move,
                });
                harness.run_steps(10);
            }
            // Live transfer rows request repaints for their progress clock.
            if state.starts_with("settings-diagnostics")
                || state.starts_with("host-setup")
                || animated(state)
            {
                harness.run_steps(3);
            } else {
                harness.run();
            }
            if state == "keyboard-preview" {
                use egui_kittest::kittest::Queryable;
                let position = harness.get_by_label("q").rect().center();
                harness.event(egui::Event::PointerMoved(position));
                harness.event(egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                });
                harness.step();
                assert_eq!(harness.state().sink.diagnostics.byte_count, 0);
            } else if state == "editor-field-menu" {
                use egui_kittest::kittest::Queryable;
                let position = harness.get_by_label("Username").rect().center();
                let time = harness.ctx.input(|input| input.time);
                for (elapsed, phase, pressed) in [
                    (0.02, egui::TouchPhase::Start, true),
                    (0.72, egui::TouchPhase::Move, true),
                    (0.74, egui::TouchPhase::End, false),
                ] {
                    harness.input_mut().time = Some(time + elapsed);
                    harness.event(egui::Event::Touch {
                        device_id: egui::TouchDeviceId(1),
                        id: egui::TouchId(1),
                        phase,
                        pos: position,
                        force: None,
                    });
                    harness.event(egui::Event::PointerMoved(position));
                    if phase != egui::TouchPhase::Move {
                        harness.event(egui::Event::PointerButton {
                            pos: position,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                    harness.step();
                }
                harness.run_steps(3);
                harness.get_by_label("Select All").click();
                harness.run_steps(3);
                harness.get_by_label("Copy");
            } else if state == "arrow-helper" {
                let origin = harness
                    .state()
                    .view
                    .diagnostics()
                    .grid_rect
                    .unwrap()
                    .center();
                let time = harness.ctx.input(|input| input.time);
                for (elapsed, phase, position) in [
                    (0.01, egui::TouchPhase::Start, origin),
                    (0.51, egui::TouchPhase::Move, origin),
                    (
                        0.52,
                        egui::TouchPhase::Move,
                        origin + egui::vec2(0.0, -90.0),
                    ),
                ] {
                    harness.input_mut().time = Some(time + elapsed);
                    harness.event(egui::Event::Touch {
                        device_id: egui::TouchDeviceId(1),
                        id: egui::TouchId(1),
                        phase,
                        pos: position,
                        force: None,
                    });
                    harness.step();
                }
                assert_eq!(
                    harness.state().gestures.helper(),
                    Some(Some(terminal_gesture::Direction::Up))
                );
                // Keep the contact held for the image. Running to idle would
                // continue the real repeat scheduler rather than settle.
                harness.remove_cursor();
                harness.step();
            } else {
                harness.remove_cursor();
                if animated(state) {
                    harness.run_steps(3);
                } else {
                    harness.run();
                }
            }
            // Geometry comes from the actual painted card frames, including
            // baseline comparisons; it does not infer height from constants.
            fn card_geometry(shape: &egui::Shape, rects: &mut Vec<[f32; 4]>) {
                match shape {
                    egui::Shape::Vec(shapes) => {
                        for shape in shapes {
                            card_geometry(shape, rects);
                        }
                    }
                    egui::Shape::Rect(shape)
                        if shape.fill == crate::theme::color::SURFACE
                            && shape.corner_radius == crate::theme::card_radius() =>
                    {
                        rects.push([
                            shape.rect.left(),
                            shape.rect.top(),
                            shape.rect.width(),
                            shape.rect.height(),
                        ]);
                    }
                    _ => {}
                }
            }
            let mut painted_card_rects = Vec::new();
            for shape in &harness.output().shapes {
                card_geometry(&shape.shape, &mut painted_card_rects);
            }
            let image = harness.render().expect("headless mobile rendering");
            let filename = format!("{family}-{state}.png");
            let path = output.join(&filename);
            image.save(&path).expect("save mobile review PNG");
            let hash: String = Sha256::digest(fs::read(&path).expect("read PNG"))
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            images.push(serde_json::json!({
                "image": filename,
                "state": state,
                "viewport_class": family,
                "logical_size": [width, height],
                "painted_card_rects_xywh": painted_card_rects,
                "pixel_size": [image.width(), image.height()],
                "simulated_keyboard_occlusion_fraction": state_occlusion,
                "native_keyboard_rendered": false,
                "sha256": hash,
            }));
        }
    }
    fs::write(
        output.join("manifest.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "schema_version": 1,
            "capture_method": "egui_kittest headless wgpu; actual MobileApp widgets",
            "source_commit": source,
            "source_dirty": dirty,
            "host_os": std::env::consts::OS,
            "native_ios": false,
            "native_validation": "not-run",
            "fixture": "repository-owned offline shell screens, terminal chrome, editors, synthetic hold/drag, retired-session and trust/auth prompts; no SSH worker",
            "presentation": "Dark preference; nonblinking cursor; no system keyboard pixels",
            "images": images,
        }))
        .expect("serialize mobile capture manifest"),
    )
    .expect("save mobile capture manifest");
}

#[test]
fn dev_tunnel_host_session_field_keeps_the_keyboard_up() {
    use egui_kittest::kittest::{By, Queryable};
    let lifecycle = Rc::new(Cell::new(Lifecycle {
        active: true,
        ..Default::default()
    }));
    let mut app = MobileApp::new(lifecycle);
    configure(&mut app, "editor-devtunnel");
    let occlusion = Rc::new(Cell::new(0.0_f32));
    let shared = Rc::clone(&occlusion);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(390.0, 844.0))
        .build_ui_state(
            move |ui, app: &mut MobileApp| app.show_with_occlusion(ui, shared.get()),
            app,
        );
    harness.run_steps(3);
    harness
        .get(By::new().predicate(|node| node.placeholder() == Some("Host session")))
        .click();
    let mut log = Vec::new();
    for step in 0..12 {
        harness.step();
        let ime = harness.output().platform_output.ime;
        log.push((
            step,
            occlusion.get(),
            ime.map(|ime| ime.should_interrupt_composition),
            harness.ctx.memory(|memory| memory.focused()),
        ));
        // UIKit reports the docked keyboard once the IME is allowed.
        occlusion.set(if ime.is_some() { 0.36 } else { 0.0 });
    }
    let focused: Vec<_> = log.iter().map(|entry| entry.3).collect();
    assert!(
        log.iter().skip(1).all(|entry| entry.2 == Some(false))
            && focused.windows(2).all(|pair| pair[0] == pair[1]),
        "keyboard must stay up: {log:#?}"
    );
    let field = harness
        .get(By::new().predicate(|node| node.placeholder() == Some("Host session")))
        .rect();
    assert!(
        field.bottom() <= 844.0 * (1.0 - 0.36),
        "the focused field scrolls above the keyboard: {field:?}"
    );
}

fn placeholder(text: &'static str) -> egui_kittest::kittest::By<'static> {
    egui_kittest::kittest::By::new().predicate(move |node| node.placeholder() == Some(text))
}

struct FieldTouch {
    harness: Harness<'static, MobileApp>,
    occlusion: Rc<Cell<f32>>,
    time: f64,
    username_at: egui::Pos2,
}

impl FieldTouch {
    fn editor() -> Self {
        let lifecycle = Rc::new(Cell::new(Lifecycle {
            active: true,
            ..Default::default()
        }));
        let mut app = MobileApp::new(lifecycle);
        configure(&mut app, "editor-new");
        let occlusion = Rc::new(Cell::new(0.0_f32));
        let shared = Rc::clone(&occlusion);
        let mut harness = Harness::builder()
            .with_size(egui::vec2(390.0, 844.0))
            .build_ui_state(
                move |ui, app: &mut MobileApp| app.show_with_occlusion(ui, shared.get()),
                app,
            );
        harness.run_steps(3);
        let time = harness.ctx.input(|input| input.time);
        let username_at = {
            use egui_kittest::kittest::Queryable;
            harness.get(placeholder("dev")).rect().center()
        };
        Self {
            harness,
            occlusion,
            time,
            username_at,
        }
    }

    fn frame(&mut self, events: Vec<egui::Event>, dt: f64) {
        self.time += dt;
        self.harness.input_mut().time = Some(self.time);
        for event in events {
            self.harness.event(event);
        }
        self.harness.step();
        let ime = self.harness.output().platform_output.ime.is_some();
        self.occlusion.set(if ime { 0.36 } else { 0.0 });
    }

    fn center(&self, by: egui_kittest::kittest::By<'_>) -> egui::Pos2 {
        use egui_kittest::kittest::Queryable;
        self.harness.get(by).rect().center()
    }

    fn touch(&mut self, pos: egui::Pos2, hold: f64) {
        self.touch_path(&[pos], hold);
    }

    /// Presses at `path[0]`, holds, slides through the rest, then lifts.
    fn touch_path(&mut self, path: &[egui::Pos2], hold: f64) {
        let touch = |phase, pos| egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(1),
            phase,
            pos,
            force: None,
        };
        let press = |pressed, pos| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let start = path[0];
        self.frame(
            vec![
                touch(egui::TouchPhase::Start, start),
                egui::Event::PointerMoved(start),
                press(true, start),
            ],
            0.02,
        );
        let mut held = 0.0;
        while held < hold {
            self.frame(vec![], 0.1);
            held += 0.1;
        }
        for pos in &path[1..] {
            self.frame(
                vec![
                    touch(egui::TouchPhase::Move, *pos),
                    egui::Event::PointerMoved(*pos),
                ],
                0.03,
            );
        }
        let end = *path.last().expect("a touch has a position");
        self.frame(
            vec![
                touch(egui::TouchPhase::End, end),
                press(false, end),
                egui::Event::PointerGone,
            ],
            0.02,
        );
        for _ in 0..3 {
            self.frame(vec![], 0.02);
        }
    }

    fn caret(&self) -> Option<std::ops::Range<usize>> {
        let field = self.harness.ctx.memory(|memory| memory.focused())?;
        let range = egui::TextEdit::load_state(&self.harness.ctx, field)?
            .cursor
            .char_range()?
            .as_sorted_char_range();
        Some(range.start.0..range.end.0)
    }

    fn long_press_username(&mut self) {
        self.touch(self.username_at, 0.7);
    }

    fn tap_menu(&mut self, label: &'static str) {
        let item = self.center(egui_kittest::kittest::By::new().label(label));
        self.touch(item, 0.0);
    }

    fn has_menu(&self, label: &str) -> bool {
        use egui_kittest::kittest::{By, Queryable};
        self.harness.query(By::new().label(label)).is_some()
    }

    fn keyboard_up(&self) -> bool {
        self.harness.output().platform_output.ime.is_some()
            && self.harness.ctx.memory(|memory| memory.focused()).is_some()
    }

    fn username(&self) -> &str {
        &self.harness.state().editor.username
    }
}

#[test]
fn long_pressing_a_form_field_offers_paste_and_keeps_the_keyboard() {
    let mut rig = FieldTouch::editor();
    assert!(!rig.has_menu("Paste"));
    rig.long_press_username();
    assert!(rig.has_menu("Paste"), "a held field offers its edit menu");
    assert!(
        !rig.has_menu("Select All"),
        "nothing to select in an empty field"
    );
    assert!(
        rig.keyboard_up(),
        "the held field takes focus and its keyboard"
    );

    super::set_test_clipboard(Some("fes\nlabs"));
    rig.tap_menu("Paste");
    assert_eq!(
        rig.username(),
        "fes labs",
        "single-line paste flattens newlines"
    );
    assert!(!rig.has_menu("Paste"), "choosing an item closes the menu");
    assert!(
        rig.keyboard_up(),
        "tapping the menu must not drop the keyboard"
    );

    rig.long_press_username();
    assert!(rig.has_menu("Select All"));
    rig.tap_menu("Select All");
    assert!(rig.has_menu("Copy"), "a selection offers Copy");
    assert!(rig.has_menu("Cut"));
    super::set_test_clipboard(Some("root"));
    rig.tap_menu("Paste");
    assert_eq!(
        rig.username(),
        "root",
        "pasting over a selection replaces it"
    );
    super::set_test_clipboard(None);
}

#[test]
fn a_quick_tap_or_drag_on_a_form_field_does_not_open_the_edit_menu() {
    let mut rig = FieldTouch::editor();
    let field = rig.username_at;
    rig.touch(field, 0.2);
    assert!(!rig.has_menu("Paste"), "a tap only focuses the field");
    assert!(rig.keyboard_up());

    rig.long_press_username();
    assert!(rig.has_menu("Paste"));
    rig.touch(field + egui::vec2(0.0, 120.0), 0.0);
    assert!(
        !rig.has_menu("Paste"),
        "pressing outside dismisses the menu"
    );
}

#[test]
fn holding_then_sliding_on_a_form_field_moves_its_caret_without_selecting() {
    let mut rig = FieldTouch::editor();
    let field = {
        use egui_kittest::kittest::Queryable;
        rig.harness.get(placeholder("dev")).rect()
    };
    rig.harness.state_mut().editor.username = "festerm".to_owned();
    let end_of_text = rig.username_at;
    rig.touch(end_of_text, 0.2);
    assert_eq!(
        rig.caret(),
        Some(7..7),
        "a tap past the text puts the caret at its end"
    );

    let start_of_text = egui::pos2(field.left() + 14.0, field.center().y);
    let path: Vec<egui::Pos2> = (0..=6)
        .map(|step| end_of_text.lerp(start_of_text, step as f32 / 6.0))
        // A finger drifting off the row still steers the caret sideways.
        .chain([start_of_text + egui::vec2(0.0, 60.0)])
        .collect();
    rig.touch_path(&path, 0.7);
    assert_eq!(
        rig.caret(),
        Some(0..0),
        "the held finger carries a caret, not a selection"
    );
    assert!(
        !rig.has_menu("Paste"),
        "a moved hold does not open the menu"
    );
    assert!(rig.keyboard_up());
    assert_eq!(rig.username(), "festerm");
}

#[test]
fn native_keyboard_edits_reach_the_focused_form_field_in_order() {
    use festerm_ios_window::{FieldDocument, FieldInput};
    type Field = (String, Vec<FieldInput>, Option<FieldDocument>);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(390.0, 200.0))
        .build_ui_state(
            |ui, (text, inputs, document): &mut Field| {
                super::apply_field_input(ui.ctx(), std::mem::take(inputs));
                let response = crate::widgets::form_field(
                    ui,
                    [ui.available_width(), 48.0],
                    "field",
                    egui::TextEdit::singleline(text),
                    false,
                );
                if ui.ctx().memory(|memory| memory.focused()).is_none() {
                    response.request_focus();
                }
                *document = crate::widgets::take_field_document(ui.ctx());
            },
            ("abc".to_owned(), Vec::new(), None),
        );
    harness.run_steps(2);
    let document = harness
        .state()
        .2
        .clone()
        .expect("the focused field is published");
    assert_eq!(document.text, "abc");
    assert_eq!(document.selection, 3..3);
    assert_eq!(document.carets.len(), 4);
    assert!(document.carets.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(!document.secure);

    let mut send = |inputs: Vec<FieldInput>| {
        harness.state_mut().1 = inputs;
        harness.run_steps(1);
        let (text, _, document) = harness.state();
        (
            text.clone(),
            document.as_ref().map(|document| document.selection.clone()),
        )
    };
    assert_eq!(
        send(vec![
            FieldInput::Select(1..1),
            FieldInput::Insert("X".into())
        ]),
        ("aXbc".to_owned(), Some(2..2)),
        "a trackpad move lands before the typed text"
    );
    assert_eq!(
        send(vec![FieldInput::DeleteBackward]),
        ("abc".to_owned(), Some(1..1))
    );
    assert_eq!(
        send(vec![FieldInput::Preedit {
            text: "k".into(),
            selected: 1..1,
        }])
        .0,
        "akbc"
    );
    assert_eq!(
        send(vec![FieldInput::Commit("か".into())]),
        ("aかbc".to_owned(), Some(2..2)),
        "a commit replaces the marked text"
    );
    assert_eq!(send(vec![FieldInput::Select(0..4)]).1, Some(0..4));
}

#[test]
fn a_password_field_menu_pastes_but_never_offers_copy_or_cut() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(390.0, 400.0))
        .build_ui_state(
            |ui, password: &mut String| {
                super::apply_field_edit(ui.ctx());
                ui.add_space(120.0);
                crate::widgets::form_field(
                    ui,
                    [ui.available_width(), 48.0],
                    "password",
                    egui::TextEdit::singleline(password)
                        .password(true)
                        .sensitive(true)
                        .hint_text("Password"),
                    true,
                );
            },
            "hunter2".to_owned(),
        );
    harness.run_steps(2);
    let mut time = harness.ctx.input(|input| input.time);
    let mut touch = |harness: &mut Harness<'_, String>, pos: egui::Pos2, hold: f64| {
        let finger = |phase| egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(1),
            phase,
            pos,
            force: None,
        };
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut step = |harness: &mut Harness<'_, String>, events: Vec<egui::Event>, dt: f64| {
            time += dt;
            harness.input_mut().time = Some(time);
            for event in events {
                harness.event(event);
            }
            harness.step();
        };
        step(
            harness,
            vec![
                finger(egui::TouchPhase::Start),
                egui::Event::PointerMoved(pos),
                button(true),
            ],
            0.02,
        );
        let mut held = 0.0;
        while held < hold {
            step(harness, vec![], 0.1);
            held += 0.1;
        }
        step(
            harness,
            vec![
                finger(egui::TouchPhase::End),
                button(false),
                egui::Event::PointerGone,
            ],
            0.02,
        );
        for _ in 0..3 {
            step(harness, vec![], 0.02);
        }
    };
    let at = |harness: &Harness<'_, String>, by: egui_kittest::kittest::By<'_>| {
        use egui_kittest::kittest::Queryable;
        harness.get(by).rect().center()
    };
    let has = |harness: &Harness<'_, String>, label: &str| {
        use egui_kittest::kittest::{By, Queryable};
        harness.query(By::new().label(label)).is_some()
    };
    let field = at(
        &harness,
        egui_kittest::kittest::By::new().predicate(|node| {
            matches!(
                node.role(),
                egui::accesskit::Role::PasswordInput | egui::accesskit::Role::TextInput
            )
        }),
    );
    touch(&mut harness, field, 0.7);
    let select_all = at(
        &harness,
        egui_kittest::kittest::By::new().label("Select All"),
    );
    touch(&mut harness, select_all, 0.0);
    assert!(has(&harness, "Paste"));
    assert!(
        !has(&harness, "Copy") && !has(&harness, "Cut"),
        "secrets stay put"
    );
    super::set_test_clipboard(Some("s3cret"));
    let paste = at(&harness, egui_kittest::kittest::By::new().label("Paste"));
    touch(&mut harness, paste, 0.0);
    super::set_test_clipboard(None);
    assert_eq!(harness.state(), "s3cret");
}
