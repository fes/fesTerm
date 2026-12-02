<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-1.1-flash", "sources": "10486b4aca4f0f2ad68635d9cb930913ed1f1020f2571bd4d04908ef06cc2230"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop build integration for packaged self-update gating, native-window and Finder/menu bridges, and resume wake monitors.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Packaging gate

Use for: Which packaged build can self-update and what install gate does it enforce?

- [`InstallationKind`](../../app/festerm/src/updates.rs) — Build marker gates developer, managed, and self-updating installs.
- [`UpdateController`](../../app/festerm/src/updates.rs) — Owns verification-key gating, scheduling, and install-worker flow.
- [`packaging/README.md`](../../packaging/README.md) — Release packaging requires the installation marker and updater public key.

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — Rejects packaged builds missing the update verification key.
- [`known_self_update_formats_are_installable`](../../app/festerm/src/updates.rs) — Only app, appimage, and nsis installs self-update.
- [`packaging/README.md`](../../packaging/README.md) — Packaged releases require FESTERM_INSTALLATION_KIND and FESTERM_UPDATE_PUBLIC_KEY.

Caveats:
- Developer builds disable update checks by design.
- Package-managed installs may check but cannot install.
- Installability is keyed by build marker, not runtime state.

## Native smoke

Use for: Does the app pass a live native-window PTY smoke test in CI or on demand?

- [`NativeWindowSmoke`](../../app/festerm/src/native_smoke.rs) — Real-window smoke driver used only in scheduled CI or explicit smoke runs.
- [`from_environment`](../../app/festerm/src/native_smoke.rs) — Reads one smoke env and resolves the required child path and result file.

Evidence:
- [`os_input_smoke_never_passes_on_startup_output_alone`](../../app/festerm/src/native_smoke.rs) — Startup output alone does not count as OS-input pass.
- [`smoke_mode_requires_an_explicit_environment_variable`](../../app/festerm/src/native_smoke.rs) — Exactly one smoke kind and result path may be active.

Caveats:
- Exactly one smoke kind and result path may be active.
- This exercises the live PTY and window, not mocks.
- The smoke child path must already exist before launch.

## macOS bridge

Use for: How do Finder opens and menu actions cross into the app?

- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — AppKit menu actions map to shared app commands; policy stays outside the crate.
- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — Buffers Finder open-document AppleEvents until app callbacks attach.

Evidence:
- [`open_document_bridge_wake_callback_is_replaceable_and_clearable`](../../crates/festerm-macos-window/src/lib.rs) — Wake callback can be replaced without stale reentrancy.
- [`open_document_appleevent_descriptor_coerces_file_urls_to_paths`](../../crates/festerm-macos-window/src/lib.rs) — Finder file URLs convert to bounded filesystem paths.

Caveats:
- Finder opens are buffered until the app drains them.
- The bridge emits commands; app policy decides semantics.
- Path conversion rejects non-file and oversized URLs.

## Wake monitors

Use for: Which resume events wake the app or count as a loss?

- [`WakeMonitor`](../../crates/festerm-linux-power/src/lib.rs) — Listens only for logind PrepareForSleep(false) resume events.
- [`WakeMonitor`](../../crates/festerm-windows-power/src/lib.rs) — Listens only for WM_POWERBROADCAST resume notifications.

Evidence:
- [`only_resume_prepare_for_sleep_events_wake`](../../crates/festerm-linux-power/src/lib.rs) — Suspend is ignored; resume is the only wake edge.
- [`automatic_and_user_visible_resume_events_wake`](../../crates/festerm-windows-power/src/lib.rs) — Automatic and user-visible resume broadcasts wake the app.

Caveats:
- Resume counts as wake; suspend is intentionally ignored.
- Linux depends on logind and a compatible desktop session.
- Windows and Linux wake paths are separate and not interchangeable.
