<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-1.1-flash", "sources": "d3846a82c9bcde84a0fc4a75bd9bfb83169068bbecd2e8c6d179ebd2008ea3be"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop platform integration owns the native OS hooks, packaged-update gates, and live smoke checks that connect the app to real machine events.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Packaging gate

Use for: Which packaged build is allowed to self-update, and what install gate is enforced?

- [`InstallationKind`](../../app/festerm/src/updates.rs) — Build marker for developer, package-managed, and self-updating installs.
- [`UpdateController`](../../app/festerm/src/updates.rs) — Runs update checks, downloads, and install state across the app lifecycle.

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — A packaged build without a verification key cannot install self-updates.
- [`package_managers_can_check_but_cannot_install`](../../app/festerm/src/updates.rs) — Package-managed installs remain check-only even with a public key.

Caveats:
- Developer builds disable checks by design.
- Package-managed installs can check but not install.
- Installability is keyed off build metadata, not runtime state.

## Native smoke

Use for: Does the app pass a live native-window PTY smoke test in CI or on demand?

- [`NativeWindowSmoke`](../../app/festerm/src/native_smoke.rs) — Real-window PTY smoke driver used in CI and explicit smoke runs.
- [`from_environment`](../../app/festerm/src/native_smoke.rs) — Reads smoke env, enforces one mode, and requires a result path before launch.

Evidence:
- [`os_input_smoke_never_passes_on_startup_output_alone`](../../app/festerm/src/native_smoke.rs) — OS-input smoke requires real PTY input and focus, not startup text alone.
- [`smoke_mode_requires_an_explicit_environment_variable`](../../app/festerm/src/native_smoke.rs) — Exactly one smoke kind and result path pair are allowed.

Caveats:
- Exactly one smoke kind and result path may be active.
- This exercises the live PTY and window, not mocks.
- The smoke child path must exist before launch.

## macOS bridge

Use for: How do Finder opens and menu actions cross into the app?

- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — Maps AppKit menu actions to the app's shared semantic commands.
- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — Buffers Finder file-open events until the app drains them.

Evidence:
- [`open_document_bridge_wake_callback_is_replaceable_and_clearable`](../../crates/festerm-macos-window/src/lib.rs) — The callback can be replaced without stale reentrancy.
- [`open_document_appleevent_descriptor_coerces_file_urls_to_paths`](../../crates/festerm-macos-window/src/lib.rs) — Finder file URLs are converted to bounded filesystem paths.

Caveats:
- Finder opens are buffered until the app drains them.
- Menu commands are translated semantically; app policy decides behavior.
- File URLs are rejected when they are not file paths or exceed size limits.

## Wake monitors

Use for: Which resume events wake the app or count as a loss?

- [`WakeMonitor`](../../crates/festerm-linux-power/src/lib.rs) — Listens for logind PrepareForSleep(false) resume notifications.
- [`WakeMonitor`](../../crates/festerm-windows-power/src/lib.rs) — Listens for WM_POWERBROADCAST resume notifications on a hidden window.

Evidence:
- [`only_resume_prepare_for_sleep_events_wake`](../../crates/festerm-linux-power/src/lib.rs) — Suspend is ignored; resume is the only wake edge.
- [`automatic_and_user_visible_resume_events_wake`](../../crates/festerm-windows-power/src/lib.rs) — Automatic and user-visible resume broadcasts wake the app.

Caveats:
- Resume counts as wake; suspend is intentionally ignored.
- Linux depends on logind and a compatible desktop session.
- Windows and Linux wake paths are separate and not interchangeable.
