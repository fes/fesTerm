<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "0f9c97d24d7c69ca82b8e5f7484791b4e8b323c339a6764ee31b32d5170af2b3"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Mobile hosts own the Rust app shell, host/profile selection, session lifecycle, and foreground file-admission safety across Android and iOS.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Host selection

Use for: Choosing a saved host profile, switching accounts, or reopening the host chooser before launch

- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — connects a saved profile and starts the normal host flow
- [`open_hosts`](../../app/festerm-mobile/src/host_clients.rs) — resets chooser state and re-enables discovery on the current host panel
- [`select_host_recipe`](../../app/festerm-mobile/src/host_clients.rs) — binds the selected profile, account, locator, and saved host context

Evidence:
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves saved profile connection continues without inventing a host enrollment assertion
- [`mobile_host_selecting_another_host_clears_saved_recipe_and_trust_but_preserves_originals`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves host switches drop stale recipe/trust while retaining protected originals

Caveats:
- Selection is intentionally offline until the user explicitly re-enables discovery.
- Profile edits and saved connection decisions must not create a new authority.
- Host/account switches must preserve protected originals instead of silently replacing them.

## Session policy

Use for: Deciding whether a host should resume an existing session, create a new one, or require explicit review before launch

- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — resolves saved connection intent into attach, resume, or create behavior
- [`continue_saved_originals`](../../app/festerm-mobile/src/host_clients.rs) — blocks retries when retained original actions still need review
- [`invalidate`](../../app/festerm-mobile/src/host_clients.rs) — cancels host workers, sessions, and tokens on privacy changes

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves resume-only sessions accept only the same logical target with a fresh authorized generation
- [`mobile_host_saved_custom_launch_requires_explicit_review_before_creation`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves explicit review protects launch creation from stale or implicit behavior

Caveats:
- Resume and attach logic must compare exact logical generation and account authority, not just host identity.
- Any retained original action stalls retry until review or explicit reopen.
- Privacy invalidation cancels owner tokens before stale work can mint new state.

## Files admission

Use for: Opening files browsing or transfer sessions only while the app is foregrounded, unlocked, and still trusted

- [`files_account_guard`](../../app/festerm-mobile/src/host_clients.rs) — validates the account still exists before a files client can use it
- [`files_admission_epoch`](../../app/festerm-mobile/src/host_clients.rs) — requires the active unlocked app and a matching epoch before admitting the files UI
- [`files_admitted_token`](../../app/festerm-mobile/src/host_clients.rs) — binds a cancellation token to the current privacy epoch so stale work is refused

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves privacy invalidation cancels old admissions and prevents stale epoch reuse
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves files admission reissues fresh state after lock or home transitions without reusing stale tokens

Caveats:
- The app must be foregrounded and unlocked before any files admission is accepted.
- Native privacy and device-lock transitions invalidate old tokens even if queued UI work still renders.
- Typed failure messages must not expose remote path or token data.

## Protected originals

Use for: Verifying original host session state and recovery fences before create or end actions can issue work

- [`native_host_approval_root`](../../app/festerm-mobile/src/host_clients.rs) — roots approval and profile authority in the native app sandbox on Android and iOS
- [`recover_mobile_originals`](../../app/festerm-mobile/src/host_clients.rs) — recovers protected originals from the app sandbox or ordinary profile store with the current context
- [`review_end`](../../app/festerm-mobile/src/host_clients.rs) — builds a guarded end intent only after authorized session identity and host state are checked

Evidence:
- [`mobile_host_recovery_fence_create_and_end_before_explicit_reopen_issue_nothing`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves create/end cannot issue work before explicit protected-original reopening
- [`mobile_host_end_registry_never_replaces_original_after_account_or_protected_authority_change`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves protected original records must refuse account or authority drift

Caveats:
- Approval authority is never allowed to fall back to a changed or legacy profile path.
