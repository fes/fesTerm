<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-2-flash", "sources": "10114e96d971230080e54979da5452bd4295b3c93298e4522e33d01dfac582b0"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns the shared iOS/Android mobile runtime, native lifecycle and input boundaries, saved/live host flows, documents, transfers, and platform evidence.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Native Lifecycle

Use for: Tracing startup, suspension, resume, app lock, or session retirement.

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — Builds the native event loop and creates the lifecycle, lock, and app startup path.
- [`build_lock`](../../app/festerm-mobile/src/runtime.rs) — Constructs the app lock with platform locker and lifecycle repaint callbacks.
- [`NativeLifecycle`](../../app/festerm-mobile/src/lib.rs) — Applies background suspension and sensitive-state lifecycle transitions.
- [`MobileApp`](../../app/festerm-mobile/src/lib.rs) — Composition root for shared mobile surfaces and application state.
- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — Owns transient SSH state, prompts, transport, and suspension retirement.
- [`ShellState`](../../app/festerm-mobile/src/shell.rs) — Owns top-level tabs and mobile shell transitions.

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — Proves suspension retires unfinished SSH sessions without repainting.

Caveats:
- Suspension retires the mobile transport; it is not proof of remote shell termination or intentional detach.

## Saved Host Resume

Use for: Selecting, attaching, recovering, refreshing, creating, or opening files for a saved host.

- [`HostUi`](../../app/festerm-mobile/src/host_clients.rs) — Owns host inventory, selection, launch review, reconnect, and worker state.
- [`selected_target`](../../app/festerm-mobile/src/host_clients.rs) — Rejects logical-session mismatch and non-resume attachment substitutions.
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — Resolves attach or recovery for an authorized selected saved target.
- [`files_admission_epoch`](../../app/festerm-mobile/src/host_clients.rs) — Requires the active unlocked foreground and a current lifecycle epoch.
- [`files_admitted_token`](../../app/festerm-mobile/src/host_clients.rs) — Rejects stale or cancelled file activity and refuses late work.
- [`open_files_for_active`](../../app/festerm-mobile/src/files_shell.rs) — Starts file activity only from an active admitted terminal host.

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — Checks exact logical identity and generation before create or resume.

Caveats:
- Saved inventory and discovery are not background or implicit operations.

## Live SSH Prototype

Use for: Connecting, authenticating, pumping, resizing, or disconnecting opt-in live SSH.

- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — Coordinates transient SSH sessions, trust prompts, and bounded transport.
- [`prompt_fixture`](../../app/festerm-mobile/src/live_ssh.rs) — Creates explicit changed-host and authentication test states.
- [`authentication_sheet`](../../app/festerm-mobile/src/forms.rs) — Hosts password and trust decisions outside terminal input.

Evidence:
- [`mobile_loopback_ssh_rejects_unknown_and_changed_hosts_before_authentication`](../../app/festerm-mobile/src/live_ssh/loopback_tests.rs) — Rejects unknown and changed fingerprints before authentication.

Caveats:
- Live SSH is opt-in and never the default offline fixture behavior.

## Documents And Transfers

Use for: Opening documents, preserving dirty state, saving, importing, or coordinating file transfers.

- [`Opening`](../../app/festerm-mobile/src/documents.rs) — Tracks document-open authority and canonical source state.
- [`View`](../../app/festerm-mobile/src/documents.rs) — Owns preview/edit state, history, and widget selection.
- [`save`](../../app/festerm-mobile/src/documents.rs) — Issues version-bound save operations and matching receipts.

Evidence:
- [`dirty_close_requires_the_matching_successful_save_receipt_and_cancel_clears_intent`](../../app/festerm-mobile/src/documents_tests.rs) — Makes dirty close receipt-bound and cancellation explicit.

Caveats:
- Saving must not silently overwrite provider or canonical content.

## Android IME Boundary

Use for: Changing Android keyboard mode, secure flags, fields, privacy cover, or JNI input routing.

- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — Owns Activity lifecycle, secure-window policy, IME, fields, and JNI input ownership.
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Checks custom/hidden IME exclusion, secure flags, and stale ownership.
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Checks Java/IME/JNI key routing and exactly-once emission.

Evidence:
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Custom and hidden modes exclude the system IME target.

Caveats:
- Custom and hidden modes must clear normal system IME ownership.
