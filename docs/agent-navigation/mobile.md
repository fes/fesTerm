<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "edef283417ea22e4e37d4481b9cfae3d7ab66792c58024551e1b90218347b21f"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Mobile hosts own native lifecycle, saved-host resume policy, file admission gating, and Android keyboard safety across app lock and privacy transitions.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Native lifecycle

Use for: When the app boots, resumes, or suspends before the first shell draw

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — boots the native loop and app lock before the first UI frame
- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — retains SSH state and retirement rules across suspend/resume

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — suspension retires live session state without waiting for repaint

Caveats:
- lock, window, and keyboard bridges must exist before first draw
- privacy invalidation can retire the active epoch without repainting
- background/foreground transitions must not rehydrate stale SSH workers

## Host resume

Use for: When a saved profile resumes, attaches, or decides create/attach/review flow

- [`selected_target`](../../app/festerm-mobile/src/host_clients.rs) — accepts only matching logical session and authorized generation
- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — loads a saved recipe and continues the offline host flow
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — resolves attach/recover/create policy for the exact saved target

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — resume-only accepts same logical target with a fresh generation
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — saved receipt continuation avoids asserting host enrollment

Caveats:
- resume and attach compare exact logical generation and owner authority
- saved selection stays offline until discovery is explicitly re-enabled
- selection must not retarget to a different logical session or generation

## Files admission

Use for: When file actions, transfer panes, or remote writes are about to open or mutate

- [`files_admission_epoch`](../../app/festerm-mobile/src/host_clients.rs) — verifies the active foreground epoch before any Files action
- [`files_admitted_token`](../../app/festerm-mobile/src/host_clients.rs) — rejects stale tokens after privacy cut or lock/home refresh

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — privacy invalidation retires stale admissions without minting a new epoch
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — lock/home refresh creates a fresh epoch before re-admission

Caveats:
- listings stay stale until generation matches the current request
- remote writes require explicit admission before upload or folder mutation
- transfer owners must refresh after lock/home instead of reusing stale admissions

## IME trust

Use for: When Android keyboard mode, secure window flags, and JNI ownership transitions are in play

- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — keeps custom/hidden keyboard modes off the system IME target
- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — swaps secure window and input ownership with the active keyboard mode

Evidence:
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — window IME target and secure flags stay correct across keyboard-mode transitions

Caveats:
- live session state must not leak across hidden or background transitions
- Android keyboard and IME ownership remain native during secure-mode transitions
- JNI ownership checks reject stale or covered sequences instead of reusing them
