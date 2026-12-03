<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-1.1-flash", "sources": "d2c55935b0a380f1060a772a3e9c3db8d4a71c58ac07fb794bb60fbc753aeaed"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop platform integration owns native OS hooks, packaging gates, and live smoke checks that connect the app to host events, updates, and packaged desktop policy.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Packaging gate

Use for: Which packaged build is allowed to self-update, and what install gate is enforced?

- [`InstallationKind`](../../app/festerm/src/updates.rs) — Build marker that blocks install-only updates unless packaged for self-update.
- [`UpdateController`](../../app/festerm/src/updates.rs) — Checks for updates and enforces install policy for packaged builds.

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — Self-updating builds refuse installs without a verification key.
- [`package_managers_can_check_but_cannot_install`](../../app/festerm/src/updates.rs) — Managed installs stay check-only and never install.

Caveats:
- Developer builds disable checks by design.
- Installation kind is chosen at build time, not runtime.
- Package-managed installs may check but cannot install.

## Native smoke

Use for: Does the app pass a live native-window PTY smoke test in CI or on demand?

- [`NativeWindowSmoke`](../../app/festerm/src/native_smoke.rs) — Live PTY and native-window smoke driver for CI and direct smoke runs.
- [`from_environment`](../../app/festerm/src/native_smoke.rs) — Parses env, enforces single smoke mode, and resolves the result path.

Evidence:
- [`os_input_smoke_never_passes_on_startup_output_alone`](../../app/festerm/src/native_smoke.rs) — OS-input smoke requires real PTY input and focus, not startup text alone.
- [`smoke_mode_requires_an_explicit_environment_variable`](../../app/festerm/src/native_smoke.rs) — Exactly one smoke kind and result path pair is allowed.

Caveats:
- Only one smoke kind and result path may be active.
- The smoke child binary must exist before launch.
- This exercises the live PTY and window, not mocks.

## macOS open events

Use for: How do Finder opens and menu actions cross into the app?

- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — Maps AppKit menu actions to semantic app commands.
- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — Buffers Finder open-document events until the app drains them.

Evidence:
- [`open_document_bridge_wake_callback_is_replaceable_and_clearable`](../../crates/festerm-macos-window/src/lib.rs) — Callback replacement avoids stale reentrancy.
- [`open_document_appleevent_descriptor_coerces_file_urls_to_paths`](../../crates/festerm-macos-window/src/lib.rs) — Finder URLs are converted to bounded filesystem paths.

Caveats:
- Finder opens are buffered until the app drains them.
- Menu commands are translated semantically; app policy decides behavior.
- Non-file URLs and oversized paths are rejected.

## Wake monitors

Use for: Which resume events wake the app or count as a loss?

- [`WakeMonitor`](../../crates/festerm-linux-power/src/lib.rs) — Listens for logind resume notifications and invokes wake once per resume.
- [`WakeMonitor`](../../crates/festerm-windows-power/src/lib.rs) — Listens for resume broadcasts and invokes wake once per system resume.

Evidence:
- [`only_resume_prepare_for_sleep_events_wake`](../../crates/festerm-linux-power/src/lib.rs) — Linux treats resume as the only wake edge and ignores suspend.
- [`automatic_and_user_visible_resume_events_wake`](../../crates/festerm-windows-power/src/lib.rs) — Automatic and user-visible resumes wake the app.

Caveats:
- Resume is wake; suspend is intentionally ignored.
- Linux depends on systemd-logind and an active desktop session.
- Windows and Linux wake paths are separate and not interchangeable.
