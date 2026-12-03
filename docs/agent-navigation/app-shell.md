<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "79f0dc8611faefd155ac6d569c9a99dc14aa1674cc86a2465c0e3d9762df8e5d"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns the desktop shell, singleton launcher/settings/profiles surfaces, and the typed command flow that turns screen actions into window and session state.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Window root

Use for: Opening a window, restoring a saved workspace, or switching tabs while app state is active.

- [`FesTermApplication`](../../app/festerm/src/application.rs) — process-wide window manager and cross-window policy
- [`FesTermApp`](../../app/festerm/src/app.rs) — per-window composition root and startup tab bootstrap
- [`AppState`](../../app/festerm/src/tabs.rs) — tab list, active tab, and command/session policy
- [`with_launcher`](../../app/festerm/src/tabs.rs) — starts a window at the singleton Launcher tab

Evidence:
- [`startup_workspace_replaces_the_default_local_session`](../../app/festerm/src/app.rs) — saved workspaces replace the default launcher tab setup
- [`default_configuration_starts_at_the_launcher`](../../app/festerm/src/app.rs) — new windows default to the singleton Launcher tab

Caveats:
- workspace restore is opt-in and drops stale saved workspaces when disabled
- singleton surfaces are represented as tabs, not live sessions
- window lifecycle and session policy are split across FesTermApp and AppState

## Launcher flow

Use for: The user clicks New Session or a launcher row and expects a validated launch command.

- [`show_launcher`](../../app/festerm/src/screens.rs) — renders launcher rows and emits typed launch commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — single command model for launcher and session launch actions
- [`with_launcher`](../../app/festerm/src/tabs.rs) — starts the window with the singleton launcher tab

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — launcher form data resolves to one typed command without losing imported key edits
- [`saved_ssh_profile_appears_as_a_launcher_card_without_password_ui`](../../app/festerm/src/screens.rs) — saved profiles render as launch cards without password prompts

Caveats:
- launcher rows are UI surfaces, not live session records
- launcher emits commands; it does not own workers or connection state
- session start paths share one command model but vary in secret handling

## Profiles flow

Use for: The user opens, edits, or saves a profile from the launcher or profiles management screens.

- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — renders the list/editor and dispatches profile commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — profile save, edit, launch, and credential actions are typed commands
- [`FesTermApp`](../../app/festerm/src/app.rs) — routes profile commands through the window shell before startup

Evidence:
- [`profiles_row_menu_dispatches_profile_actions`](../../app/festerm/src/screens/profiles.rs) — row actions route through the command model
- [`profiles_new_local_profile_flow_returns_a_save_profile_command`](../../app/festerm/src/screens/profiles.rs) — creating a valid local profile yields a SaveProfile command

Caveats:
- profile editor state is temporary UI state keyed by tab, not persisted live
- save commands must preserve native-secret references and avoid stale credential reuse
- pending edit/create state redirects the singleton Profiles tab directly into a draft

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
- sub-pages keep nested UI state in egui temp data and must reconcile with model-backed settings
- navigation is a view concern; it must not mutate configuration without a typed command
