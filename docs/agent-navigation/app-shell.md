<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "441a37d6840d3a0aee759d3c94826bfe156fefd812de320edd5ee931d4ea89fd"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Window composition root and command-driven app shell for tabs, singleton screens, and profile/settings actions.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Window root

Use for: Startup, window creation, or workspace restore needs the composition hierarchy.

- [`FesTermApp`](../../app/festerm/src/app.rs) — Per-window composition root with singleton surfaces and native sync
- [`AppState`](../../app/festerm/src/tabs.rs) — Owns tab collection and the command-driven session policy

Evidence:
- [`new`](../../app/festerm/src/application.rs) — Creates the process-wide window list and configuration coherence
- [`with_launcher`](../../app/festerm/src/tabs.rs) — Starts the default singleton Launcher tab for a clean workspace

Caveats:
- Window and session concerns are split between the composition root and tab state.
- Singleton screens are routed as tabs, not live sessions.

## Launcher flow

Use for: The user opens New Session or activates a launcher card.

- [`show_launcher`](../../app/festerm/src/screens.rs) — Renders launch cards and returns typed session commands
- [`dispatch`](../../app/festerm/src/tabs.rs) — Single command-handling path for launcher and session launches

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — Launcher forms route destination edits into one command
- [`saved_ssh_profile_appears_as_a_launcher_card_without_password_ui`](../../app/festerm/src/screens.rs) — Saved profiles render as launcher entry points

Caveats:
- Launcher rows are UI surfaces, not session objects.
- The launcher is a screen view; it does not own connection state.

## Profiles flow

Use for: The user opens, edits, or saves a profile from the launcher or profiles tab.

- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — Renders the profile list and editor and dispatches profile commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Profile save, edit, and launch actions are typed commands

Evidence:
- [`profiles_row_menu_dispatches_profile_actions`](../../app/festerm/src/screens/profiles.rs) — Validates row actions dispatch through the same command model
- [`profiles_new_local_profile_flow_returns_a_save_profile_command`](../../app/festerm/src/screens/profiles.rs) — Ensures a new profile flow emits a typed save command

Caveats:
- Profile editor state is temporary UI data keyed by tab, not persisted live.
- Save commands must preserve secret references and avoid stale credential reuse.

## Settings flow

Use for: The user opens Settings or a nested preferences drill-in page.

- [`show_settings`](../../app/festerm/src/screens/settings.rs) — Renders settings rows and emits toggle or drill-in commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Settings actions are dispatched as typed app commands

Evidence:
- [`settings_main_page_sections_follow_the_documented_order`](../../app/festerm/src/screens/settings.rs) — Verifies the main Settings layout and navigation order
- [`settings_toggle_chip_layout_control_returns_the_toggle_command`](../../app/festerm/src/screens/settings.rs) — Proves toggles dispatch typed settings actions

Caveats:
- Settings is a singleton surface with drill-in navigation, not a session tab.
- Transient sub-pages must reconcile with model-backed settings.
