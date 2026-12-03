<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "79f0dc8611faefd155ac6d569c9a99dc14aa1674cc86a2465c0e3d9762df8e5d"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns the window shell, typed command dispatch, session lifecycle confirmations, and native desktop access flows that connect screens to sessions and host state.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Window root

Use for: Opening a window, restoring a saved workspace, or switching tabs while app state remains active.

- [`FesTermApplication`](../../app/festerm/src/application.rs) — process-wide window manager and cross-window policy
- [`FesTermApp`](../../app/festerm/src/app.rs) — per-window shell and startup tab bootstrap
- [`AppState`](../../app/festerm/src/tabs.rs) — tab set and command/session policy for the shell

Evidence:
- [`startup_workspace_replaces_the_default_local_session`](../../app/festerm/src/app.rs) — saved workspace tabs replace the startup Launcher
- [`default_configuration_starts_at_the_launcher`](../../app/festerm/src/app.rs) — new windows default to the singleton Launcher

Caveats:
- window and session policy are split between the composition root and tab state

## Launcher flow

Use for: The user chooses New Session or a launcher row and expects a validated launch command.

- [`show_launcher`](../../app/festerm/src/screens.rs) — renders launcher rows and emits typed launch commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — single command model for launcher and session launch actions
- [`with_launcher`](../../app/festerm/src/tabs.rs) — creates a window rooted at the singleton Launcher tab

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — launcher form data resolves to one typed command
- [`saved_ssh_profile_appears_as_a_launcher_card_without_password_ui`](../../app/festerm/src/screens.rs) — saved profiles render as cards without password prompts

Caveats:
- launcher rows are UI surfaces, not live session records

## Profiles flow

Use for: The user opens, edits, saves, or launches a profile from launcher or profiles management screens.

- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — renders the list/editor and dispatches profile commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — profile save, edit, launch, and credential actions are typed commands
- [`FesTermApp`](../../app/festerm/src/app.rs) — routes profile commands through the window shell before startup

Evidence:
- [`profiles_row_menu_dispatches_profile_actions`](../../app/festerm/src/screens/profiles.rs) — row actions route through the command model
- [`profiles_new_local_profile_flow_returns_a_save_profile_command`](../../app/festerm/src/screens/profiles.rs) — creating a valid local profile yields a SaveProfile command

Caveats:
- profile editor state is temporary UI state keyed by tab, not persisted live

## Settings flow

Use for: The user opens Settings and toggles or drills into nested preferences.

- [`show_settings`](../../app/festerm/src/screens/settings.rs) — renders settings rows and emits toggle or drill-in commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — settings actions are dispatched as typed app commands
- [`FesTermApp`](../../app/festerm/src/app.rs) — owns the singleton settings surface and command dispatch loop

Evidence:
- [`settings_main_page_sections_follow_the_documented_order`](../../app/festerm/src/screens/settings.rs) — layout matches the documented navigation flow
- [`settings_toggle_chip_layout_control_returns_the_toggle_command`](../../app/festerm/src/screens/settings.rs) — toggle controls dispatch typed settings actions

Caveats:
- settings is a singleton surface, not a session tab

## Close and takeover

Use for: Closing a tab or window, or taking over an existing native session from another client.

- [`request_close_tab`](../../app/festerm/src/app/confirmations.rs) — shared close policy for tabs, windows, and live sessions
- [`show_native_termination_confirmation`](../../app/festerm/src/app/confirmations.rs) — dialog for terminating an unattached native session
- [`show_native_takeover_confirmation`](../../app/festerm/src/app/confirmations.rs) — dialog for taking back or taking over a native session

Evidence:
- [`powershell_close_confirmation_covers_active_work_without_terminal_shutdown`](../../app/festerm/src/app.rs) — live work receives confirmation before close
- [`closing_with_a_live_session_shows_aggregate_quit_confirmation`](../../app/festerm/src/app.rs) — window close prompts one aggregate quit confirmation

Caveats:
- unsaved documents are handled before the session-close preference is applied

## Native desktop access

Use for: Enabling, reviewing, or recovering native host access on desktop.

- [`AppCommand`](../../app/festerm/src/tabs.rs) — LocalRemoteAccess actions are typed from settings and desktop access surfaces
- [`Action`](../../app/festerm/src/desktop_remote_access.rs) — command state machine for enablement, review, share, and recovery
- [`Native`](../../app/festerm/src/desktop_remote_access/native.rs) — OS-backed enablement and completion path for host setup

Evidence:
- [`desktop_remote_access_first_enable_initializes_missing_windows_app_data_parents`](../../app/festerm/src/desktop_remote_access/native_tests.rs) — first enable creates the required Windows app-data ancestors

Caveats:
- native enablement is gated by exact scope and epoch checks plus refresh-first rules
