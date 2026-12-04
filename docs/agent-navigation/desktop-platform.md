<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-1.1-flash", "sources": "662fd90874864854817fd2679504141844cd706ce0f9deb867510d50e3747bbf"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop platform integration owns packaged-update policy, native OS hooks, and resume wake detection for the desktop app.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Packaging gate

Use for: Which packaged build is allowed to self-update and how install policy is enforced?

- [`main`](../../app/festerm/build.rs) — Build script emits INSTALLATION_KIND and update key markers for packaged builds.
- [`InstallationKind`](../../app/festerm/src/updates.rs) — Compile-time install mode distinguishes developer, package-managed, and self-updating builds.
- [`UpdateController`](../../app/festerm/src/updates.rs) — Constructs the backend and refuses installs outside self-updating builds.

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — Self-updating builds refuse install without a verification key.
- [`package_managers_can_check_but_cannot_install`](../../app/festerm/src/updates.rs) — Package-managed installs can check but never install.

Caveats:
- Developer builds disable checks by design.
- Installation kind is chosen at compile time and is not runtime-switchable.
- Package-managed installs may check but cannot install.

## Native smoke

Use for: Does the app pass a live native-window PTY smoke test in CI or on demand?

- [`NativeWindowSmoke`](../../app/festerm/src/native_smoke.rs) — Runs the real PTY and native viewport smoke flow in the app event loop.
- [`from_environment`](../../app/festerm/src/native_smoke.rs) — Parses the smoke env and validates exactly one active mode and result path.
- [`test_child_path`](../../app/festerm/src/native_smoke.rs) — Locates the child PTY fixture that the live smoke flow must launch.

Evidence:
- [`os_input_smoke_never_passes_on_startup_output_alone`](../../app/festerm/src/native_smoke.rs) — OS-input smoke requires PTY input and focus, not startup text alone.
- [`smoke_mode_requires_an_explicit_environment_variable`](../../app/festerm/src/native_smoke.rs) — Exactly one smoke kind and result path pair is allowed.

Caveats:
- Only one smoke kind and result path may be active.
- The child test binary must exist before launch.
- This exercises the live PTY and window, not mocks.

## macOS open events

Use for: How do Finder opens and menu actions cross from native OS hooks into the app?

- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — Semantic AppKit menu actions translated for app policy.
- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — Buffers Finder open-document events until the app drains them.
- [`register_ui_wake_callback`](../../crates/festerm-macos-window/src/lib.rs) — Replaces the wake callback without stale reentrancy.

Evidence:
- [`open_document_bridge_wake_callback_is_replaceable_and_clearable`](../../crates/festerm-macos-window/src/lib.rs) — Callback replacement avoids stale wake calls and stale reentrancy.
- [`open_document_appleevent_descriptor_coerces_file_urls_to_paths`](../../crates/festerm-macos-window/src/lib.rs) — Finder file URLs are converted to bounded filesystem paths.

Caveats:
- Finder opens are buffered until the app drains them.
- Menu commands are translated semantically; app policy decides behavior.
- Non-file URLs and oversized paths are rejected.

## Wake monitors

Use for: Which resume events wake the app or count as a loss?

- [`WakeMonitor`](../../crates/festerm-linux-power/src/lib.rs) — Listens for logind resume notifications and invokes wake once per resume.
- [`WakeMonitor`](../../crates/festerm-windows-power/src/lib.rs) — Listens for system resume broadcasts and invokes wake once per resume.
- [`classify_windows_power_event`](../../crates/festerm-windows-power/src/lib.rs) — Maps WM_POWERBROADCAST resume messages to the wake edge used by the app.

Evidence:
- [`only_resume_prepare_for_sleep_events_wake`](../../crates/festerm-linux-power/src/lib.rs) — Linux treats resume as the only wake edge and ignores suspend.
- [`automatic_and_user_visible_resume_events_wake`](../../crates/festerm-windows-power/src/lib.rs) — Automatic and user-visible resume broadcasts wake the app.

Caveats:
- Resume is wake; suspend is intentionally ignored.
- Linux depends on systemd-logind and an active desktop session.
- Windows and Linux wake paths are separate and not interchangeable.
