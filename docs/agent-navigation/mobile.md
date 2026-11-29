<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "3ce906508c384866105ad1d5dd916713758a87bfcdc93181327f5730bffe9063"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Mobile hosts own the shared Rust app shell, file/transfer gates, saved-host policy, Android/iOS native trust boundaries, and opt-in live SSH while staying offline by default.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Runtime shell

Use for: When booting the app, binding lifecycle/app-lock/keyboard bridges, or showing the tab shell.

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — Starts the native event loop and app lock/window/keyboard bridging before first draw.
- [`show_tabs`](../../app/festerm-mobile/src/shell.rs) — Renders the profiles/sessions/settings tab shell and shell actions.

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Proves privacy invalidation can retire admissions without a fresh UI frame.
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Shows foreground retries after lock/home refresh the privacy epoch.

Caveats:
- Lock and window bridge must exist before the first draw.
- Privacy invalidation can invalidate the active epoch without a fresh native frame.

## Files pipeline

Use for: When opening remote or local file panes, watching transfers, or enforcing remote-write gates.

- [`FilesSession`](../../app/festerm-mobile/src/files.rs) — Owns pane state, async listings, transfer decisions, and remote-write gating.
- [`show_with_location_choice`](../../app/festerm-mobile/src/files_ui.rs) — Renders the pane UI and transfer/conflict sheets with location and admission checks.

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Shows stale file admissions are rejected after privacy invalidation.
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Proves file admission refreshes after device lock/home and before retry.

Caveats:
- Listings are stale until generation matches the current request.
- Remote writes require explicit admission before upload or folder mutation.

## Host policy

Use for: When selecting a saved host, resuming inventory, or deciding create/attach/review policy.

- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — Loads a saved profile and continues offline host flow without minting authority.
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — Resolves attach/resume/create policy from saved intent and authority.

Evidence:
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — Proves saved receipt continuation never asserts host enrollment.
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — Confirms resume-only accepts only the same logical target with a fresh authorized generation.

Caveats:
- Resume and attach compare exact logical generation and authority.
- Selection stays offline until discovery is re-enabled.

## Opt-in live SSH

Use for: When debugging transient SSH/dev-tunnel sessions, async output, or background suspension behavior.

- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — Opt-in transient SSH/dev-tunnel session bridge; mobile app remains the terminal writer.
- [`Repaint`](../../app/festerm-mobile/src/live_ssh.rs) — Notifies the UI when live session output or prompting state changes.

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — Proves suspension retirement can happen without a fresh UI frame.
- [`mobile_live_ssh_dictation_permission_alert_keeps_plain_session_until_background`](../../app/festerm-mobile/src/live_ssh.rs) — Shows permission alerts keep a plain session until true background transition.

Caveats:
- Live session state must not leak across hidden/background transitions.
- A lost tunneling attachment is never re-established here.

## Android JNI

Use for: When checking Java/JNI dispatch, keyboard ownership, or native evidence gates for Android input.

- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — Dispatches lifecycle, keyboard, IME, privacy, and native callbacks into the JNI bridge.

Evidence:
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Proves keyboard and IME flags stay on the native side across secure modes.
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Validates the terminal editor contract remains isolated from local form state.

Caveats:
- JNI ownership checks must reject stale or covered sequences instead of reusing them.
- Java callbacks are safe only if the terminal editor contract remains isolated from local form state.
