<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "8de446bdaa897f21743988389241e5ceb5ad6c23d8db7c7c42065be61bd82212"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns the shared mobile runtime lifecycle, saved-host resume gates, file admission invariants, and the Android IME/privacy boundary for terminal sessions.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Native lifecycle

Use for: When the app boots, resumes, or suspends before the first shell draws.

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — builds the event loop, lock bridge, and native app before drawing
- [`NativeLifecycle`](../../app/festerm-mobile/src/lib.rs) — defers auth prompts and applies real background suspensions to active state

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — proves deferred suspension and background retirement happen without repaint

Caveats:
- Lock, window, and keyboard bridges must exist before first draw.
- Permission alerts defer suspension until a real background transition.
- Privacy invalidation can retire the active epoch without repainting.

## Saved host resume

Use for: When a saved host profile resumes, attaches, or chooses create versus review.

- [`selected_target`](../../app/festerm-mobile/src/host_clients.rs) — accepts only the same logical session and exact authorized generation
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — resolves attach or recover flow for the exact saved target

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — checks logical match and generation before creating or resuming

Caveats:
- Resume and attach compare exact logical generation and owner authority.
- Saved selection remains offline until discovery is explicitly re-enabled.
- Review actions reject retargeting to a mismatched logical session.

## Files admission

Use for: When file actions, transfer panes, or remote writes are about to open or mutate.

- [`files_admission_epoch`](../../app/festerm-mobile/src/host_clients.rs) — requires active foreground and unlocked app before file entries open
- [`files_admitted_token`](../../app/festerm-mobile/src/host_clients.rs) — rejects stale or cancelled tokens after lock and privacy transitions

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves privacy invalidation retires stale admissions without a new epoch
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves lock or home re-entry issues a fresh epoch and token

Caveats:
- Listings stay stale until epoch matches the current request.
- Transfer owners must refresh after lock or home instead of reusing stale admissions.
- A cancelled token blocks remote file writes even if the app remains active.

## Android IME gate

Use for: When Android keyboard mode, window flags, and privacy transitions change.

- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — keeps custom and hidden modes off the system IME target and updates secure flags with privacy

Evidence:
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — proves IME target and secure flags stay correct across keyboard modes

Caveats:
- Custom and hidden modes must not become the system IME target.
- Privacy cover and secure flags must be updated atomically on the UI thread.
- JNI ownership checks reject stale or covered sequences instead of reusing them.
