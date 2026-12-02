<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "03d1ee8a918c6174a1fac8a3516eeeb70db36600eb1870f3648dc9ae8e1059e8"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop window composition, singleton launcher/settings/profiles surfaces, and typed tab/session command routing for app-shell screens.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Window root

Use for: When startup decides whether to restore a workspace or open the singleton Launcher

- [`FesTermApp`](../../app/festerm/src/app.rs) — per-window shell, native wiring, and singleton surfaces
- [`AppState`](../../app/festerm/src/tabs.rs) — tab list and session policy owned by the app shell
- [`FesTermApplication`](../../app/festerm/src/application.rs) — process-wide window creation and startup restoration

Evidence:
- [`default_configuration_starts_at_the_launcher`](../../app/festerm/src/app.rs) — new windows start at the Launcher when no workspace is restored
- [`startup_workspace_replaces_the_default_local_session`](../../app/festerm/src/app.rs) — saved workspace tabs replace the startup Launcher with restored session tabs

Caveats:
- Window and session concerns are split between the composition root and tab state.
- Workspace restore is opt-in and explicitly drops stale saved workspaces when disabled.
- Singleton screens are represented as tabs, not active live sessions.

## Launcher flow

Use for: When the user clicks New Session or a launcher row and expects a validated command

- [`show_launcher`](../../app/festerm/src/screens.rs) — renders launcher rows and returns typed session commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — single command model for launcher and session launch actions
- [`with_launcher`](../../app/festerm/src/tabs.rs) — starts a window with the singleton launcher tab

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — launcher form data is validated into one typed command without clobbering imports
- [`saved_ssh_profile_appears_as_a_launcher_card_without_password_ui`](../../app/festerm/src/screens.rs) — saved profiles surface as cards without password prompts in the launcher

Caveats:
- Launcher rows are UI surfaces, not live session records.
- The launcher emits commands; it does not own connection state or runtime workers.
- Session start paths share the same command model but vary in secret handling.

## Profiles flow

Use for: When the user opens, edits, or saves a profile from launcher or profiles management screens

- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — renders the profile list and editor and dispatches profile commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — profile save, edit, launch, and credential actions are typed commands
- [`FesTermApp`](../../app/festerm/src/app.rs) — routes profile commands through the window shell before session startup

Evidence:
- [`profiles_row_menu_dispatches_profile_actions`](../../app/festerm/src/screens/profiles.rs) — row actions from the Profiles list route through the command model
- [`profiles_new_local_profile_flow_returns_a_save_profile_command`](../../app/festerm/src/screens/profiles.rs) — creating a valid local profile produces a typed SaveProfile command

Caveats:
- Profile editor state is temp UI data keyed by tab, not persisted live.
- Save commands must preserve native-secret references and avoid stale credential reuse.
- Profile edits can open an editor directly from launcher cards using pending-edit state.

## Settings flow

Use for: When the user opens Settings and toggles or drills into nested preferences

- [`show_settings`](../../app/festerm/src/screens/settings.rs) — renders settings rows and emits toggle or drill-in commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — settings actions are dispatched as typed app commands
- [`FesTermApp`](../../app/festerm/src/app.rs) — owns the singleton settings surface and command dispatch loop

Evidence:
- [`settings_main_page_sections_follow_the_documented_order`](../../app/festerm/src/screens/settings.rs) — the Settings page layout and order match the documented navigation flow
- [`settings_toggle_chip_layout_control_returns_the_toggle_command`](../../app/festerm/src/screens/settings.rs) — toggle controls dispatch typed settings actions instead of mutating UI state directly

Caveats:
- Settings is a singleton surface with drill-in navigation, not a session tab.
- Sub-pages keep nested UI state in egui temp data and must reconcile with model-backed settings.
- Navigation is a view concern; it must not mutate configuration without a typed app command.
