<!-- agent-navigation: {"domain": "desktop-platform", "generator": "2", "model": "mai-code-1.1-flash", "sources": "adf01997a47014ec530ceeb0e873ce126ca7f790cd9ef6f18c5871f0d9f093c1"} -->
# Desktop platform integration and packaging

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop platform integration wires packaged install policy, native OS bridges, and wake-driven resume handling across the desktop lifecycle.

Canonical docs: [docs/native-smoke-policy.md](../../docs/native-smoke-policy.md), [docs/signing-and-release.md](../../docs/signing-and-release.md), [docs/manual-validation.md](../../docs/manual-validation.md)

## Packaging gate

Use for: Which packaged build may self-update and how install policy is enforced?

- [`InstallationKind`](../../app/festerm/src/updates.rs) — compile-time install mode and self-update gate for packaged builds
- [`UpdateController`](../../app/festerm/src/updates.rs) — creates the update backend and enforces runtime install policy

Evidence:
- [`packaged_builds_fail_closed_without_a_public_key`](../../app/festerm/src/updates.rs) — self-updating builds refuse install without a verification key
- [`package_managers_can_check_but_cannot_install`](../../app/festerm/src/updates.rs) — managed installs can check but never install updates

Caveats:
- Developer builds disable checks by design.
- Install kind is chosen at compile time and is not runtime-switchable.
- Package-managed installs may check but cannot install.

## Native smoke

Use for: Does the app pass a live native-window PTY smoke test in CI or on demand?

- [`NativeWindowSmoke`](../../app/festerm/src/native_smoke.rs) — runs the real PTY and native viewport smoke flow in the app loop
- [`test_child_path`](../../app/festerm/src/native_smoke.rs) — locates the PTY child binary the smoke flow must launch

Evidence:
- [`os_input_smoke_never_passes_on_startup_output_alone`](../../app/festerm/src/native_smoke.rs) — OS-input smoke requires PTY input and focus, not startup text alone
- [`smoke_mode_requires_an_explicit_environment_variable`](../../app/festerm/src/native_smoke.rs) — exactly one smoke kind and result path pair is allowed

Caveats:
- Only one smoke kind and result path may be active.
- The child test binary must exist before launch.
- This exercises the live PTY and window, not mocks.

## macOS hooks

Use for: How do Finder opens and menu actions cross from native OS hooks into the app?

- [`NativeMenuCommand`](../../crates/festerm-macos-window/src/lib.rs) — semantic AppKit menu actions are translated for app policy
- [`OpenDocumentBridge`](../../crates/festerm-macos-window/src/lib.rs) — Finder document-open events buffer until the app drains them

Evidence:
- [`native_menu_actions_map_to_shared_commands`](../../crates/festerm-macos-window/src/lib.rs) — AppKit menu actions resolve to shared app commands
- [`open_document_bridge_wake_callback_is_replaceable_and_clearable`](../../crates/festerm-macos-window/src/lib.rs) — UI wake callback can be swapped and cleared without stale calls
- [`open_document_appleevent_descriptor_coerces_file_urls_to_paths`](../../crates/festerm-macos-window/src/lib.rs) — Finder file URLs become bounded filesystem paths

Caveats:
- Finder opens are buffered until the app drains them.
- Menu commands are semantic; app policy decides behavior.
- Non-file URLs and oversized paths are rejected.

## Wake monitors

Use for: Which resume events wake the app or count as a loss?

- [`classify_prepare_for_sleep`](../../crates/festerm-linux-power/src/lib.rs) — Linux resume is wake; suspend and unknown values are ignored
- [`classify_windows_power_event`](../../crates/festerm-windows-power/src/lib.rs) — Windows resume broadcasts map to the wake edge used by the app

Evidence:
- [`only_resume_prepare_for_sleep_events_wake`](../../crates/festerm-linux-power/src/lib.rs) — Linux treats resume as the only wake edge and ignores suspend
- [`automatic_and_user_visible_resume_events_wake`](../../crates/festerm-windows-power/src/lib.rs) — automatic and user-visible resume broadcasts wake the app

Caveats:
- Resume is wake; suspend is intentionally ignored.
- Linux depends on systemd-logind and an active desktop session.
- Windows and Linux wake paths are separate and not interchangeable.
