<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "0cbfabfa80ccf4eb350e866e7435122b351157c6406142abddbb80686fbb6762"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

The mobile domain owns the shared native lifecycle, saved-host admission gates, file access invariants, and Android IME/privacy enforcement for terminal sessions.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Native lifecycle

Use for: When the app boots, resumes, or suspends before the first shell draws.

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — creates the native event loop and app lock before drawing
- [`NativeLifecycle`](../../app/festerm-mobile/src/lib.rs) — defers auth prompts and gates real background suspensions

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — proves suspension and retirement happen without repainting

Caveats:
- Lock, window, and keyboard bridges must exist before first draw.
- Permission alerts defer suspension until a real background transition.

## Saved host resume

Use for: When a saved host profile resumes, attaches, or chooses create versus review.

- [`selected_target`](../../app/festerm-mobile/src/host_clients.rs) — accepts only the same logical session and exact generation
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — resolves attach or recover flow for the selected saved target

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — checks logical match and generation before create or resume

Caveats:
- Resume and attach compare exact logical generation and owner authority.
- Review actions reject retargeting to a mismatched logical session.

## Files admission

Use for: When file actions, transfer panes, or remote writes open or mutate.

- [`files_admission_epoch`](../../app/festerm-mobile/src/host_clients.rs) — requires active foreground and unlocked app before file entries
- [`files_admitted_token`](../../app/festerm-mobile/src/host_clients.rs) — rejects stale or cancelled tokens after lock and privacy transitions

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves privacy invalidation retires stale admissions
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — shows lock or home re-entry issues a fresh epoch and token

Caveats:
- Listings stay stale until epoch matches the current request.
- Transfer owners must refresh after lock or home instead of reusing stale admissions.

## Android IME gate

Use for: When Android keyboard mode, window flags, and privacy transitions change.

- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — keeps custom and hidden modes off the system IME target and updates secure flags
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — smoke checks IME target and secure flags across keyboard modes

Evidence:
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — proves IME target and secure flags stay correct across keyboard modes

Caveats:
- Custom and hidden modes must not become the system IME target.
- Privacy cover and secure flags must be updated atomically on the UI thread.
