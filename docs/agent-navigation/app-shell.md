<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "b0697bea55b7ab65fdcb19fcf878b29ffe4195e1947160cb9c1447656923d209"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns the desktop app shell, singleton launcher/settings/profiles surfaces, and the typed command flow that turns UI gestures into windows, tabs, and sessions.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Window root

Use for: When startup decides whether to restore a workspace or open the singleton Launcher

- [`FesTermApplication`](../../app/festerm/src/application.rs) — Process-wide window manager and egui app loop
- [`FesTermApp`](../../app/festerm/src/app.rs) — Per-window shell, native wiring, and singleton surfaces
- [`AppState`](../../app/festerm/src/tabs.rs) — Tab list and session/command policy owned by the shell

Evidence:
- [`default_configuration_starts_at_the_launcher`](../../app/festerm/src/app.rs) — New windows start at Launcher when no workspace is restored
- [`startup_workspace_replaces_the_default_local_session`](../../app/festerm/src/app.rs) — Saved workspace tabs replace the startup Launcher with restored session tabs

Caveats:
- Window and session concerns are split between the composition root and tab state.
- Workspace restore is opt-in and explicitly drops stale saved workspaces when disabled.
- Singleton surfaces are represented as tabs, not live sessions.

## Launcher flow

Use for: When the user clicks New Session or a launcher row and expects a validated command

- [`show_launcher`](../../app/festerm/src/screens.rs) — Renders launcher rows and returns typed session commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Single command model for launcher and session launch actions
- [`with_launcher`](../../app/festerm/src/tabs.rs) — Starts a window with the singleton launcher tab

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — Launcher form data is validated into one typed command without clobbering imports
- [`saved_ssh_profile_appears_as_a_launcher_card_without_password_ui`](../../app/festerm/src/screens.rs) — Saved profiles surface as cards without password prompts in the launcher

Caveats:
- Launcher rows are UI surfaces, not live session records.
- The launcher emits commands; it does not own connection state or runtime workers.
- Session start paths share the same command model but vary in secret handling.

## Profiles flow

Use for: When the user opens, edits, or saves a profile from launcher or profiles management screens

- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — Renders the profile list and editor and dispatches profile commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Profile save, edit, launch, and credential actions are typed commands
- [`FesTermApp`](../../app/festerm/src/app.rs) — Routes profile commands through the window shell before session startup

Evidence:
- [`profiles_row_menu_dispatches_profile_actions`](../../app/festerm/src/screens/profiles.rs) — Row actions from the Profiles list route through the command model
- [`profiles_new_local_profile_flow_returns_a_save_profile_command`](../../app/festerm/src/screens/profiles.rs) — Creating a valid local profile produces a typed SaveProfile command

Caveats:
- Profile editor state is temp UI data keyed by tab, not persisted live.
- Save commands must preserve native-secret references and avoid stale credential reuse.
- Profile edits can open an editor directly from launcher cards using pending-edit state.

## Settings flow

Use for: When the user opens Settings and toggles or drills into nested preferences

- [`show_settings`](../../app/festerm/src/screens/settings.rs) — Renders settings rows and emits toggle or drill-in commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Settings actions are dispatched as typed app commands
- [`FesTermApp`](../../app/festerm/src/app.rs) — Owns the singleton settings surface and command dispatch loop

Evidence:
- [`settings_main_page_sections_follow_the_documented_order`](../../app/festerm/src/screens/settings.rs) — The Settings page layout and order match the documented navigation flow
- [`settings_toggle_chip_layout_control_returns_the_toggle_command`](../../app/festerm/src/screens/settings.rs) — Toggle controls dispatch typed settings actions instead of mutating UI state directly

Caveats:
- Settings is a singleton surface with drill-in navigation, not a session tab.
- Sub-pages keep nested UI state in egui temp data and must reconcile with model-backed settings.
- Navigation is a view concern; it must not mutate configuration without a typed app command.
