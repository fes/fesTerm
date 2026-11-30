<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "e9b1fde24b39fc09658263e64533f0b480f2a179ae0c5f11d8d821411a4aac48"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns the shared Rust mobile terminal shell, saved-host continuation policy, file-transfer and remote-write gates, and the Android JNI/native lifecycle boundary.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Runtime shell

Use for: When the app boots and installs the lock, window, and keyboard bridges before first draw.

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — Starts native loop and installs lock/window/keyboard bridges before first draw
- [`show_tabs`](../../app/festerm-mobile/src/shell.rs) — Renders shell tabs and native actions after the runtime bridge exists

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Shows stale admissions are rejected after privacy invalidation
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Proves foreground retries refresh the epoch after lock/home

Caveats:
- Lock/window/key bridges must exist before the first draw.
- Privacy invalidation can retire the active epoch without repaint.
- Native shell and hardware keys are installed before app UI paints.

## Files pipeline

Use for: When a user opens a remote or local file pane and decides whether to allow transfer or remote writes.

- [`FilesSession`](../../app/festerm-mobile/src/files.rs) — Owns pane state, async listings, transfer decisions, and remote-write gating
- [`show`](../../app/festerm-mobile/src/files_ui.rs) — Renders the pane UI and transfer/conflict sheets with admission checks

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Stale file admissions are rejected after privacy invalidation
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — File admissions refresh after device lock/home before retry

Caveats:
- Listings stay stale until generation matches the current request.
- Remote writes require explicit admission before upload or folder mutation.
- Transfer owners must refresh after lock/home rather than reuse stale admissions.

## Host policy

Use for: When a saved host profile resumes, attaches, or follows create/attach/review flow.

- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — Loads a saved profile and continues offline host flow without minting authority
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — Resolves attach/resume/create policy from saved intent and current authority

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — Resume-only accepts only the same logical target with a fresh authorized generation
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — Saved receipt continuation never asserts host enrollment

Caveats:
- Resume and attach compare exact logical generation and authority.
- Saved selection stays offline until discovery is explicitly re-enabled.
- Selection must not retarget to a different logical session or generation.

## Native trust

Use for: When debugging live SSH suspension or Android keyboard and JNI ownership gates.

- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — Opt-in transient SSH/tunnel bridge while the app remains the terminal writer
- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — Bridges lifecycle, keyboard, privacy, and native callbacks into the JNI boundary

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — Suspension retirement can happen without a fresh UI frame
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Keyboard and IME flags stay on the native side across secure modes

Caveats:
- Live session state must not leak across hidden or background transitions.
- JNI ownership checks reject stale or covered sequences instead of reusing them.
- Android keyboard and IME ownership remain native during secure-mode transitions.
