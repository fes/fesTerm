<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "26a8de6e2c3e269883c407231b72e9e843ea34a7c3227e2546e25febe2fd0230"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Mobile hosts own the shared Rust app shell, file browser flow, and trust gates that bridge offline fixtures to opt-in live SSH and native Android/iOS evidence.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Runtime shell

Use for: When booting the native app, wiring lifecycle state, or initializing the app lock and keyboard bridge.

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — starts the native window and binds the app lock, keyboard bridge, and lifecycle.

Caveats:
- Before the first draw, the lock and window bridge must be ready or lifecycle state becomes inconsistent.

## Files pipeline

Use for: When opening a remote/local file browser, watching a transfer queue, or resolving a conflict sheet.

- [`FilesSession`](../../app/festerm-mobile/src/files.rs) — owns pane state, async listings, and transfer decisions for the SFTP session.
- [`show_with_location_choice`](../../app/festerm-mobile/src/files_ui.rs) — renders the pane UI and transfer/conflict sheets with root navigation and selection.

Evidence:
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves remote access retries after lock/home use a fresh privacy epoch.
- [`mobile_files_account_guard_retires_exact_account_and_lock_without_a_frame`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves stale account/lock pairs are rejected before file access is reused.

Caveats:
- Listings are stale until the generation matches the current request.
- Remote write must be explicitly admitted before upload or folder mutations.

## Host policy

Use for: When selecting a saved host, resuming an inventory, or deciding whether create, attach, or review is allowed.

- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — loads the saved profile and continues the offline host flow without minting authority.
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — resolves attach, resume, or create policy from saved intent and authority.
- [`files_admission_epoch`](../../app/festerm-mobile/src/host_clients.rs) — binds a privacy epoch to foreground file access and rejects stale admissions.

Evidence:
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — saved receipt continuation never mints authority.
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — resume always requires the same logical host with a fresh authorized generation.

Caveats:
- Resume and attach compare exact logical generation and authority.
- Selection stays offline until discovery is re-enabled.

## Live SSH

Use for: When switching between offline fixtures and the opt-in tunnel-backed terminal prototype.

- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — holds shared terminal state for HOST or tunnel-backed sessions and prompt/password state.

Evidence:
- [`mobile_live_ssh_pump_uses_core_replies_and_bounded_event_work`](../../app/festerm-mobile/src/live_ssh.rs) — proves core replies and bounded event work are preserved while pumping the session.

Caveats:
- Default builds stay offline unless the live-SSH feature is explicitly enabled.

## Android JNI

Use for: When checking Java/JNI dispatch, keyboard ownership, or native evidence gates for Android input.

- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — dispatches lifecycle, keyboard, IME, privacy, and native callbacks into the JNI bridge.

Evidence:
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — proves keyboard and IME ownership stay on the native side.

Caveats:
- JNI ownership checks must reject stale or covered sequences instead of reusing them.
