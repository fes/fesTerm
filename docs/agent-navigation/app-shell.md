<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "f14f6853a411e1fe9f4e8232202f96ce8fb92bae8d92054b3fb0145f3dda5660"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns the desktop window composition root, singleton application surfaces, and typed command routing between tabs and live sessions.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Window root

Use for: The app is opening, restoring a saved workspace, or switching tabs while a window is active.

- [`FesTermApp`](../../app/festerm/src/app.rs) — Per-window composition root and startup tab bootstrap
- [`AppState`](../../app/festerm/src/tabs.rs) — Always-nonempty tabs and command/session policy

Evidence:
- [`startup_workspace_replaces_the_default_local_session`](../../app/festerm/src/app.rs) — Saved workspace tabs replace the launcher default
- [`default_configuration_starts_at_the_launcher`](../../app/festerm/src/app.rs) — New windows begin on the singleton Launcher

Caveats:
- Workspace restore is opt-in and stale saved workspaces are dropped when disabled.
- Singleton surfaces are tabs, not live sessions.
- Window lifecycle and session policy are split between FesTermApp and AppState.

## Launcher flow

Use for: The user clicks New Session or a launcher row and expects a validated launch command.

- [`show_launcher`](../../app/festerm/src/screens.rs) — Renders launcher rows and emits typed launch commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Single command model for launcher and session startup

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — Launcher form data resolves to one typed command without losing key edits

Caveats:
- Launcher rows are UI surfaces, not live session records.
- Launcher emits commands; it does not own workers or connection state.
- Session start paths share one command model but vary in secret handling.

## Profiles flow

Use for: The user opens, edits, or saves a profile from the launcher or profiles management screens.

- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — Renders the list/editor and dispatches profile commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Profile save, edit, launch, and credential actions are typed commands

Evidence:
- [`profiles_new_local_profile_flow_returns_a_save_profile_command`](../../app/festerm/src/screens/profiles.rs) — Creating a valid local profile yields a SaveProfile command

Caveats:
- Profile editor state is temporary UI state keyed by tab, not persisted live.
- Save commands must preserve native-secret references and avoid stale credential reuse.
- Pending edit/create state redirects the singleton Profiles tab directly into a draft.

## Settings flow

Use for: The user opens Settings and toggles or drills into nested preferences.

- [`show_settings`](../../app/festerm/src/screens/settings.rs) — Renders settings rows and emits toggle or drill-in commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Settings actions are dispatched as typed app commands

Evidence:
- [`settings_main_page_sections_follow_the_documented_order`](../../app/festerm/src/screens/settings.rs) — Layout matches the documented navigation flow

Caveats:
- Settings is a singleton surface, not a session tab.
- Sub-pages keep nested UI state in egui temp data and must reconcile with model-backed settings.
- Navigation is a view concern; it must not mutate configuration without a typed command.
