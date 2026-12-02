<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "ab0c746cba257e7e33616a7e43c654bf9e8a51df2e3235afa8947b9a5e287005"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Shared mobile runtime for iOS/Android hosts, saved profiles, file admissions, and native safety gates around backgrounding and keyboard ownership.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Native lifecycle

Use for: App boots or reattaches after lock/home and the shell is about to draw.

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — Boots native loop and app lock before the first draw.
- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — Owns SSH session state, native suspension, and host reattach gating.

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — Suspension retires live state without waiting for a fresh UI frame.

Caveats:
- Lock, window, and keyboard bridges must exist before the first draw.
- Native privacy invalidation can retire the active epoch without repainting the shell.
- Background and foreground transitions must not rehydrate stale SSH workers.

## Host resume

Use for: A saved host profile resumes, attaches, or decides create/attach/review flow.

- [`selected_target`](../../app/festerm-mobile/src/host_clients.rs) — Rejects mismatched logical session or generation before attach or resume.
- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — Loads a saved recipe and continues offline host flow without minting authority.
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — Resolves attach/recover/create policy for the exact saved inventory target.

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — Resume-only accepts only same logical target with a fresh authorized generation.
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — Saved receipt continuation never asserts host enrollment while service context resolves.

Caveats:
- Resume and attach compare exact logical generation and owner authority.
- Saved selection stays offline until discovery is explicitly re-enabled.
- Selection must not retarget to a different logical session or generation.

## Files admission

Use for: File actions, transfer panes, or remote writes reopen after lock/home or privacy invalidation.

- [`FilesSession`](../../app/festerm-mobile/src/files.rs) — Owns pane state, list generation, and remote-write admission.
- [`files_admission_epoch`](../../app/festerm-mobile/src/host_clients.rs) — Verifies the current foreground epoch before any Files action is admitted.
- [`files_admitted_token`](../../app/festerm-mobile/src/host_clients.rs) — Rejects stale tokens after privacy cut or lock/home foreground refresh.

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Privacy invalidation retires stale admissions without minting a new epoch.
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Foreground retry after lock/home refreshes the epoch before admitting file actions.

Caveats:
- Listings stay stale until generation matches the current request.
- Remote writes require explicit admission before upload or folder mutation.
- Transfer owners must refresh after lock/home instead of reusing stale admissions.

## IME trust

Use for: Android keyboard mode, secure window flags, and JNI ownership transitions are in play.

- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — Keeps custom/hidden modes out of the system IME target path.
- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — Transitions secure window and input ownership with the active keyboard mode.

Evidence:
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Window IME target and secure flags stay correct across keyboard-mode transitions.

Caveats:
- Live session state must not leak across hidden or background transitions.
- Android keyboard and IME ownership remain native during secure-mode transitions.
- JNI ownership checks reject stale or covered sequences instead of reusing them.
