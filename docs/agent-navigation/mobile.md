<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "baba9a00072d03470bcc5c99d9bbdfd74f16f3cd16d40ada830fd1bb4bd62d0e"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Mobile hosts own the shared Rust runtime shell, saved-host continuation policy, file-transfer gates, and Android JNI boundaries while staying offline by default.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Runtime shell

Use for: When the app boots and installs the lock, window, and keyboard bridges before first draw.

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — Starts the native loop and installs lock/window/keyboard bridges before first draw.
- [`show_tabs`](../../app/festerm-mobile/src/shell.rs) — Renders the profile and host shell UI with tab actions.

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Shows privacy invalidation can retire admissions without a fresh UI frame.
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Shows foreground retries refresh the privacy epoch after lock/home.

Caveats:
- Lock and window bridge must exist before the first draw.
- Privacy invalidation may retire the active epoch without a fresh native frame.
- Native shell and hardware keys are installed before app UI is painted.

## Files pipeline

Use for: When a user opens remote or local file panes and decides whether to allow transfer or remote writes.

- [`FilesSession`](../../app/festerm-mobile/src/files.rs) — Owns pane state, async listings, transfer decisions, and remote-write gating.
- [`show`](../../app/festerm-mobile/src/files_ui.rs) — Renders the pane UI and transfer/conflict sheets with admission checks.

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Shows stale file admissions are rejected after privacy invalidation.
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Proves file admission refreshes after device lock/home before retry.

Caveats:
- Listings stay stale until generation matches the current request.
- Remote writes require explicit admission before upload or folder mutation.
- Transfer owners must refresh after lock/home rather than reusing stale admissions.

## Host policy

Use for: When a saved host profile resumes, attaches, or follows create/attach/review flow.

- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — Loads a saved profile and continues offline host flow without minting authority.
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — Resolves attach/resume/create policy from saved intent and authority.

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — Confirms resume-only accepts only the same logical target with a fresh authorized generation.
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — Proves saved receipt continuation never asserts host enrollment.

Caveats:
- Resume and attach compare exact logical generation and authority.
- Saved selection stays offline until discovery is explicitly re-enabled.
- Selection must not retarget to a different logical session or generation.

## Native trust

Use for: When debugging live SSH suspension or Android keyboard and JNI ownership gates.

- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — Opt-in transient SSH or tunnel bridge while the app remains the terminal writer.
- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — Bridges lifecycle, keyboard, IME, privacy, and native callbacks into the JNI boundary.

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — Proves suspension retirement can happen without a fresh UI frame.
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Proves keyboard and IME flags stay on the native side across secure modes.

Caveats:
- Live session state must not leak across hidden or background transitions.
- JNI ownership checks reject stale or covered sequences instead of reusing them.
- Android keyboard and IME ownership remain native even during secure-mode transitions.
