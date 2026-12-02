<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "043933300c84e88dec1b66edb68c819bfa3eb0ca3b023fb082865219e22c4d8d"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

The app-shell owns the composition root, singleton screens, and typed command flow that turns launcher, settings, and profile actions into session and workspace behavior.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Window root

Use for: Startup, window creation, or workspace restore needs the composition hierarchy.

- [`new`](../../app/festerm/src/application.rs) — Builds the primary window and root application policy.
- [`FesTermApp`](../../app/festerm/src/app.rs) — Per-window state, singleton surfaces, and native sync.
- [`with_launcher`](../../app/festerm/src/tabs.rs) — Starts the default singleton Launcher tab.

Evidence:
- [`new`](../../app/festerm/src/application.rs) — Creates the process-wide window list and config coherence.
- [`docs/gui-design.md`](../../docs/gui-design.md) — Describes singleton-surface and command-driven shell flow.

Caveats:
- Window and session concerns are split between the composition root and tab state.
- Singleton screens are routed as tab content, not live sessions.

## Launcher flow

Use for: The user opens New Session or activates a launcher card.

- [`show_launcher`](../../app/festerm/src/screens.rs) — Renders launch cards and returns typed session commands.
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Typed action bus screens emit instead of mutating tabs directly.
- [`dispatch`](../../app/festerm/src/tabs.rs) — Single command-handling path for launcher and session launches.

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — Proves launcher forms route destination edits into a single command.
- [`saved_ssh_profile_appears_as_a_launcher_card_without_password_ui`](../../app/festerm/src/screens.rs) — Shows saved profiles render as launcher entry points.

Caveats:
- Launcher rows are UI surfaces, not session objects.
- The launcher is a screen view; it does not own connection state.

## Profiles flow

Use for: The user opens, edits, or saves a profile from the launcher or profiles tab.

- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — Renders the profile list/editor and dispatches profile commands.
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Profile save, edit, and launch actions are typed commands.
- [`dispatch`](../../app/festerm/src/tabs.rs) — Applies profile actions without mutating UI state directly.

Evidence:
- [`profiles_new_local_profile_flow_returns_a_save_profile_command`](../../app/festerm/src/screens/profiles.rs) — Ensures a new profile flow emits a typed save command.
- [`profiles_row_menu_dispatches_profile_actions`](../../app/festerm/src/screens/profiles.rs) — Validates row actions dispatch through the same command model.

Caveats:
- Profile editor state is temporary UI data keyed by tab, not persisted live.
- Save commands must preserve secret references and avoid stale credential reuse.

## Settings flow

Use for: The user opens Settings or a nested preferences drill-in page.

- [`show_settings`](../../app/festerm/src/screens/settings.rs) — Renders settings rows and emits toggle or drill-in commands.
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Settings actions are dispatched as typed app commands.
- [`FesTermApp`](../../app/festerm/src/app.rs) — Owns singleton Settings state and cross-window shell controls.

Evidence:
- [`settings_main_page_sections_follow_the_documented_order`](../../app/festerm/src/screens/settings.rs) — Verifies the main Settings layout and navigation order.
- [`settings_toggle_chip_layout_control_returns_the_toggle_command`](../../app/festerm/src/screens/settings.rs) — Proves toggles dispatch typed settings actions.

Caveats:
- Settings is a singleton surface with drill-in navigation, not a session tab.
- Some sub-pages are transient UI state; they must reconcile with model-backed settings.
