<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "85334dcdac7dface05c1b47e90339fc097634c708e6d1e34bda522edd826b3af"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Shared mobile runtime for iOS/Android hosts, saved-profile continuity, and native safety gates around lock, privacy, and ownership transitions.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Runtime shell

Use for: App boots or reattaches after lock/home and the shell is about to draw.

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — Boots the native loop and installs lock, window, and keyboard bridges.
- [`show_tabs`](../../app/festerm-mobile/src/shell.rs) — Renders the tab shell only after native bridges and host state are ready.

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Privacy invalidation retires stale admissions without minting a new epoch.
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — Suspension drops live session state without waiting for a fresh UI frame.

Caveats:
- Lock, window, and keyboard bridges must exist before the first draw.
- Privacy invalidation can retire the active epoch without repainting the shell.
- Hardware keys and native shell ownership are installed before UI paint.

## Files pipeline

Use for: File actions, transfer panes, or remote writes open after backgrounding or lock/home.

- [`FilesSession`](../../app/festerm-mobile/src/files.rs) — Owns pane state, listing generation, and transfer or remote-write admission.
- [`show`](../../app/festerm-mobile/src/files_ui.rs) — Renders transfer sheets and blocks mutation before approval.

Evidence:
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Foreground retry after lock/home refreshes the epoch before admitting file actions.
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — File admissions become stale and invalid after privacy invalidation.

Caveats:
- Listings stay stale until generation matches the current request.
- Remote writes require explicit admission before upload or folder mutation.
- Transfer owners must refresh after lock/home instead of reusing stale admissions.

## Host policy

Use for: A saved host profile resumes, attaches, or chooses create/attach/review behavior.

- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — Loads a saved recipe and continues the offline host flow without minting authority.
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — Resolves attach/recover/create policy from the exact logical session and generation.

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — Resume-only accepts only the same logical target with a fresh authorized generation.
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — Saved receipt continuation never asserts host enrollment while context is still resolving.

Caveats:
- Resume and attach compare exact logical generation and authority.
- Saved selection stays offline until discovery is explicitly re-enabled.
- Selection must not retarget to a different logical session or generation.

## Native trust

Use for: Live SSH suspension or Android secure-input and JNI ownership transitions are in play.

- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — Owns SSH terminal state, suspended shutdown, and host-session retirement.
- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — Gatekeeps keyboard mode, IME target, secure window flags, and ownership transitions.

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — Suspended live sessions retire without waiting for a new frame or shell callback.
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Window IME target and secure flags stay correct across keyboard-mode transitions.

Caveats:
- Live session state must not leak across hidden or background transitions.
- JNI ownership checks reject stale or covered sequences instead of reusing them.
- Android keyboard and IME ownership remain native during secure-mode transitions.
