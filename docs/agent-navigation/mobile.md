<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "340d8e514398a899812a8f40cb031955b6f8ad41cba852a5c491d57628c93193"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Mobile hosts own the shared Rust app shell, saved host/profile selection, privacy-gated session and file logic, and the native iOS/Android evidence gates for approved host recovery and JNI input.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Host selection

Use for: When choosing a saved host profile, switching accounts, or reopening the chooser before launch.

- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — loads saved recipe and continues the offline host flow
- [`select_host_recipe`](../../app/festerm-mobile/src/host_clients.rs) — binds account and locator and clears stale trust

Evidence:
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — saved receipt continuation never mints authority
- [`mobile_host_selecting_another_host_clears_saved_recipe_and_trust_but_preserves_originals`](../../app/festerm-mobile/src/host_clients_tests.rs) — selection resets stale trust while preserving originals

Caveats:
- Selection stays offline until discovery is explicitly re-enabled.

## Session policy

Use for: When deciding whether a host should resume, attach, create, or require review before launch.

- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — resolves saved intent into attach, resume, or create policy
- [`continue_saved_originals`](../../app/festerm-mobile/src/host_clients.rs) — blocks retries while retained originals remain pending review

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — resume logic accepts same logical target with fresh generation
- [`mobile_host_saved_custom_launch_requires_explicit_review_before_creation`](../../app/festerm-mobile/src/host_clients_tests.rs) — custom launch creation is gated by explicit review

Caveats:
- Resume and attach must compare exact logical generation and authority.

## Files admission

Use for: When opening file browsing or transfer sessions while the app is foregrounded, unlocked, and still trusted.

- [`files_account_guard`](../../app/festerm-mobile/src/host_clients.rs) — validates the account still exists before file access is used
- [`files_admission_epoch`](../../app/festerm-mobile/src/host_clients.rs) — requires active unlocked app state and a matching privacy epoch
- [`files_admitted_token`](../../app/festerm-mobile/src/host_clients.rs) — binds the files UI to a cancellation token for this epoch

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — stale admissions are cancelled and cannot reuse a new epoch
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — post-lock retry acquires a fresh epoch and token

Caveats:
- The app must be foregrounded and unlocked before admission is accepted.

## Protected originals

Use for: When verifying original host state and recovery fences before create or end actions can emit work.

- [`native_host_approval_root`](../../app/festerm-mobile/src/host_clients.rs) — roots approval and profile authority in native app sandbox
- [`recover_mobile_originals`](../../app/festerm-mobile/src/host_clients.rs) — recovers protected originals from sandbox or profile store
- [`review_end`](../../app/festerm-mobile/src/host_clients.rs) — builds a guarded end intent only after exact session and host checks

Evidence:
- [`mobile_host_recovery_fence_create_and_end_before_explicit_reopen_issue_nothing`](../../app/festerm-mobile/src/host_clients_tests.rs) — create/end do nothing until protected originals are explicitly reopened

Caveats:
- Approval authority cannot fall back to a changed or legacy profile path.

## Live SSH

Use for: When exercising the offline fixture or the opt-in live SSH prototype.

- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — shared mobile terminal state for HOST or tunnel-backed sessions
- [`connect`](../../app/festerm-mobile/src/live_ssh.rs) — starts an SSH session and binds prompt/password state

Evidence:
- [`mobile_live_ssh_pump_uses_core_replies_and_bounded_event_work`](../../app/festerm-mobile/src/live_ssh.rs) — core replies and bounded event work are preserved

Caveats:
- The default build remains offline unless the live-SSH feature is explicitly enabled.

## Android JNI

Use for: When checking the Java/JNI boundary, keyboard ownership, or native evidence gates.

- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — dispatches lifecycle, keyboard, IME, privacy, and native callbacks into JNI
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — evidence gate for IME/JNI ownership, input ordering, and recording checks

Evidence:
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — proves keyboard/IME ownership stays on the native side

Caveats:
- JNI ownership checks must reject stale or covered sequences instead of reusing them.
