<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-1.1-flash", "sources": "e90fd67ea7592feb5d2a3b46c01f22531810017b39ec1470fcd0669d64cbe594"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop platform integration owns native app bridges, packaged update gates, and OS wake/privacy hooks for desktop builds.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Packaging gate

Use for: When packaged releases decide whether they may check or install updates.

- [`InstallationKind`](../../app/festerm/src/updates.rs) — Build marker chooses developer, managed, or self-update.
- [`UpdateController`](../../app/festerm/src/updates.rs) — Owns install kind, verification key, and update flow.

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — Packaged builds reject checks without a verification key.

Caveats:
- Developer builds disable update checks by design.
- Package-managed installs may check but cannot self-install.
- Verification key presence gates the update backend, not app identity.

## Native smoke

Use for: When CI proves a live native window and PTY still work in the app event loop.

- [`NativeWindowSmoke`](../../app/festerm/src/native_smoke.rs) — Runs the live PTY smoke flow inside the production event loop.
- [`from_environment`](../../app/festerm/src/native_smoke.rs) — Builds a smoke run from env vars and requires explicit result paths.

Evidence:
- [`smoke_mode_requires_an_explicit_environment_variable`](../../app/festerm/src/native_smoke.rs) — Enforces the one-of env-var contract for smoke mode.

Caveats:
- Exactly one smoke kind and result path may be active.
- This exercises the live app and PTY, not mocks.
- Platform-specific expectations stay OS-specific.

## macOS bridge

Use for: When Finder or AppKit events turn into app commands and opened files.

- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — Buffers Finder open events until the app drains and routes them.
- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — Emits app commands from native AppKit menu selectors.

Evidence:
- [`open_document_appleevent_descriptor_coerces_file_urls_to_paths`](../../crates/festerm-macos-window/src/lib.rs) — Exercises Finder file-open AppleEvents through URL conversion.

Caveats:
- Finder opens are buffered until app callbacks drain them.
- Menu semantics stay in app policy; the bridge only emits commands.
- Native payloads are bounded and dropped instead of silently stored.

## Wake and privacy

Use for: When resume or privacy signals should wake the app or count as loss.

- [`WakeMonitor`](../../crates/festerm-linux-power/src/lib.rs) — Listens for logind resume and wakes once per resume.
- [`WakeMonitor`](../../crates/festerm-windows-power/src/lib.rs) — Listens for Windows resume broadcasts and wakes once per resume.

Evidence:
- [`only_resume_prepare_for_sleep_events_wake`](../../crates/festerm-linux-power/src/lib.rs) — Only resume edges wake; suspend is intentionally ignored.

Caveats:
- Resume counts as wake; suspend is intentionally ignored.
- Linux depends on logind and a compatible desktop session.
- Unknown or broken platform state counts as privacy loss.
