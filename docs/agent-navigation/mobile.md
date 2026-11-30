<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "61844045aa1d5587dffd0dd79306981c02c04333130a3c8ec9e0eca62d22a8c6"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns the shared mobile Rust runtime, saved-host continuation policy, and Android secure-input/file-transfer gates around lock, privacy, and native ownership.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Runtime shell

Use for: When the app boots or reattaches after lock/home, use this route to trace native loop and bridge setup.

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — Builds the native loop and installs lock, window, and keyboard bridges before first draw.
- [`show_tabs`](../../app/festerm-mobile/src/shell.rs) — Renders tabs after native bridges exist so shell actions can run in the same frame.

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Stale admissions are rejected after privacy invalidation instead of minting a fresh epoch.
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — Native suspension retires session state without waiting for a new UI frame.

Caveats:
- Lock, window, and keyboard bridges must exist before the first draw.
- Privacy invalidation can retire the active epoch without repainting the shell.
- Hardware keys and native shell ownership are installed before UI paint.

## Files pipeline

Use for: When a file or transfer pane opens, mutates, or re-enters after backgrounding, use this route to inspect admission and gating.

- [`FilesSession`](../../app/festerm-mobile/src/files.rs) — Owns pane state, listing generation, and transfer/remote-write admission checks.
- [`show`](../../app/festerm-mobile/src/files_ui.rs) — Renders transfer and conflict sheets and blocks mutation before explicit approval.

Evidence:
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Foreground retry after lock/home refreshes the epoch before admitting file actions.
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — File admissions become stale and invalid after privacy invalidation.

Caveats:
- Listings stay stale until generation matches the current request.
- Remote writes require explicit admission before upload or folder mutation.
- Transfer owners must refresh after lock/home instead of reusing stale admissions.

## Host policy

Use for: When a saved host profile resumes, attaches, or chooses create/attach/review behavior, use this route to inspect continuity rules.

- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — Loads a saved recipe and continues offline host flow without minting authority.
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — Resolves attach/recover/create policy using exact logical session and authorized generation.

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — Resume-only accepts only the same logical target with a fresh authorized generation.
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — Saved receipt continuation never asserts host enrollment while it still resolves context.

Caveats:
- Resume and attach compare exact logical generation and authority.
- Saved selection stays offline until discovery is explicitly re-enabled.
- Selection must not retarget to a different logical session or generation.

## Native trust

Use for: When debugging live SSH suspension or Android secure-input/JNI ownership, use this route to inspect native gates and ownership enforcement.

- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — Manages SSH terminal ownership, suspended state, and host session retirement across transitions.
- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — Lifecycle, keyboard-mode, secure-window, and JNI input ownership gates live here.

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — Suspended live sessions retire without waiting for a new frame or shell callback.
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Keyboard and IME flags remain native across secure-mode transitions and ownership swaps.

Caveats:
- Live session state must not leak across hidden or background transitions.
- JNI ownership checks reject stale or covered sequences instead of reusing them.
- Android keyboard and IME ownership remain native during secure-mode transitions.
