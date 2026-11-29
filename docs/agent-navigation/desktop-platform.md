<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-1.1-flash", "sources": "235dbe07957e023982460b7803753b14e9871b14e6fef7c041ec40eed425da36"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop platform integration owns packaged-update gating, native app bridges, and wake/privacy hooks for desktop builds.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Packaging gate

Use for: When packaged releases decide whether they may check or install updates.

- [`InstallationKind`](../../app/festerm/src/updates.rs) — build marker selects developer, managed, or self-updating gate
- [`UpdateController`](../../app/festerm/src/updates.rs) — owns install kind, verification key, and update worker flow

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — packaged builds reject checks without a verification key
- [`known_self_update_formats_are_installable`](../../app/festerm/src/updates.rs) — only supported self-update formats pass the install gate

Caveats:
- Developer builds disable update checks by design.
- Package-managed installs may check but cannot self-install.
- The public key gates the backend, not app identity.

## Native smoke

Use for: When CI proves a live native window and PTY still work in the app event loop.

- [`requested`](../../app/festerm/src/native_smoke.rs) — explicit gate before entering smoke mode
- [`from_environment`](../../app/festerm/src/native_smoke.rs) — validates one-of smoke env contract and child path

Evidence:
- [`smoke_mode_requires_an_explicit_environment_variable`](../../app/festerm/src/native_smoke.rs) — the smoke env contract is strict and explicit
- [`os_input_smoke_never_passes_on_startup_output_alone`](../../app/festerm/src/native_smoke.rs) — startup output alone does not count as a real OS-input pass

Caveats:
- Exactly one smoke kind and result path may be active.
- This exercises the live app and PTY, not mocks.
- Platform-specific expectations stay OS-specific.

## macOS bridge

Use for: When Finder or AppKit events turn into app commands and opened files.

- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — buffers Finder open events until app callbacks drain them
- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — emits AppKit menu actions into shared app commands

Evidence:
- [`open_document_bridge_wake_callback_is_replaceable_and_clearable`](../../crates/festerm-macos-window/src/lib.rs) — native wake handlers are replaceable without stale reentrancy
- [`open_document_appleevent_descriptor_coerces_file_urls_to_paths`](../../crates/festerm-macos-window/src/lib.rs) — Finder file-open AppleEvents are converted to filesystem paths

Caveats:
- Finder opens are buffered until app callbacks drain them.
- Menu semantics stay in app policy; the bridge only emits commands.
- Native payloads are bounded and dropped instead of silently stored.

## Wake and privacy

Use for: When resume or privacy signals should wake the app or count as loss.

- [`WakeMonitor`](../../crates/festerm-linux-power/src/lib.rs) — wakes once per logind PrepareForSleep(false) resume
- [`WakeMonitor`](../../crates/festerm-windows-power/src/lib.rs) — wakes once per Windows resume broadcast and ignores suspend

Evidence:
- [`only_resume_prepare_for_sleep_events_wake`](../../crates/festerm-linux-power/src/lib.rs) — only resume edges wake; suspend is intentionally ignored
- [`automatic_and_user_visible_resume_events_wake`](../../crates/festerm-windows-power/src/lib.rs) — Windows resume notification codes are treated as wake events

Caveats:
- Resume counts as wake; suspend is intentionally ignored.
- Linux depends on logind and a compatible desktop session.
- Unknown or broken platform state counts as privacy loss.
