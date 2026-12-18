<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-2-flash", "sources": "9894304e05e32eb9c293cacf692a5677afe359352c72dbc0eb26d14683602c97"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop platform integration owns native OS hooks, wake privacy, update policy, self-contained packaging, smoke evidence, and release assets.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Packaging gate

Use for: Which packaged build may self-update and how install policy is enforced?

- [`InstallationKind`](../../app/festerm/src/updates.rs) — Compile-time install mode determines whether packaged builds may install updates.
- [`UpdateController`](../../app/festerm/src/updates.rs) — Builds the updater backend and enforces runtime install policy.

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — Packaged builds refuse installation without a verification key.
- [`package_managers_can_check_but_cannot_install`](../../app/festerm/src/updates.rs) — Managed installs may check but cannot install updates.

Caveats:
- Developer builds disable checks by design.

## Release packaging

Use for: How are platform packages, helpers, icons, Open With handlers, and notices assembled?

- [`packaging/README.md`](../../packaging/README.md) — Canonical package layout, helper, ConPTY, signing, and Open With contracts.
- [`packaging/macos.toml`](../../packaging/macos.toml) — macOS app and DMG packaging manifest.
- [`packaging/windows.toml`](../../packaging/windows.toml) — Windows NSIS package and staged helper sidecar contract.
- [`packaging/linux.toml`](../../packaging/linux.toml) — Linux AppImage and Debian package manifest.
- [`main`](../../app/festerm/build.rs) — Windows build embeds the application icon into the executable resources.
- [`scripts/check_packaging.py`](../../scripts/check_packaging.py) — Checks release metadata, helpers, notices, updater key, formats, and reviewed templates.

Evidence:
- [`scripts/tests/test_check_packaging.py`](../../scripts/tests/test_check_packaging.py) — Rejects inconsistent repository packaging metadata.
- [`scripts/tests/test_check_packaging.py`](../../scripts/tests/test_check_packaging.py) — Prevents Markdown Open With registration from claiming default ownership.

Caveats:
- macOS, Windows, and Linux package formats and helper layouts are not interchangeable.

## Native smoke

Use for: Does the app pass a live native-window PTY smoke test in CI or on demand?

- [`NativeWindowSmoke`](../../app/festerm/src/native_smoke.rs) — Runs the real PTY and native viewport smoke flow inside the app loop.
- [`test_child_path`](../../app/festerm/src/native_smoke.rs) — Finds the PTY child binary that the smoke flow must launch.
- [`app/festerm/src/app.rs`](../../app/festerm/src/app.rs) — Drives smoke from the app loop and isolates smoke from saved workspace state.

Evidence:
- [`os_input_smoke_never_passes_on_startup_output_alone`](../../app/festerm/src/native_smoke.rs) — OS-input smoke requires PTY input and focus, not startup text alone.
- [`smoke_mode_requires_an_explicit_environment_variable`](../../app/festerm/src/native_smoke.rs) — Exactly one smoke kind and result path pair is allowed.

Caveats:
- Only one smoke kind and result path may be active.

## macOS hooks

Use for: How do Finder opens and menu actions cross from native OS hooks into the app?

- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — Semantic AppKit menu actions are translated for app policy.
- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — Finder open-document events are buffered until the app drains them.

Evidence:
- [`open_document_bridge_wake_callback_is_replaceable_and_clearable`](../../crates/festerm-macos-window/src/lib.rs) — The UI wake callback can be swapped and cleared without stale calls.
- [`open_document_appleevent_descriptor_coerces_file_urls_to_paths`](../../crates/festerm-macos-window/src/lib.rs) — Finder file URLs become bounded filesystem paths.

Caveats:
- Finder opens are buffered until the app drains them.

## Wake monitors

Use for: Which resume events wake the app or count as a loss?

- [`classify_prepare_for_sleep`](../../crates/festerm-linux-power/src/lib.rs) — Linux resume wakes; suspend and unknown values are ignored.
- [`classify_windows_power_event`](../../crates/festerm-windows-power/src/lib.rs) — Windows resume broadcasts map to the app wake edge.

Evidence:
- [`only_resume_prepare_for_sleep_events_wake`](../../crates/festerm-linux-power/src/lib.rs) — Linux treats resume as wake and ignores suspend.

Caveats:
- Resume is wake; suspend is intentionally ignored.

## Optional font assets

Use for: How are optional terminal fonts downloaded, verified, cached, and reconciled?

- [`FontDownloads`](../../app/festerm/src/font_downloads.rs) — Owns preference, download, cache, retry, and installation state.
- [`reconcile`](../../app/festerm/src/font_downloads.rs) — Downloads only missing pinned faces and validates the local store.
- [`publish`](../../app/festerm/src/font_downloads.rs) — Publishes verified font bytes through the bounded cache contract.
- [`app/festerm/src/app.rs`](../../app/festerm/src/app.rs) — Reinstalls ready faces only if the requested preference is still current.

Evidence:
- [`font_reconciliation_downloads_once_then_works_offline`](../../app/festerm/src/font_downloads.rs) — Verified reconciliation is reusable without network access.

Caveats:
- Optional faces are content-addressed release assets, not bundled installer resources.
