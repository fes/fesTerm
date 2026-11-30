<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "0b099bfd48eb97e466d6e2923f6d47d04e73aafa2e5928d3c46a728ec5f03d7f"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns the egui shell, singleton screens, and command-driven routing that wires window state, tabs, sessions, and remote-access workflows together.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## App loop

Use for: When a window starts, rebuilds, or dispatches screen actions during a frame.

- [`FesTermApp`](../../app/festerm/src/app.rs) — Composition root for window state and shell UI.
- [`logic`](../../app/festerm/src/app.rs) — Runs frame logic before rebuilding the app surface.
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Single command bus screens emit instead of mutating tab state directly.

Evidence:
- [`docs/gui-design.md`](../../docs/gui-design.md) — Documents the singleton-surface and command-driven shell flow.
- [`docs/ui-state-narrative.md`](../../docs/ui-state-narrative.md) — Describes how app state and frame logic are sequenced.

Caveats:
- Screen actions do not mutate live tab state directly.
- Window and session concerns stay split between the composition root and per-tab state.

## Settings routing

Use for: When Settings opens a drill-in page or a remote-access review is dispatched.

- [`SettingsPage`](../../app/festerm/src/screens/settings.rs) — Single-window Settings navigation state and drill-in page model.
- [`show_settings`](../../app/festerm/src/screens/settings.rs) — Renders the Settings surface and emits AppCommand values.
- [`show_session_sharing`](../../app/festerm/src/desktop_remote_access/view.rs) — Renders the share review and recovery controls without mutating the live target.

Evidence:
- [`desktop_remote_access_master_checkbox_keeps_account_controls_conditional_and_reviewed`](../../app/festerm/src/desktop_remote_access/tests.rs) — Toggle and account controls stay synchronized with the current draft.
- [`desktop_remote_access_review_is_invalidated_by_any_draft_edit`](../../app/festerm/src/desktop_remote_access/tests.rs) — Any draft edit invalidates a pending review before dispatch.

Caveats:
- Remote access is gated by scope, review state, and operating phase, not just the checkbox.
- The view is a snapshot; it does not prove live remote endpoint readiness.

## Native host flow

Use for: When the worker refreshes status, enables or disables the host, or reviews a share recovery.

- [`Controller`](../../app/festerm/src/desktop_remote_access.rs) — Owns backend execution, pending operations, and observed host snapshot state.
- [`Operation`](../../app/festerm/src/desktop_remote_access.rs) — Reviewed actions that trigger refresh, enable, disable, and share flows.
- [`show_session_sharing`](../../app/festerm/src/desktop_remote_access/view.rs) — Scoped session-sharing UX for exact-generation review and recovery.

Evidence:
- [`desktop_remote_access_native_refresh_never_promotes_legacy_or_enrolls_a_device`](../../app/festerm/src/desktop_remote_access/native_tests.rs) — Refresh cannot invent a live endpoint or enroll a device.
- [`desktop_remote_access_final_scope_waits_for_real_contention_and_full_snapshot`](../../app/festerm/src/desktop_remote_access/native_tests.rs) — Final enable scope waits for the true contention and full protected snapshot.
- [`desktop_remote_access_sharing_native_original_parse_and_origin_refuse_without_namespace`](../../app/festerm/src/desktop_remote_access/native_tests.rs) — Recovery parsing rejects malformed or unqualified original metadata.

Caveats:
- Native completion and final-scope checks are exact and expect the matching epoch.
- Observed host state and endpoint readiness are intentionally distinct in this flow.
- Share review must match the selected target, original provenance, and current epoch.

## Launcher and profiles

Use for: When the shell opens the launcher, tabs into the Profiles editor, or turns a form into a command.

- [`show_launcher`](../../app/festerm/src/screens.rs) — Builds the startup launcher and session entry points.
- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — Renders profile list and editor modes, then emits commands.
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Launchers and profile forms fan out into typed session start commands.

Evidence:
- [`docs/gui-design.md`](../../docs/gui-design.md) — Explains the singleton launcher, profiles, and command-oriented interaction model.
- [`docs/ui-state-narrative.md`](../../docs/ui-state-narrative.md) — Tracks how user intent becomes screen state and then dispatched commands.

Caveats:
- The launcher is a screen view, not a session object; it emits commands instead of owning live session state.
- Profile editor state is kept in temp UI data and resumed from the tab-local state key.
- Session launch parameters are intentionally split between tiny UI drafts and terminal-creation commands.
