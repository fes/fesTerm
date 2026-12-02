<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "493c0099993bd89544ce5f242e7f0383aad467da4f5b323ce55f8e8ceff58d9e"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

The desktop shell owns the composition root, singleton surfaces, and the typed command flow that turns launcher, settings, profiles, and tabs into terminal-session behavior.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## App loop

Use for: A window starts, rebuilds, or dispatches screen actions during a frame.

- [`FesTermApp`](../../app/festerm/src/app.rs) — window root with app state, native sync, and singleton surfaces
- [`AppCommand`](../../app/festerm/src/tabs.rs) — typed action bus screens emit instead of mutating tabs directly

Evidence:
- [`docs/gui-design.md`](../../docs/gui-design.md) — documents singleton-surface and command-driven shell flow
- [`docs/ui-state-narrative.md`](../../docs/ui-state-narrative.md) — describes frame sequencing and state transitions

Caveats:
- Screen actions never mutate live tab state directly.
- Window and session concerns are split between the composition root and per-tab state.

## Launcher flow

Use for: The shell opens the launcher or profile editor and turns form state into session commands.

- [`show_launcher`](../../app/festerm/src/screens.rs) — renders startup launcher cards and emits session commands
- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — renders profile list/editor and submits app commands

Evidence:
- [`docs/gui-design.md`](../../docs/gui-design.md) — explains singleton launcher and command-oriented interaction model
- [`docs/ui-state-narrative.md`](../../docs/ui-state-narrative.md) — tracks user intent into screen state and dispatched commands

Caveats:
- The launcher is a screen view, not a session object.
- Profile editor state is kept in temporary UI data and keyed per tab.

## Settings remote access

Use for: Settings opens a drill-in page or desktop remote-access review is dispatched.

- [`show_settings`](../../app/festerm/src/screens/settings.rs) — renders settings rows and emits app commands for toggles and drill-ins
- [`Controller`](../../app/festerm/src/desktop_remote_access.rs) — backend execution, pending operations, and host snapshot state
- [`View`](../../app/festerm/src/desktop_remote_access.rs) — observable setup state, approvals, and share review status

Evidence:
- [`desktop_remote_access_master_checkbox_keeps_account_controls_conditional_and_reviewed`](../../app/festerm/src/desktop_remote_access/tests.rs) — toggle and account controls stay synchronized with the current draft
- [`desktop_remote_access_review_is_invalidated_by_any_draft_edit`](../../app/festerm/src/desktop_remote_access/tests.rs) — any draft edit invalidates a pending review before dispatch
- [`desktop_remote_access_final_scope_waits_for_real_contention_and_full_snapshot`](../../app/festerm/src/desktop_remote_access/native_tests.rs) — final enable scope waits for true contention and a full protected snapshot

Caveats:
- Remote access is gated by scope, review state, and lifecycle, not just the checkbox.
- The view is a snapshot; it does not assert live endpoint readiness.
- Share review must match target, original provenance, and current epoch.
