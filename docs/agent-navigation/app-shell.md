<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "400f06354878c6079918b9c4f982f0afc0666f2a37a923f0176bba066f3c82d9"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns the desktop shell, singleton launcher/settings/profiles surfaces, and the typed command flow that turns user actions into window and session state.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Window root

Use for: The app is opening, restoring a saved workspace, or switching tabs while a window is active.

- [`FesTermApplication`](../../app/festerm/src/application.rs) — Process-wide window manager and cross-window policy
- [`FesTermApp`](../../app/festerm/src/app.rs) — Per-window composition root and startup tab bootstrap
- [`AppState`](../../app/festerm/src/tabs.rs) — Always-nonempty tab list and command/session policy
- [`with_launcher`](../../app/festerm/src/tabs.rs) — Creates the default singleton Launcher workspace

Evidence:
- [`startup_workspace_replaces_the_default_local_session`](../../app/festerm/src/app.rs) — Saved workspaces replace the default launcher tab setup
- [`default_configuration_starts_at_the_launcher`](../../app/festerm/src/app.rs) — New windows default to the singleton Launcher tab

Caveats:
- Workspace restore is opt-in and drops stale saved workspaces when disabled
- Singleton surfaces are tabs, not live sessions
- Window lifecycle and session policy are split across FesTermApp and AppState

## Launcher flow

Use for: The user clicks New Session or a launcher row and expects a validated launch command.

- [`show_launcher`](../../app/festerm/src/screens.rs) — Renders launcher rows and emits typed launch commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Single command model for launcher and session startup actions
- [`with_launcher`](../../app/festerm/src/tabs.rs) — Starts a window at the singleton Launcher tab

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — Launcher form data resolves to one typed command without losing imported key edits
- [`saved_ssh_profile_appears_as_a_launcher_card_without_password_ui`](../../app/festerm/src/screens.rs) — Saved profiles render as launch cards without password prompts

Caveats:
- Launcher rows are UI surfaces, not live session records
- Launcher emits commands; it does not own workers or connection state
- Session start paths share one command model but vary in secret handling

## Profiles flow

Use for: The user opens, edits, or saves a profile from the launcher or profiles management screens.

- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — Renders the list/editor and dispatches profile commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Profile save, edit, launch, and credential actions are typed commands
- [`FesTermApp`](../../app/festerm/src/app.rs) — Routes profile commands through the window shell before startup

Evidence:
- [`profiles_row_menu_dispatches_profile_actions`](../../app/festerm/src/screens/profiles.rs) — Row actions route through the command model
- [`profiles_new_local_profile_flow_returns_a_save_profile_command`](../../app/festerm/src/screens/profiles.rs) — Creating a valid local profile yields a SaveProfile command

Caveats:
- Profile editor state is temporary UI state keyed by tab, not persisted live
- Save commands must preserve native-secret references and avoid stale credential reuse
- Pending edit/create state redirects the singleton Profiles tab directly into a draft

## Settings flow

Use for: The user opens Settings and toggles or drills into nested preferences.

- [`show_settings`](../../app/festerm/src/screens/settings.rs) — Renders settings rows and emits toggle or drill-in commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Settings actions are dispatched as typed app commands
- [`FesTermApp`](../../app/festerm/src/app.rs) — Owns the singleton settings surface and command dispatch loop

Evidence:
- [`settings_main_page_sections_follow_the_documented_order`](../../app/festerm/src/screens/settings.rs) — Layout matches the documented navigation flow
- [`settings_toggle_chip_layout_control_returns_the_toggle_command`](../../app/festerm/src/screens/settings.rs) — Toggle controls dispatch typed settings actions

Caveats:
- Settings is a singleton surface, not a session tab
- Sub-pages keep nested UI state in egui temp data and must reconcile with model-backed settings
- Navigation is a view concern; it must not mutate configuration without a typed command
