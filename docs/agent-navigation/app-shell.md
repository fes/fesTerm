<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-1.1-flash", "sources": "b1b0a052d2a4e5e16fa49deee74b946fc08e24a8d6aa4d13fa152a3b53953d19"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

The desktop app shell owns settings, remote-access consent, and native host coordination across the GUI, worker, and session-sharing flows.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Settings routing

Use for: When Settings opens the remote access page or a screen action is dispatched.

- [`app/festerm/src/screens/settings.rs`](../../app/festerm/src/screens/settings.rs) — Routes the RemoteAccess page through the app command pipeline.
- [`show`](../../app/festerm/src/desktop_remote_access/view.rs) — Renders the toggle, account chooser, diagnostics, and sign-in controls.
- [`Action`](../../app/festerm/src/desktop_remote_access.rs) — App commands from access review, sign-in, and editing flows.

Evidence:
- [`desktop_remote_access_master_checkbox_keeps_account_controls_conditional_and_reviewed`](../../app/festerm/src/desktop_remote_access/tests.rs) — Toggle and account controls stay synchronized with the current draft.
- [`desktop_remote_access_review_is_invalidated_by_any_draft_edit`](../../app/festerm/src/desktop_remote_access/tests.rs) — Any draft edit invalidates a pending review before dispatch.

Caveats:
- Screen actions emit AppCommand values instead of mutating state directly.
- The view is a recorded snapshot, not a promise of current endpoint readiness.
- Access toggles are gated by scope, review state, and operating phase.

## Native host flow

Use for: When the worker refreshes status, enables or disables the host, or updates the signed bundle.

- [`Controller`](../../app/festerm/src/desktop_remote_access.rs) — Owns backend execution, pending operations, and snapshoted state.
- [`Operation`](../../app/festerm/src/desktop_remote_access.rs) — Reviewed actions that trigger refresh, enable, update, or disable flows.
- [`acquire`](../../app/festerm/src/desktop_remote_access/native.rs) — Authenticates the current bundle and verifies host state before effects.

Evidence:
- [`desktop_remote_access_native_refresh_never_promotes_legacy_or_enrolls_a_device`](../../app/festerm/src/desktop_remote_access/native_tests.rs) — Refresh cannot invent a live endpoint or enroll a device.
- [`desktop_remote_access_final_scope_waits_for_real_contention_and_full_snapshot`](../../app/festerm/src/desktop_remote_access/native_tests.rs) — Final enable scope waits for true contention and a full protected snapshot.

Caveats:
- Native completion and final-scope checks are exact and must match the expected epoch.
- Failure logs classify only bounded exact codes; no interpolated URLs or credentials.
- Observed state and host readiness are intentionally separate in this flow.

## Session sharing

Use for: When a session is shared, resumed, or recovered across tabs and profiles.

- [`show_session_sharing`](../../app/festerm/src/desktop_remote_access/view.rs) — Renders share review, recovery, and status controls without mutating the live target.
- [`ShareTarget`](../../app/festerm/src/desktop_remote_access.rs) — Target session identity and source metadata used in a share review.

Evidence:
- [`desktop_remote_access_sharing_reviewed_recovery_uses_selected_target_and_typed_original`](../../app/festerm/src/desktop_remote_access/tests.rs) — Reviewed recovery keeps the selected target and original typed value.
- [`desktop_remote_access_sharing_native_original_parse_and_origin_refuse_without_namespace`](../../app/festerm/src/desktop_remote_access/native_tests.rs) — Recovery parsing refuses malformed or unqualified original metadata.

Caveats:
- Share review is invalidated by stale epoch, target, or current-share changes.
- Operation metadata is distinct from the live session lifecycle and host status.
- Recovery requires a valid authority match and original provenance, not just any share target.
