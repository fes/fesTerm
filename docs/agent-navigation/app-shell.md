<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "81c61f2ebe3c212166295442b2856e2d7fa9dc25b766314afa1654e5c5119cdd"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

The desktop shell owns startup, egui frame scheduling, command dispatch, and recovered host-file connections across windows and panes.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Startup flow

Use for: When the app boots, restores windows, or rehydrates startup recovery.

- [`main`](../../app/festerm/src/main.rs) — Chooses native startup mode and exits worker/MCP-only entry paths.
- [`restore_windows`](../../app/festerm/src/application.rs) — Reopens saved secondary windows only after the primary window exists.

Evidence:
- [`aging_fixture_notifies_and_pumps_all_six_owned_sessions`](../../app/festerm/src/app/tests/session_aging.rs) — startup recovery keeps six owned sessions alive through a fixture

Caveats:
- Primary window owns quit, wake, and secret-store policy.
- Automation worker and MCP modes exit before the GUI is created.
- Restored windows reopen only after the primary window exists.

## Frame loop

Use for: When frame logic runs each pass or the pane UI is rendered.

- [`frame_logic`](../../app/festerm/src/app.rs) — Runs input handling, session pumping, geometry writes, and wake checks.
- [`ui_content`](../../app/festerm/src/app.rs) — Renders chrome, panes, terminal surfaces, and font setup/repaint hooks.

Evidence:
- [`panes_render_both_live_terminals_and_route_input_only_to_focused_view`](../../app/festerm/src/app/panes_tests.rs) — renders live terminals and routes focus input only to the active pane

Caveats:
- Pane overlays consume input before terminal adapters see raw events.
- Session pumping and geometry writes are side effects of logic, not render code.
- Terminal fonts install once per context and request a repaint after setup.

## Screen routing

Use for: When profiles or settings screens open and dispatch AppCommand actions.

- [`AppCommand`](../../app/festerm/src/tabs.rs) — Global product actions from launcher, screens, and profile workflows.
- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — Builds profile drafts and emits AppCommand actions for profile edits.

Evidence:
- [`profiles_row_menu_dispatches_profile_actions`](../../app/festerm/src/screens/profiles.rs) — profile menu actions dispatch to AppCommand handlers

Caveats:
- Screen actions emit AppCommand events, not direct mutation.
- Draft state is keyed by tab or context; stale UI can leak across editors.
- Preferences and bindings are committed outside the screen render itself.

## Host files

Use for: When a Files profile or recovered tab opens a controlled host connection.

- [`start_host_files`](../../app/festerm/src/host_files.rs) — Starts a Files session from a validated launch target and secure-store state.
- [`open_host_files`](../../app/festerm/src/host_files.rs) — Validates account, profile, and recovery metadata before connecting.

Evidence:
- [`desktop_files_start_directory_snapshot_errors_sanitize_details`](../../app/festerm/src/sftp_file_manager/host_files.rs) — host file errors sanitize selector and path details before surfacing to users

Caveats:
- A Files launch validates account, host, and secure-store state before opening.
- Recovery pins must match the original account and host authority or they are refused.
- Open Files connections are worker-owned and cancel independently from parent tabs.
