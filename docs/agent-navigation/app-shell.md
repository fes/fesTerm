<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "7d4ac0befe9c6504043ad8f89c00b9f416610d4c0d23177a7a8e8a0057c81803"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop application shell and singleton launcher/settings/profile surfaces that turn gestures into typed session commands and window/tab state.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Window root

Use for: Opening a window, restoring a saved workspace, or switching tabs while app state is active.

- [`FesTermApplication`](../../app/festerm/src/application.rs) — process-wide window manager and cross-window policy
- [`FesTermApp`](../../app/festerm/src/app.rs) — per-window shell and startup tab bootstrap
- [`AppState`](../../app/festerm/src/tabs.rs) — tab list and session/command policy owned by the shell

Evidence:
- [`startup_workspace_replaces_the_default_local_session`](../../app/festerm/src/app.rs) — saved workspace tabs replace the startup Launcher
- [`default_configuration_starts_at_the_launcher`](../../app/festerm/src/app.rs) — new windows start at the singleton Launcher

Caveats:
- window and session concerns are split between the composition root and tab state
- workspace restore is opt-in and drops stale saved workspaces when disabled
- singleton surfaces are represented as tabs, not live sessions

## Launcher flow

Use for: The user clicks New Session or a launcher row and expects a validated command.

- [`show_launcher`](../../app/festerm/src/screens.rs) — renders launcher rows and emits typed launch commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — single command model for launcher and session launch actions
- [`with_launcher`](../../app/festerm/src/tabs.rs) — starts a window with the singleton launcher tab

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — launcher form data resolves to a single typed command
- [`saved_ssh_profile_appears_as_a_launcher_card_without_password_ui`](../../app/festerm/src/screens.rs) — saved profiles render as cards without password prompts

Caveats:
- launcher rows are UI surfaces, not live session records
- the launcher emits commands; it does not own connection state or runtime workers
- session start paths share one command model but vary in secret handling

## Profiles flow

Use for: The user opens, edits, or saves a profile from launcher or profiles management screens.

- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — renders the list/editor and dispatches profile commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — profile save, edit, launch, and credential actions are typed commands
- [`FesTermApp`](../../app/festerm/src/app.rs) — routes profile commands through the window shell before startup

Evidence:
- [`profiles_row_menu_dispatches_profile_actions`](../../app/festerm/src/screens/profiles.rs) — row actions from the Profiles list route through the command model
- [`profiles_new_local_profile_flow_returns_a_save_profile_command`](../../app/festerm/src/screens/profiles.rs) — creating a valid local profile produces a SaveProfile command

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
- [`settings_main_page_sections_follow_the_documented_order`](../../app/festerm/src/screens/settings.rs) — main page layout and order match the documented navigation flow
- [`settings_toggle_chip_layout_control_returns_the_toggle_command`](../../app/festerm/src/screens/settings.rs) — toggle controls dispatch typed settings actions instead of mutating UI state directly

Caveats:
- settings is a singleton surface, not a session tab
- sub-pages keep nested UI state in egui temp data and must reconcile with model-backed settings
- navigation is a view concern; it must not mutate configuration without a typed command
