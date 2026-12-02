<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "9ed0804263721bb9a93ca7637a9702645f5538c9e97195a78f351599bcd59fe6"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns the desktop window shell, singleton surfaces, and typed command dispatch that link the launcher, profiles, settings, and session tabs.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Window root

Use for: Startup, workspace restore, or deciding whether the app should open a singleton surface or session tab

- [`FesTermApp`](../../app/festerm/src/app.rs) — Per-window composition root for tabs and native shell wiring
- [`AppState`](../../app/festerm/src/tabs.rs) — Owns the tab list and command-driven session policy

Evidence:
- [`new`](../../app/festerm/src/application.rs) — Creates the process-wide window list and startup state
- [`with_launcher`](../../app/festerm/src/tabs.rs) — Starts from the singleton Launcher when no workspace restores

Caveats:
- Window and session concerns are split between the composition root and the tab state.
- Singleton screens are represented as tabs, not active live sessions.

## Launcher flow

Use for: The user opens New Session or activates a launcher card and expects a validated command to start a tab

- [`show_launcher`](../../app/festerm/src/screens.rs) — Renders launcher rows and returns typed session commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Single command model for launcher and session launch actions

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — Validates launcher form data routes into one typed command
- [`saved_ssh_profile_appears_as_a_launcher_card_without_password_ui`](../../app/festerm/src/screens.rs) — Shows saved profiles appear as launcher entry points without secret UI

Caveats:
- Launcher rows are UI surfaces, not session objects.
- The launcher does not own connection state; it emits commands for the app state layer.

## Profiles flow

Use for: The user opens, edits, or saves a profile from launcher or profiles management screens

- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — Renders the profile list and editor and dispatches profile commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Profile save, edit, and launch actions are typed app commands

Evidence:
- [`profiles_row_menu_dispatches_profile_actions`](../../app/festerm/src/screens/profiles.rs) — Confirms row actions pass through the command model
- [`profiles_new_local_profile_flow_returns_a_save_profile_command`](../../app/festerm/src/screens/profiles.rs) — Ensures a new profile emits a typed save command

Caveats:
- Profile editor state is temporary UI data keyed by tab, not persisted live.
- Save commands must preserve secret references and avoid stale credential reuse.

## Settings flow

Use for: The user opens Settings or drills into a nested preferences page and expects typed state changes

- [`show_settings`](../../app/festerm/src/screens/settings.rs) — Renders settings rows and emits toggle or drill-in commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Settings actions are dispatched as typed app commands

Evidence:
- [`settings_main_page_sections_follow_the_documented_order`](../../app/festerm/src/screens/settings.rs) — Verifies the main Settings layout and navigation order
- [`settings_toggle_chip_layout_control_returns_the_toggle_command`](../../app/festerm/src/screens/settings.rs) — Proves toggles dispatch typed settings actions

Caveats:
- Settings is a singleton surface with drill-in navigation, not a session tab.
- Transient sub-pages must reconcile with model-backed settings and keep UI state consistent.
