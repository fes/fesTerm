<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "d1c02785e5a7ab9cdf67becf1b479a9b6a0efd7a6ee158cab56f88ddeebba308"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Per-window app shell, singleton launcher/profile/settings surfaces, and desktop remote-access setup for the native host and sharing flow.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Window startup

Use for: A new window opens or restores saved tabs from workspace state.

- [`FesTermApp`](../../app/festerm/src/app.rs) — Per-window composition root and startup tab bootstrap.
- [`AppState`](../../app/festerm/src/tabs.rs) — Always-nonempty tab model and session command policy.

Evidence:
- [`startup_workspace_replaces_the_default_local_session`](../../app/festerm/src/app.rs) — Saved workspace tabs replace the launcher default.
- [`default_configuration_starts_at_the_launcher`](../../app/festerm/src/app.rs) — Fresh windows begin on the singleton Launcher.

Caveats:
- Workspace restore is opt-in and stale workspaces are dropped when disabled.
- Singleton surfaces are tabs, not live sessions.
- Lifecycle and session policy are split between FesTermApp and AppState.

## Launcher flow

Use for: The user clicks New Session or chooses a launcher row and expects a validated launch command.

- [`show_launcher`](../../app/festerm/src/screens.rs) — Renders launcher rows and emits typed launch commands.
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Single command model for launcher and session startup.

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — Launcher form data resolves to one command without losing key edits.

Caveats:
- Launcher rows are UI surfaces, not live session records.
- Launcher emits commands; it does not own workers or connection state.
- Session start paths share one command model but vary in secret handling.

## Profiles flow

Use for: The user opens, edits, or saves a profile from the launcher or profiles surfaces.

- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — Renders the editor and dispatches profile commands.
- [`ProfilesScreenMode`](../../app/festerm/src/screens/profiles.rs) — Current staged editor state for create and edit flows.

Evidence:
- [`profiles_new_local_profile_flow_returns_a_save_profile_command`](../../app/festerm/src/screens/profiles.rs) — Creating a valid local profile yields a save command.

Caveats:
- Profile editor state is temporary UI state keyed by tab, not persisted live.
- Save commands must preserve native-secret references and avoid stale credential reuse.
- Pending edit/create state redirects the singleton Profiles tab directly into a draft.

## Settings flow

Use for: The user opens Settings and toggles or drills into nested preferences.

- [`show_settings`](../../app/festerm/src/screens/settings.rs) — Renders Settings rows and emits toggle or drill-in commands.
- [`SettingsViewModel`](../../app/festerm/src/screens/settings.rs) — Current settings state passed to the singleton Settings surface.

Evidence:
- [`settings_main_page_sections_follow_the_documented_order`](../../app/festerm/src/screens/settings.rs) — Layout matches the documented navigation flow.

Caveats:
- Settings is a singleton surface, not a session tab.
- Sub-pages keep nested UI state in egui temp data and must reconcile with model-backed settings.
- Navigation is a view concern; it must not mutate configuration without a typed command.

## Remote access

Use for: The user enables desktop remote access, signs in, or reviews a shared running session.

- [`AppCommand`](../../app/festerm/src/tabs.rs) — Routes Settings actions into local remote-access commands.
- [`Controller`](../../app/festerm/src/desktop_remote_access.rs) — Owns the native host state machine, repair workflow, and sharing operations.
- [`show`](../../app/festerm/src/desktop_remote_access/view.rs) — Renders the Settings panel and review prompts for the host and share targets.

Evidence:
- [`desktop_remote_access_enable_observation_warning_keeps_confirmed_phase_and_setup`](../../app/festerm/src/desktop_remote_access/tests.rs) — A failed observation keeps confirmed scope and setup state intact.
- [`desktop_remote_access_setup_completion_does_not_mask_cancel_or_scope_failure`](../../app/festerm/src/desktop_remote_access/tests.rs) — Completion must not hide cancel or scope failures.
- [`desktop_remote_access_review_is_invalidated_by_any_draft_edit`](../../app/festerm/src/desktop_remote_access/tests.rs) — Any draft change invalidates an existing review before work can proceed.

Caveats:
- The controller is stateful and deliberately fences stale operations with exact epochs and review tokens.
- The UI can only request actions; a real host invocation must pass through the controller and native backend.
- Share targets and host state are separate authority boundaries and must not be inferred from metadata alone.
