<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "e8fab65b75c0407fc730d00db4c26df3095be9aff17b06df6ef36bdddcb44c89"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

The mobile domain owns the shared iOS/Android Rust runtime, saved-host continuity, and native safety gates that keep lock, privacy, and JNI ownership transitions coherent.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Runtime shell

Use for: When the app boots or reattaches after lock/home, trace the native loop and shell bridge setup.

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — boots native loop and installs lock, window, and keyboard bridges
- [`show_tabs`](../../app/festerm-mobile/src/shell.rs) — renders the tab shell after native bridges exist

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — privacy invalidation retires stale admissions without a new epoch
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — suspension retires session state without waiting for a new UI frame

Caveats:
- Lock, window, and keyboard bridges must exist before the first draw.
- Privacy invalidation can retire the active epoch without repainting the shell.
- Hardware keys and native shell ownership are installed before UI paint.

## Files pipeline

Use for: When a file or transfer pane opens, mutates, or re-enters after backgrounding, inspect admission and gating.

- [`FilesSession`](../../app/festerm-mobile/src/files.rs) — owns pane state, listing generation, and transfer or remote-write admission checks
- [`show`](../../app/festerm-mobile/src/files_ui.rs) — renders transfer and conflict sheets and blocks mutation before approval

Evidence:
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — foreground retry after lock/home refreshes the epoch before admitting file actions
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — file admissions become stale and invalid after privacy invalidation

Caveats:
- Listings stay stale until generation matches the current request.
- Remote writes require explicit admission before upload or folder mutation.
- Transfer owners must refresh after lock/home instead of reusing stale admissions.

## Host policy

Use for: When a saved host profile resumes, attaches, or chooses create/attach/review behavior, inspect continuity rules.

- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — loads a saved recipe and continues offline host flow without minting authority
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — resolves attach/recover/create policy using exact logical session and authorized generation

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — resume-only accepts only the same logical target with a fresh authorized generation
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — saved receipt continuation never asserts host enrollment while it still resolves context

Caveats:
- Resume and attach compare exact logical generation and authority.
- Saved selection stays offline until discovery is explicitly re-enabled.
- Selection must not retarget to a different logical session or generation.

## Native trust

Use for: When debugging live SSH suspension or Android secure-input/JNI ownership, inspect native gates and ownership enforcement.

- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — manages SSH terminal ownership, suspended state, and host session retirement
- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — lifecycle, keyboard mode, secure window, and IME/JNI ownership gates live here

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — suspended live sessions retire without waiting for a new frame or shell callback
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — keyboard and IME flags remain native across secure-mode transitions and ownership swaps

Caveats:
- Live session state must not leak across hidden or background transitions.
- JNI ownership checks reject stale or covered sequences instead of reusing them.
- Android keyboard and IME ownership remain native during secure-mode transitions.
