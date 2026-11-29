<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "a99c762266ccd13fcc6f344a57310c0e90b8499ba211ff6fa853cf4ad8e0895f"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Mobile hosts own the shared Rust app shell, file browser and transfer gates, offline host-selection policy, and the native Android/iOS trust boundaries for opt-in live SSH.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Runtime shell

Use for: When booting the native app or wiring lifecycle, app lock, keyboard bridge, or tab UI shell

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — starts the native window and binds the app lock, keyboard bridge, and lifecycle
- [`show_tabs`](../../app/festerm-mobile/src/shell.rs) — renders the profiles/sessions/settings shell and app-level actions

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves epoch changes after privacy invalidation freeze stale file admissions

Caveats:
- Lock and window bridge must be ready before the first draw.
- Privacy invalidation can invalidate the active epoch without a fresh native frame.

## Files pipeline

Use for: When opening a remote or local file browser, watching transfers, or resolving conflict sheets

- [`FilesSession`](../../app/festerm-mobile/src/files.rs) — owns pane state, async listings, transfer decisions, and remote-write gating
- [`show_with_location_choice`](../../app/festerm-mobile/src/files_ui.rs) — renders the pane UI and transfer/conflict sheets with location and admission checks

Evidence:
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves foreground retries after lock/home use a fresh privacy epoch

Caveats:
- Listings are stale until the generation matches the current request.
- Remote writes require explicit admission before upload or folder mutation.

## Host policy

Use for: When selecting a saved host, resuming an inventory, or deciding whether create, attach, or review is allowed

- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — loads the saved profile and continues offline host flow without minting authority
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — resolves attach, resume, or create policy from saved intent and authority

Evidence:
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves saved receipt continuation never mints authority

Caveats:
- Resume and attach compare exact logical generation and authority.
- Selection stays offline until discovery is re-enabled.

## Android JNI

Use for: When checking Java/JNI dispatch, keyboard ownership, or native evidence gates for Android input

- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — dispatches lifecycle, keyboard, IME, privacy, and native callbacks into the JNI bridge
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — runs native Android validation for keyboard and IME ownership across secure modes

Evidence:
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — proves keyboard and IME flags stay on the native side

Caveats:
- JNI ownership checks must reject stale or covered sequences instead of reusing them.
- Java callbacks are only safe if the terminal editor contract stays isolated from local form state.
