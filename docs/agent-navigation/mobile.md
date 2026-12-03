<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "e57bbb23b6f9f9e3339ba74ebc7fe1a2327aa641de62990d17e24598c6fcbcae"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Mobile hosts own native app lifecycle, saved-host resume checks, file admission gates, and Android IME/privacy boundaries for the shared terminal runtime.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Native runtime

Use for: When the app boots, resumes, or suspends before the first shell draw

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — Builds the event loop and native bridges before the first UI frame.
- [`NativeLifecycle`](../../app/festerm-mobile/src/lib.rs) — Tracks active/suspended state and defers permission-driven suspension.

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — Suspension retires live state without repainting.

Caveats:
- Lock, window, and keyboard bridges must exist before first draw.
- Privacy invalidation can retire the active epoch without repainting.
- Permission alerts defer suspension until a real background transition.

## Saved host resume

Use for: When a saved profile resumes, attaches, or chooses create versus review

- [`selected_target`](../../app/festerm-mobile/src/host_clients.rs) — Accepts only the same logical session and exact authorized generation.
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — Resolves attach or recover flow for the exact saved target.

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — Resume checks logical match and generation before creating.

Caveats:
- Resume and attach compare exact logical generation and owner authority.
- Saved selection stays offline until discovery is explicitly re-enabled.
- Review actions reject retargeting to a mismatched logical session.

## Files admission

Use for: When file actions, transfer panes, or remote writes are about to open or mutate

- [`files_admission_epoch`](../../app/festerm-mobile/src/host_clients.rs) — Requires active foreground and unlocked app before files opens.
- [`files_admitted_token`](../../app/festerm-mobile/src/host_clients.rs) — Rejects stale or canceled tokens after lock and privacy transitions.

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Privacy invalidation retires stale file admissions without a new epoch.
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — Lock or home refresh creates a fresh epoch before re-admission.

Caveats:
- Listings stay stale until epoch matches the current request.
- Transfer owners must refresh after lock or home instead of reusing stale admissions.
- A cancelled token blocks remote file writes even if the app remains active.

## Android IME gate

Use for: When Android keyboard mode, window flags, and privacy transitions change

- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — Keeps custom and hidden modes off the system IME target.
- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — Manages secure window flags and covers the window during privacy transitions.

Evidence:
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Window IME target and secure flags stay correct across modes.
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Terminal editor contracts stay exact while privacy and keyboard modes change.

Caveats:
- Custom and hidden modes must not become the system IME target.
- Privacy cover and secure flags must be updated atomically on the UI thread.
- JNI ownership checks reject stale or covered sequences instead of reusing them.
