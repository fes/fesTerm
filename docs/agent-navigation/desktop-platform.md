<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-1.1-flash", "sources": "d4ac56165ba6a959a15fe58a9554b321b8fa94d6a1436b00420721bc57c29035"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop platform integration owns packaged-update guards, native app bridges, and wake/privacy hooks for desktop builds.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Packaging gate

Use for: When packaged releases decide whether they may check or install updates.

- [`InstallationKind`](../../app/festerm/src/updates.rs) — Build marker selects developer, managed, or self-updating gate.
- [`UpdateController`](../../app/festerm/src/updates.rs) — Owns install kind, verification key, and the update worker flow.
- [`from_build`](../../app/festerm/src/updates.rs) — Reads build markers and the update public key from the package.

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — Packaged builds reject checks without a verification key.
- [`package_managers_can_check_but_cannot_install`](../../app/festerm/src/updates.rs) — Managed installs check but cannot self-install.
- [`known_self_update_formats_are_installable`](../../app/festerm/src/updates.rs) — Only supported self-update formats pass the install gate.

Caveats:
- Developer builds disable update checks by design.
- Package-managed installs may check but cannot self-install.
- The public key gates the backend, not app identity.

## Native smoke

Use for: When CI proves a live native window and PTY still work in the app event loop.

- [`NativeWindowSmoke`](../../app/festerm/src/native_smoke.rs) — Runs the live PTY smoke flow inside the production event loop.
- [`from_environment`](../../app/festerm/src/native_smoke.rs) — Validates the one-of smoke env contract and initializes the test child.
- [`requested`](../../app/festerm/src/native_smoke.rs) — Entry check used before the app enters native smoke mode.

Evidence:
- [`smoke_mode_requires_an_explicit_environment_variable`](../../app/festerm/src/native_smoke.rs) — The smoke env contract is strict and explicit.
- [`os_input_smoke_never_passes_on_startup_output_alone`](../../app/festerm/src/native_smoke.rs) — Startup output alone does not count as a real OS-input pass.

Caveats:
- Exactly one smoke kind and result path may be active.
- This exercises the live app and PTY, not mocks.
- Platform-specific expectations stay OS-specific.

## macOS bridge

Use for: When Finder or AppKit events turn into app commands and opened files.

- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — Buffers Finder open events until the app drains and routes them.
- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — Emits app commands from native AppKit menu selectors.

Evidence:
- [`open_document_appleevent_descriptor_coerces_file_urls_to_paths`](../../crates/festerm-macos-window/src/lib.rs) — Finder file-open AppleEvents are converted from NSURLs to filesystem paths.
- [`open_document_bridge_wake_callback_is_replaceable_and_clearable`](../../crates/festerm-macos-window/src/lib.rs) — Native open-document wake callbacks are replaceable without stale reentrancy.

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
- [`automatic_and_user_visible_resume_events_wake`](../../crates/festerm-windows-power/src/lib.rs) — Windows resume notification codes are treated as wake events.
- [`loss_event_classification_excludes_resume_and_unlock`](../../crates/festerm-windows-power/src/lib.rs) — Resume and unlock are excluded from privacy-loss classification.

Caveats:
- Resume counts as wake; suspend is intentionally ignored.
- Linux depends on logind and a compatible desktop session.
- Unknown or broken platform state counts as privacy loss.
