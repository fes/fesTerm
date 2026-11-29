<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-1.1-flash", "sources": "d583bf2cbd92516aa9be7239baafaeb652bc22dd2845733b6ddc1269b3f21893"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop platform integration owns native app bridges, packaged update gating, and OS wake/privacy hooks for desktop builds.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Packaging gate

Use for: How does a packaged app decide update availability and whether it may self-install?

- [`InstallationKind`](../../app/festerm/src/updates.rs) — Build marker decides developer, managed, or self-updating install path.
- [`UpdateController`](../../app/festerm/src/updates.rs) — Owns install kind, verification key, and gated update flow.

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — Packaged builds reject checks without a public verification key.
- [`known_self_update_formats_are_installable`](../../app/festerm/src/updates.rs) — Only supported packaged markers are treated as self-installable.

Caveats:
- Install markers gate update availability, not code signing.
- Developer builds intentionally disable update checks.
- Package-manager installs can check but cannot self-install.

## Native smoke

Use for: What does CI prove for a live native window and PTY in the app event loop?

- [`NativeWindowSmoke`](../../app/festerm/src/native_smoke.rs) — Runs the live PTY smoke flow inside the production event loop.
- [`from_environment`](../../app/festerm/src/native_smoke.rs) — Builds a smoke run from env vars and requires explicit result paths.

Evidence:
- [`smoke_mode_requires_an_explicit_environment_variable`](../../app/festerm/src/native_smoke.rs) — Enforces the one-of env-var contract for smoke mode.
- [`native_emoji_fixture_requires_double_width_clusters_and_trailing_ascii`](../../app/festerm/src/native_smoke.rs) — Validates emoji width and trailing ASCII in the smoke fixture.

Caveats:
- Exactly one smoke mode and result path may be active.
- This exercises the live app and PTY, not mocks.
- Platform-specific expectations are OS-specific.

## macOS bridge

Use for: How do Finder and AppKit events turn into app commands and opened files?

- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — Queues Finder open events until the app drains and routes them.
- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — Emits shared app commands from native AppKit menu selectors.

Evidence:
- [`open_document_appleevent_descriptor_coerces_file_urls_to_paths`](../../crates/festerm-macos-window/src/lib.rs) — Exercises Finder file-open AppleEvents through a real URL conversion flow.
- [`native_menu_actions_map_to_shared_commands`](../../crates/festerm-macos-window/src/lib.rs) — Confirms AppKit menu actions map to shared app commands.

Caveats:
- Finder opens are buffered until the app drains and routes them.
- Menu semantics stay in app policy; the bridge only emits commands.
- Native payloads are bounded and dropped instead of silently stored.

## Wake and privacy

Use for: Which resume or privacy signals should wake the app or count as loss?

- [`WakeMonitor`](../../crates/festerm-linux-power/src/lib.rs) — Listens for logind resume notification and wakes once per resume.
- [`WakeMonitor`](../../crates/festerm-windows-power/src/lib.rs) — Listens for Windows power resume broadcasts and wakes once per resume.

Evidence:
- [`only_resume_prepare_for_sleep_events_wake`](../../crates/festerm-linux-power/src/lib.rs) — Only resume edges wake; suspend is intentionally ignored.
- [`automatic_and_user_visible_resume_events_wake`](../../crates/festerm-windows-power/src/lib.rs) — Treats resume broadcasts as actual wake events.

Caveats:
- Resume counts as wake; suspend is intentionally ignored.
- Linux privacy depends on logind and a compatible desktop session.
- Unknown or broken platform state counts as privacy loss.
