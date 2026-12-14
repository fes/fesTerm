<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "80b9e06788544566b028405ff45c52bb81a7faf296cad479da2bf0b7bb4914c4"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Desktop application shell and screens own the window root, typed command routing, singleton surfaces, and session lifecycle across tabs and panes.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Window startup

Use for: A new window opens, restores saved tabs, or reactivates the active tab.

- [`FesTermApp`](../../app/festerm/src/app.rs) — Per-window composition root and startup tab bootstrap
- [`AppState`](../../app/festerm/src/tabs.rs) — Always-nonempty tab model and command/session policy

Evidence:
- [`startup_workspace_replaces_the_default_local_session`](../../app/festerm/src/app.rs) — Saved workspace tabs replace the launcher default
- [`default_configuration_starts_at_the_launcher`](../../app/festerm/src/app.rs) — Fresh windows begin on the singleton Launcher

Caveats:
- Workspace restore is opt-in and stale saved workspaces are dropped when disabled.
- Singleton surfaces are tabs, not live sessions.
- Window lifecycle and session policy are split between FesTermApp and AppState.

## Launcher flow

Use for: The user clicks New Session or a launcher row and expects a validated launch command.

- [`show_launcher`](../../app/festerm/src/screens.rs) — Renders launcher rows and emits typed launch commands
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Single command model for launcher and session startup

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — Launcher form data resolves to one command without losing key edits

Caveats:
- Launcher rows are UI surfaces, not live session records.
- Launcher emits commands; it does not own workers or connection state.
- Session start paths share one command model but vary in secret handling.

## Profiles flow

Use for: The user opens, edits, or saves a profile from the launcher or profiles screens.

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
- [`SettingsViewModel`](../../app/festerm/src/screens/settings.rs) — Current settings state passed to the singleton Settings surface

Evidence:
- [`settings_main_page_sections_follow_the_documented_order`](../../app/festerm/src/screens/settings.rs) — Layout matches the documented navigation flow

Caveats:
- Settings is a singleton surface, not a session tab.
- Sub-pages keep nested UI state in egui temp data and must reconcile with model-backed settings.
- Navigation is a view concern; it must not mutate configuration without a typed command.

## Remote access

Use for: Desktop access is enabled, repaired, or reviewed for local-host sharing and file access.

- [`Action`](../../app/festerm/src/desktop_remote_access.rs) — Remote access actions and review state transitions
- [`Controller`](../../app/festerm/src/desktop_remote_access.rs) — Native host lifecycle, repair prompts, and access state tracking

Evidence:
- [`guided_repair_preserves_off_and_never_installs_an_absent_host`](../../app/festerm/src/desktop_remote_access/automatic_tests.rs) — Repair logic avoids enabling absent or stale host setup
- [`guided_repair_requires_confirmation_for_upgrades_and_permission_edits`](../../app/festerm/src/desktop_remote_access/automatic_tests.rs) — Permission and version changes require review before mutation

Caveats:
- Observations are boundary-checked; stale or uncertain state must refresh before mutating.
- Native host enablement and permissions are treated as consented, not inferred from UI state.
- Repair and pending operations can leave access off while the queue drains.
