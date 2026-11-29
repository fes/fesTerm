<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "e46e20ab38bfa31bdf829900680bf91165d0bdf24bd41acbfb398d9d07a05c2d"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Mobile hosts own the shared Rust runtime shell, remote file-transfer gates, saved-host continuation policy, native trust boundaries, and opt-in live SSH while staying offline by default.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Runtime shell

Use for: When the app boots, installs lock/window/keyboard bridges, or renders the profiles/sessions shell.

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — Starts the native loop and app lock/window/keyboard bridges before first draw.
- [`show_tabs`](../../app/festerm-mobile/src/shell.rs) — Renders the profiles, sessions, and host-discovery shell.

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Proves privacy invalidation can retire admissions without a fresh UI frame.
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Shows foreground retries after lock/home refresh the privacy epoch.

Caveats:
- Lock and window bridge must exist before the first draw.
- Privacy invalidation can invalidate the active epoch without a fresh native frame.

## Files pipeline

Use for: When a user opens remote or local file panes and decides whether to allow transfer or remote writes.

- [`FilesSession`](../../app/festerm-mobile/src/files.rs) — Owns pane state, async listings, transfer decisions, and remote-write gating.
- [`show_with_location_choice`](../../app/festerm-mobile/src/files_ui.rs) — Renders the pane UI and transfer/conflict sheets with admission checks.

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Shows stale file admissions are rejected after privacy invalidation.
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Proves file admission refreshes after device lock/home and before retry.

Caveats:
- Listings are stale until generation matches the current request.
- Remote writes require explicit admission before upload or folder mutation.

## Host policy

Use for: When a saved host profile resumes, attaches, or decides create/attach/review flow.

- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — Loads a saved profile and continues offline host flow without minting authority.
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — Resolves attach/resume/create policy from saved intent and authority.

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — Confirms resume-only accepts only the same logical target with a fresh authorized generation.
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — Proves saved receipt continuation never asserts host enrollment.

Caveats:
- Resume and attach compare exact logical generation and authority.
- Selection stays offline until discovery is explicitly re-enabled.

## Native trust boundaries

Use for: When debugging live SSH suspension or Android keyboard/JNI ownership gates.

- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — Opt-in transient SSH or tunnel bridge; the app remains the terminal writer.
- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — Dispatches lifecycle, keyboard, IME, privacy, and native callbacks into the JNI bridge.

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — Proves suspension retirement can happen without a fresh UI frame.
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Proves keyboard and IME flags stay on the native side across secure modes.

Caveats:
- Live session state must not leak across hidden or background transitions.
- JNI ownership checks must reject stale or covered sequences instead of reusing them.
