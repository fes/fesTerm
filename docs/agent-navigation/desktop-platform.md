<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-1.1-flash", "sources": "d9c7157ee9054217ec651e638ddc49c6a44d3048888bdf8eab19e7e16cedacb2"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop platform integration owns native app bridges, packaged update gating, and wake/privacy event handling for the desktop app.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Packaging gate

Use for: How does a packaged build decide whether self-update is available and which install kind it is?

- [`InstallationKind`](../../app/festerm/src/updates.rs) — maps build markers to developer, managed, and self-updating states
- [`UpdateController`](../../app/festerm/src/updates.rs) — holds install kind, verification key, and the gated update flow

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — packaged builds reject update checks without a verification key
- [`known_self_update_formats_are_installable`](../../app/festerm/src/updates.rs) — only supported packaged markers are installable

Caveats:
- Install markers gate update availability, not code signing.
- Developer builds intentionally disable update checks.
- Package-manager installs can check but cannot self-install.

## Native smoke

Use for: What does CI prove for a live native window and PTY in the app event loop?

- [`NativeWindowSmoke`](../../app/festerm/src/native_smoke.rs) — runs the live PTY smoke flow inside the production event loop
- [`from_environment`](../../app/festerm/src/native_smoke.rs) — builds a smoke run from env vars and enforces required paths

Evidence:
- [`smoke_mode_requires_an_explicit_environment_variable`](../../app/festerm/src/native_smoke.rs) — enforces the one-of env-var contract for smoke mode
- [`native_emoji_fixture_requires_double_width_clusters_and_trailing_ascii`](../../app/festerm/src/native_smoke.rs) — validates emoji width and trailing ASCII in the smoke fixture

Caveats:
- Exactly one smoke mode and result path may be active.
- This exercises the live app and PTY, not mocks.
- Platform-specific focus expectations are OS-specific.

## macOS bridge

Use for: How do Finder or AppKit events enter the macOS app and turn into commands?

- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — buffers Finder open events until the app drains and routes them
- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — emits shared app commands from native AppKit menu selectors

Evidence:
- [`open_document_appleevent_descriptor_coerces_file_urls_to_paths`](../../crates/festerm-macos-window/src/lib.rs) — exercises queued Finder opens through a real AppleEvent file URL flow
- [`native_menu_actions_map_to_shared_commands`](../../crates/festerm-macos-window/src/lib.rs) — confirms AppKit menu actions map to shared app commands

Caveats:
- The bridge queues Finder opens until the app drains and routes them.
- Menu semantics stay in app policy; the bridge only emits commands.
- Native payloads are bounded and dropped instead of silently stored.

## Wake and privacy

Use for: Which wake or privacy events trigger resume and lost-state handling?

- [`WakeMonitor`](../../crates/festerm-linux-power/src/lib.rs) — listens for Linux logind resume notifications and wakes once per resume
- [`WakeMonitor`](../../crates/festerm-windows-power/src/lib.rs) — listens for Windows power resume broadcasts and wakes once per resume

Evidence:
- [`only_resume_prepare_for_sleep_events_wake`](../../crates/festerm-linux-power/src/lib.rs) — only resume edges wake; suspend is intentionally ignored
- [`automatic_and_user_visible_resume_events_wake`](../../crates/festerm-windows-power/src/lib.rs) — treats resume broadcasts as actual wake events

Caveats:
- Resume counts as wake; suspend is intentionally ignored.
- Linux privacy depends on logind and a compatible desktop session.
- Unknown or broken platform state counts as privacy loss.
