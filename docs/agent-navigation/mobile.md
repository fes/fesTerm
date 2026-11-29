<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "a80f475c523d019b687fa162c70f0339fe0253e7d94d9ce49e0b77044d3e5f7c"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Mobile hosts own the shared Rust app shell, file browser and transfer gates, offline host-selection policy, and the native Android/iOS trust boundaries for opt-in live SSH.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Runtime shell

Use for: When booting the native app or wiring lifecycle, app lock, and keyboard bridge

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — starts the native window and binds the app lock, keyboard bridge, and lifecycle.
- [`MobileApp`](../../app/festerm-mobile/src/lib.rs) — owns the app state and surfaces that host tabs, files, and live sessions.

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves epoch changes after privacy invalidation and old file admissions stay stale.

Caveats:
- Lock and window bridge must be ready before the first draw.
- Native privacy invalidation can invalidate the active epoch without a fresh native frame.

## Files pipeline

Use for: When opening a remote or local file browser, watching transfers, or resolving conflict sheets

- [`FilesSession`](../../app/festerm-mobile/src/files.rs) — owns pane state, async listings, transfer decisions, and remote-write gating.
- [`show_with_location_choice`](../../app/festerm-mobile/src/files_ui.rs) — renders the pane UI and transfer/conflict sheets with location and admission checks.

Evidence:
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves remote access retries after lock/home use a fresh privacy epoch.
- [`mobile_files_account_guard_retires_exact_account_and_lock_without_a_frame`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves stale account/lock pairs are rejected before file access is reused.

Caveats:
- Listings are stale until the generation matches the current request.
- Remote writes require explicit admission before upload or folder mutation.

## Host policy

Use for: When selecting a saved host, resuming an inventory, or deciding whether create, attach, or review is allowed

- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — loads the saved profile and continues offline host flow without minting authority.
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — resolves attach, resume, or create policy from saved intent and authority.
- [`files_admission_epoch`](../../app/festerm-mobile/src/host_clients.rs) — binds foreground file access to the active unlocked epoch and rejects stale admissions.

Evidence:
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — saved receipt continuation never mints authority.
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — resume always requires the same logical host with a fresh authorized generation.

Caveats:
- Resume and attach compare exact logical generation and authority.
- Selection stays offline until discovery is re-enabled.

## Live SSH

Use for: When switching between offline fixtures and the opt-in tunnel-backed terminal prototype

- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — holds shared terminal state for fixture, HOST, and tunnel-backed shells.

Evidence:
- [`mobile_live_ssh_pump_uses_core_replies_and_bounded_event_work`](../../app/festerm-mobile/src/live_ssh.rs) — proves core replies and bounded event work are preserved while pumping the session.

Caveats:
- Default builds stay offline unless the live-SSH feature is explicitly enabled.
- Tunnel sessions own terminal replies and recovery so lost attachments are not re-established here.

## Android JNI

Use for: When checking Java/JNI dispatch, keyboard ownership, or native evidence gates for Android input

- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — dispatches lifecycle, keyboard, IME, privacy, and native callbacks into the JNI bridge.
- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — sets secure and IME window state for terminal versus rich form editing.

Evidence:
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — proves keyboard and IME ownership stay on the native side.

Caveats:
- JNI ownership checks must reject stale or covered sequences instead of reusing them.
- Java callbacks are only safe if the terminal editor contract remains isolated from local form state.
