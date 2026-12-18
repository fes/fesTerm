<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-2-flash", "sources": "a3c94c1dbbcbf9e000455d838bafa30a986c87cc0916bf66ce3bafeb92728607"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop platform integration owns native macOS and power hooks, update and font policy, platform-specific release packaging, and native smoke evidence.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Release Packaging

Use for: Choose platform package layouts, bundled helpers, resources, icons, or Open With behavior.

- [`packaging/README.md`](../../packaging/README.md) — Defines macOS, Windows, Linux layouts, helper identity, signing, and Open With contracts.
- [`packaging/macos.toml`](../../packaging/macos.toml) — DMG manifest at workspace version 0.17.43 with app, helpers, and notices.
- [`packaging/windows.toml`](../../packaging/windows.toml) — Current-user NSIS manifest with versioned sessiond, ConPTY, helpers, icon, and notices.
- [`packaging/linux.toml`](../../packaging/linux.toml) — AppImage and Debian manifest with desktop entry, helpers, worker, and Markdown association.
- [`app/festerm/build.rs`](../../app/festerm/build.rs) — Embeds the Windows application icon into PE executable resources.

Evidence:
- [`scripts/tests/test_check_packaging.py`](../../scripts/tests/test_check_packaging.py) — Rejects inconsistent or incomplete packaging metadata.

Caveats:
- macOS, Windows, and Linux layouts and helper resolution are not interchangeable.

## Packaging Gate

Use for: Determine whether a build may check or install updates, or how managed packages behave.

- [`InstallationKind`](../../app/festerm/src/updates.rs) — Maps build markers to developer, managed, or self-updating installation policy.
- [`UpdateController`](../../app/festerm/src/updates.rs) — Builds the updater backend and gates checks and installation by trust and install mode.
- [`packaging/updater.pub`](../../packaging/updater.pub) — Committed public root for verifying exact signed updater payloads.

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — Packaged builds cannot initialize or install without verification key material.

Caveats:
- Packaged builds require FESTERM_UPDATE_PUBLIC_KEY and a matching installation marker.

## Native Smoke

Use for: Route live PTY, native viewport, OS-input, focus, or smoke-result questions.

- [`NativeWindowSmoke`](../../app/festerm/src/native_smoke.rs) — Runs real PTY and native viewport smoke paths with bounded teardown.
- [`test_child_path`](../../app/festerm/src/native_smoke.rs) — Locates the platform smoke child executable beside the test binary.
- [`FesTermApp`](../../app/festerm/src/app.rs) — Drives smoke startup, disables workspace persistence, and processes native smoke state.

Evidence:
- [`os_input_smoke_never_passes_on_startup_output_alone`](../../app/festerm/src/native_smoke.rs) — Requires controlled PTY input and observed focus, not startup text.

Caveats:
- Exactly one smoke kind and result-path pair may be active.

## macOS Native Hooks

Use for: Trace AppKit menus, Finder opens, traffic lights, or macOS resume callbacks into app policy.

- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — Shared semantic commands produced by AppKit menu and shortcut actions.
- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — Buffers Finder open-document events until application callbacks drain them.
- [`install_open_document_bridge`](../../crates/festerm-macos-window/src/lib.rs) — Installs the macOS Apple Event bridge or an unavailable non-macOS stub.

Evidence:
- [`open_document_bridge_wake_callback_is_replaceable_and_clearable`](../../crates/festerm-macos-window/src/lib.rs) — Wake callbacks replace or clear correctly without stale delivery.

Caveats:
- Finder opens remain buffered and must be drained; they are not converted into egui drop events.

## Wake and Privacy

Use for: Inspect resume notifications or privacy loss and revoke behavior across operating systems.

- [`WakeMonitor`](../../crates/festerm-macos-window/src/lib.rs) — macOS NSWorkspace wake observer for resume-from-sleep.
- [`classify_prepare_for_sleep`](../../crates/festerm-linux-power/src/lib.rs) — Linux maps resume to wake and ignores suspend or unknown values.
- [`classify_windows_power_event`](../../crates/festerm-windows-power/src/lib.rs) — Windows maps resume broadcast variants to the wake edge.

Evidence:
- [`only_resume_prepare_for_sleep_events_wake`](../../crates/festerm-linux-power/src/lib.rs) — Resume wakes; suspend and malformed classifications do not.

Caveats:
- Resume is wake; suspend, lock, and privacy-loss signals are distinct platform-specific state transitions.

## Optional Font Assets

Use for: Trace optional terminal font acquisition, verification, cache, retry, or app reinstallation.

- [`FontDownloads`](../../app/festerm/src/font_downloads.rs) — Owns font preference, download, cache, retry, and installation state.
- [`reconcile`](../../app/festerm/src/font_downloads.rs) — Downloads missing pinned faces and validates the bounded local store.
- [`publish`](../../app/festerm/src/font_downloads.rs) — Verifies and publishes bytes through the content-addressed cache contract.

Evidence:
- [`font_reconciliation_downloads_once_then_works_offline`](../../app/festerm/src/font_downloads.rs) — A verified cache is reusable after reconciliation without network access.

Caveats:
- Optional faces are pinned release downloads, not bundled installer resources.
