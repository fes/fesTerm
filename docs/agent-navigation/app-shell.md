<!-- agent-navigation: {"domain": "app-shell", "generator": "2", "model": "mai-code-2-flash", "sources": "547e9bd7128cc5b4f8d4da889db50502a2eba39f39327ac51bd6a43c53cc10c4"} -->
# Desktop application shell and screens

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns the multi-window egui shell, singleton screens, typed command dispatch, remote-access state, and report-only SFTP recovery.

Canonical docs: [docs/gui-design.md](../../docs/gui-design.md), [docs/ui-state-narrative.md](../../docs/ui-state-narrative.md)

## Application composition

Use for: Tracing startup, multi-window ownership, frame lifecycle, workspace restore, or cross-window tab policy.

- [`FesTermApplication`](../../app/festerm/src/application.rs) — Process-level owner of windows and cross-window policy.
- [`FesTermApplication`](../../app/festerm/src/application.rs) — eframe raw-input, logic, and UI delegation live in its App implementation.
- [`FesTermApp`](../../app/festerm/src/app.rs) — Per-window composition root, startup, frame logic, and UI.
- [`FesTermApp`](../../app/festerm/src/app.rs) — with_configuration and frame_logic/ui_content anchor startup and frame flow.
- [`AppState`](../../app/festerm/src/tabs.rs) — Always-nonempty tab model, active tab, and session policy.
- [`AppCommand`](../../app/festerm/src/tabs.rs) — Typed command contract shared by all invocation surfaces.
- [`AppState`](../../app/festerm/src/tabs.rs) — dispatch applies commands centrally; AppState implementations contain session policy.

Evidence:
- [`startup_workspace_replaces_the_default_local_session`](../../app/festerm/src/app.rs) — Restored workspace tabs replace the fresh-window default.
- [`default_configuration_starts_at_the_launcher`](../../app/festerm/src/app.rs) — Fresh no-workspace windows begin on the singleton Launcher.

Caveats:
- A live session or PTY is not duplicated when moving tabs or opening windows.

## Screen command flow

Use for: Changing Launcher, Profiles, Settings, or routing a UI action into AppCommand and AppState.

- [`show_launcher`](../../app/festerm/src/screens.rs) — Launcher UI validates launch inputs and emits typed commands.
- [`show_profiles`](../../app/festerm/src/screens/profiles.rs) — Profile list and staged editor dispatch profile mutations.
- [`ProfilesScreenMode`](../../app/festerm/src/screens/profiles.rs) — Tab-local create/edit state for staged profile drafts.
- [`SettingsViewModel`](../../app/festerm/src/screens/settings.rs) — Model snapshot supplied to the singleton Settings surface.
- [`show_settings`](../../app/festerm/src/screens/settings.rs) — Settings navigation and controls emit typed commands.
- [`AppState`](../../app/festerm/src/tabs.rs) — Dispatch is the final owner of tab, launch, profile, and settings policy.

Evidence:
- [`key_file_import_launcher_routes_exactly_and_fences_edits_mode_destination_and_submit`](../../app/festerm/src/screens.rs) — Launcher key-import routing preserves edits and exact submit behavior.
- [`profiles_new_local_profile_flow_returns_a_save_profile_command`](../../app/festerm/src/screens/profiles.rs) — Valid local profile creation resolves to SaveProfile.
- [`docs/gui-design.md`](../../docs/gui-design.md) — Documents singleton surfaces and interaction conventions.

Caveats:
- Launcher and Profiles are UI surfaces, not live session or profile records.

## Remote access state

Use for: Debugging desktop remote access enablement, sharing, repair, account, or native setup transitions.

- [`Controller`](../../app/festerm/src/desktop_remote_access.rs) — Foreground state machine for observations, consent, sharing, and worker results.
- [`Action`](../../app/festerm/src/desktop_remote_access.rs) — Explicit requests for access, refresh, review, sharing, and repair.
- [`View`](../../app/festerm/src/desktop_remote_access.rs) — Presentation-only status and review snapshot; it is not authority.
- [`execute`](../../app/festerm/src/desktop_remote_access/automatic.rs) — Protected automatic enable/disable/update reduction logic.
- [`Native`](../../app/festerm/src/desktop_remote_access/native.rs) — Native backend boundary implementing scoped OS and setup operations.
- [`show`](../../app/festerm/src/desktop_remote_access/view.rs) — Renders settings status and emits no implicit worker operations.
- [`show_session_sharing`](../../app/festerm/src/desktop_remote_access/view.rs) — Exact-target session-sharing presentation and controls.

Evidence:
- [`desktop_remote_access_share_and_unshare_never_substitute_pid_or_metadata_authority`](../../app/festerm/src/desktop_remote_access/tests.rs) — Sharing stays bound to the selected exact target.
- [`desktop_remote_access_settings_render_is_inert_and_device_debug_is_redacted`](../../app/festerm/src/desktop_remote_access/tests.rs) — Rendering cannot authorize state changes or expose device data.

Caveats:
- Review, draft edits, refresh, and successful observation are distinct fences.

## Interrupted SFTP recovery

Use for: Tracing durable interrupted-upload reports, acknowledgements, or active-upload inspection guards.

- [`Ledger`](../../app/festerm/src/sftp_recovery.rs) — Durable report-store owner for begin, list, and acknowledge operations.
- [`sink`](../../app/festerm/src/sftp_recovery.rs) — Upload sink checkpoints publication and retirement of interrupted reports.
- [`RecoveryView`](../../app/festerm/src/sftp_recovery.rs) — Foreground report-loading, review, copy, inspect, and acknowledgement state.

Evidence:
- [`upload_recovery_startup_close_review_and_acknowledge_are_report_only`](../../app/festerm/src/sftp_recovery.rs) — Startup and acknowledgement remain observational and never treat close as consent.

Caveats:
- A report only means publication may have occurred; it is not proof or retry authority.
