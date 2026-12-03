<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-1.1-flash", "sources": "cac3b6f8a6fa0f105b6bc8d4b5d242ca7d400d62035e31cedaca2c29710dc33a"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop integration owns native OS hooks, installation gates, and platform-specific smoke checks that connect the app to real machine events.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Packaging gate

Use for: Which packaged build is allowed to self-update, and what install gate is enforced?

- [`InstallationKind`](../../app/festerm/src/updates.rs) — Build marker that decides whether the app may install updates.
- [`UpdateController`](../../app/festerm/src/updates.rs) — Runs check/install state and worker transitions across the app lifecycle.

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — Rejects self-updating builds without a verification key.
- [`package_managers_can_check_but_cannot_install`](../../app/festerm/src/updates.rs) — Confirms package-managed installs are check-only.

Caveats:
- Developer builds disable checks by design.
- Package-managed installs can check but not install.
- Installability is keyed off the build marker, not runtime state.

## Native smoke

Use for: Does the app pass a live native-window PTY smoke test in CI or on demand?

- [`NativeWindowSmoke`](../../app/festerm/src/native_smoke.rs) — Real-window PTY smoke driver used in CI and explicit smoke runs.
- [`from_environment`](../../app/festerm/src/native_smoke.rs) — Reads smoke env, enforces one mode, and requires a result path before launch.

Evidence:
- [`os_input_smoke_never_passes_on_startup_output_alone`](../../app/festerm/src/native_smoke.rs) — Startup output alone does not satisfy the OS-input pass.
- [`smoke_mode_requires_an_explicit_environment_variable`](../../app/festerm/src/native_smoke.rs) — Exactly one smoke kind and result path are allowed at once.

Caveats:
- Exactly one smoke kind and result path may be active.
- This exercises the live PTY and window, not mocks.
- The smoke child path must exist before launch.

## macOS bridge

Use for: How do Finder opens and menu actions cross into the app?

- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — Maps AppKit menu actions to shared application commands.
- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — Buffers Finder file-open events until the app drains them.

Evidence:
- [`open_document_bridge_wake_callback_is_replaceable_and_clearable`](../../crates/festerm-macos-window/src/lib.rs) — Wake callback can be replaced without stale reentrancy.
- [`open_document_appleevent_descriptor_coerces_file_urls_to_paths`](../../crates/festerm-macos-window/src/lib.rs) — Finder file URLs are converted to bounded filesystem paths.

Caveats:
- Finder opens are buffered until the app drains them.
- The bridge emits commands; app policy decides semantics.
- Path conversion rejects non-file and oversized URLs.

## Wake monitors

Use for: Which resume events wake the app or count as a loss?

- [`WakeMonitor`](../../crates/festerm-linux-power/src/lib.rs) — Listens for logind PrepareForSleep(false) resume notifications.
- [`WakeMonitor`](../../crates/festerm-windows-power/src/lib.rs) — Listens for WM_POWERBROADCAST resume notifications on a hidden message-only window.

Evidence:
- [`only_resume_prepare_for_sleep_events_wake`](../../crates/festerm-linux-power/src/lib.rs) — Suspend is ignored; resume is the only wake edge.
- [`automatic_and_user_visible_resume_events_wake`](../../crates/festerm-windows-power/src/lib.rs) — Automatic and user-visible resume broadcasts wake the app.

Caveats:
- Resume counts as wake; suspend is intentionally ignored.
- Linux depends on logind and a compatible desktop session.
- Windows and Linux wake paths are separate and not interchangeable.
