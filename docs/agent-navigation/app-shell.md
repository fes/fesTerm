<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "5fb41ee7d33599bccff1f0440de6e311937a0990475f7e4ccce2d5e34b1daaa1"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns the per-window app shell, singleton launcher/profile/settings surfaces, and the typed command flow that starts, restores, and renders terminal sessions and desktop remote-access setup.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Window startup

Use for: A new window opens or restores saved tabs from workspace state.

- [`FesTermApp`](../../app/festerm/src/app.rs) — Per-window composition root and startup tab bootstrap.
- [`AppState`](../../app/festerm/src/tabs.rs) — Always-nonempty tab model and session command policy.

Evidence:
- [`startup_workspace_replaces_the_default_local_session`](../../app/festerm/src/app.rs) — Saved workspace tabs replace the launcher default.
- [`default_configuration_starts_at_the_launcher`](../../app/festerm/src/app.rs) — Fresh windows begin on the singleton Launcher.

Caveats:
- Workspace restore is opt-in and stale saved workspaces are dropped when disabled.
- Singleton surfaces are tabs, not live sessions.
- Lifecycle and session policy are split between FesTermApp and AppState.

## Launcher flow

Use for: The user clicks New Session or chooses a launcher row and expects a validated launch command.

- [`show_launcher`](../../app/festerm/src/screens.rs) — Renders launcher rows and emits typed launch commands.
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Single command model shared by launcher and session startup.

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — Launcher form data resolves to one command without losing key edits.
- [`docs/gui-design.md`](../../docs/gui-design.md) — Interaction conventions define the singleton launcher and launch model.

Caveats:
- Launcher rows are UI surfaces, not live session records.
- Launcher emits commands; it does not own workers or connection state.
- Session start paths share one command model but vary in secret handling.

## Profiles flow

Use for: The user opens, edits, or saves a profile from the launcher or profiles surfaces.

- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — Renders the list/editor and dispatches profile commands.
- [`ProfilesScreenMode`](../../app/festerm/src/screens/profiles.rs) — Current staged editor state for create and edit flows.

Evidence:
- [`profiles_new_local_profile_flow_returns_a_save_profile_command`](../../app/festerm/src/screens/profiles.rs) — Creating a valid local profile yields a SaveProfile command.
- [`docs/ui-state-narrative.md`](../../docs/ui-state-narrative.md) — Profile editing is staged, then committed via typed save commands.

Caveats:
- Profile editor state is temporary UI state keyed by tab, not persisted live.
- Save commands must preserve native-secret references and avoid stale credential reuse.
- Pending edit/create state redirects the singleton Profiles tab directly into a draft.

## Settings flow

Use for: The user opens Settings and toggles or drills into nested preferences.

- [`show_settings`](../../app/festerm/src/screens/settings.rs) — Renders settings rows and emits toggle or drill-in commands.
- [`SettingsViewModel`](../../app/festerm/src/screens/settings.rs) — Current settings state passed to the singleton Settings surface.

Evidence:
- [`settings_main_page_sections_follow_the_documented_order`](../../app/festerm/src/screens/settings.rs) — Layout matches the documented navigation flow.
- [`docs/gui-design.md`](../../docs/gui-design.md) — Settings navigation is singleton-driven and must remain model-backed.

Caveats:
- Settings is a singleton surface, not a session tab.
- Sub-pages keep nested UI state in egui temp data and must reconcile with model-backed settings.
- Navigation is a view concern; it must not mutate configuration without a typed command.

## Remote access

Use for: The user enables, repairs, or shares a local session through the app shell.

- [`Controller`](../../app/festerm/src/desktop_remote_access.rs) — State machine for enablement, repair, and exact-session sharing.
- [`Action`](../../app/festerm/src/desktop_remote_access.rs) — Typed commands that request access changes and share operations.
- [`View`](../../app/festerm/src/desktop_remote_access.rs) — Rendered status, failures, and review state for the settings surface.

Evidence:
- [`desktop_remote_access_share_and_unshare_never_substitute_pid_or_metadata_authority`](../../app/festerm/src/desktop_remote_access/tests.rs) — Sharing actions remain exact and do not invent metadata authority.
- [`desktop_remote_access_settings_render_is_inert_and_device_debug_is_redacted`](../../app/festerm/src/desktop_remote_access/tests.rs) — Render-only remote-access settings never mutate state without explicit review.

Caveats:
- Remote-access setup is a protected state machine; observations and actions must not be inferred from generic errors.
- Exact-session sharing is scoped to a specific target generation and must not silently switch to another session.
- The app shell routes access changes through typed commands so the host-side state machine stays authoritative.
