<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "5e111b7c6a1092a9d9d77274442e1bc3206201d3b9db6177f9b549762eb3681a"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Mobile hosts own the native lifecycle, saved-host resume policy, and Android privacy/IME gates for terminal and file access.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Native lifecycle

Use for: When the app boots, resumes, or suspends before the first shell draw

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — builds native loop, app lock, and window bridge before first UI draw
- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — retains session state and suspension retirement rules across pauses

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — suspension retires live state without waiting for a repaint

Caveats:
- lock, window, and keyboard bridges must exist before first draw
- privacy invalidation can retire the active epoch without repainting

## Saved host resume

Use for: When a saved profile resumes, attaches, or chooses create versus review

- [`selected_target`](../../app/festerm-mobile/src/host_clients.rs) — accepts only the same logical session and exact authorized generation
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — resolves attach or recover flow for the exact saved target

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — resume checks logical match and generation before creating
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — saved receipt continues without asserting host enrollment

Caveats:
- resume and attach compare exact logical generation and owner authority
- saved selection stays offline until discovery is explicitly re-enabled

## Files admission

Use for: When file actions, transfer panes, or remote writes are about to open or mutate

- [`files_admission_epoch`](../../app/festerm-mobile/src/host_clients.rs) — requires active foreground and unlocked app before files opens
- [`files_admitted_token`](../../app/festerm-mobile/src/host_clients.rs) — rejects stale or canceled tokens after lock or privacy transitions

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — privacy invalidation retires stale admissions without minting a new epoch
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — lock or home refresh creates a fresh epoch before re-admission

Caveats:
- listings stay stale until generation matches the current request
- transfer owners must refresh after lock or home instead of reusing stale admissions

## Android IME trust

Use for: When Android keyboard mode, window flags, and privacy transitions change

- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — keeps custom and hidden modes off the system IME target
- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — switches secure window flags and editor retirement with privacy state

Evidence:
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — window IME target and secure flags stay correct across keyboard-mode transitions
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — terminal editor contracts stay exact while privacy and keyboard modes change

Caveats:
- live session state must not leak across hidden or background transitions
- JNI ownership checks reject stale or covered sequences instead of reusing them
