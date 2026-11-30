<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-1.1-flash", "sources": "f07f534039a2e46820b4d0a7802d23d626ed6b7908fd3bab07f75205e3a586bf"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns desktop-native app bridges, packaged update gates, and system wake/privacy hooks for packaged desktop builds.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Packaging gate

Use for: A packaged release decides whether it may check or install updates.

- [`InstallationKind`](../../app/festerm/src/updates.rs) — Build marker chooses developer, managed, or self-updating gate
- [`UpdateController`](../../app/festerm/src/updates.rs) — Owns verification key, scheduling, and install-worker flow

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — Packaged builds reject missing verification keys
- [`known_self_update_formats_are_installable`](../../app/festerm/src/updates.rs) — Only app, appimage, and nsis installs self-update

Caveats:
- Developer builds disable update checks by design.
- Package-managed installs may check but cannot install.
- The public key gates update verification, not app identity.

## Native smoke

Use for: CI proves a live native window and PTY still work in the app event loop.

- [`NativeWindowSmoke`](../../app/festerm/src/native_smoke.rs) — Explicit live PTY and window contract used only in CI smoke
- [`from_environment`](../../app/festerm/src/native_smoke.rs) — Validates the exact smoke env contract and required child path

Evidence:
- [`smoke_mode_requires_an_explicit_environment_variable`](../../app/festerm/src/native_smoke.rs) — Only one smoke kind and result path may be active
- [`os_input_smoke_never_passes_on_startup_output_alone`](../../app/festerm/src/native_smoke.rs) — Startup output alone does not count as an OS-input pass

Caveats:
- Exactly one smoke kind and result path may be active.
- This exercises the live app and PTY, not mocks.
- Platform-specific expectations stay OS-specific.

## macOS bridge

Use for: Finder or AppKit events must surface as app commands and opened files.

- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — Buffers Finder open-document AppleEvents until app callbacks attach
- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — AppKit menu actions map to shared app commands

Evidence:
- [`open_document_bridge_wake_callback_is_replaceable_and_clearable`](../../crates/festerm-macos-window/src/lib.rs) — Wake handler is replaceable without stale reentrancy
- [`open_document_appleevent_descriptor_coerces_file_urls_to_paths`](../../crates/festerm-macos-window/src/lib.rs) — Finder file URLs become filesystem paths and remain bounded

Caveats:
- Finder opens are buffered until app callbacks drain them.
- Menu semantics stay in app policy; the bridge only emits commands.
- Native payloads are bounded and dropped instead of silently retained.

## Wake and privacy

Use for: Resume or privacy signals should wake the app or count as loss.

- [`WakeMonitor`](../../crates/festerm-linux-power/src/lib.rs) — Listens for logind PrepareForSleep(false) resume signals only
- [`WakeMonitor`](../../crates/festerm-windows-power/src/lib.rs) — Listens for WM_POWERBROADCAST resume notifications only

Evidence:
- [`only_resume_prepare_for_sleep_events_wake`](../../crates/festerm-linux-power/src/lib.rs) — Suspend is ignored; resume is the only wake edge
- [`automatic_and_user_visible_resume_events_wake`](../../crates/festerm-windows-power/src/lib.rs) — Automatic and user-visible resume broadcasts wake the app

Caveats:
- Resume counts as wake; suspend is intentionally ignored.
- Linux depends on logind and a compatible desktop session.
- Platform-specific loss and resume semantics stay local to each crate.
