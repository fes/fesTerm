<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-1.1-flash", "sources": "38877232c302a14bcaba3f4b51e60c6b0e7d1ed4f43ee0020f11ae24a87040c7"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Mobile hosts own the Rust app shell, saved host/profile transitions, privacy-gated session and file flows, and protected-original recovery across Android and iOS.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Host selection

Use for: Choosing a saved host profile, switching accounts, or reopening the chooser before launch.

- [`connect_saved_host_profile`](../../app/festerm-mobile/src/host_clients.rs) — loads a saved recipe and starts the normal offline host flow
- [`select_host_recipe`](../../app/festerm-mobile/src/host_clients.rs) — binds account, locator, saved recipe, and clears stale trust

Evidence:
- [`mobile_host_saved_connect_loaded_receipt_continues_without_asserting_host_enrollment`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves saved receipt continuation does not invent host enrollment
- [`mobile_host_selecting_another_host_clears_saved_recipe_and_trust_but_preserves_originals`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves selection resets stale recipe/trust while keeping protected originals

Caveats:
- Selection stays offline until discovery is explicitly re-enabled.
- Saved connect decisions must never mint a new authority.
- Switching hosts must preserve retained originals instead of replacing them.

## Session policy

Use for: Deciding whether a host should resume, attach, create, or require review before launch.

- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — resolves saved intent into attach, resume, or create policy
- [`continue_saved_originals`](../../app/festerm-mobile/src/host_clients.rs) — blocks retries while retained originals remain pending review

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves resume-only logic accepts same logical target with a fresh generation
- [`mobile_host_saved_custom_launch_requires_explicit_review_before_creation`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves custom launch creation is gated by explicit review

Caveats:
- Resume and attach must compare exact logical generation and account authority.
- Retained originals stall retries until review or explicit reopen.
- Privacy invalidation cancels owner tokens before stale work can mint state.

## Files admission

Use for: Opening files browsing or transfer sessions only while the app is foregrounded, unlocked, and still trusted.

- [`files_account_guard`](../../app/festerm-mobile/src/host_clients.rs) — validates the account still exists before file access is used
- [`files_admission_epoch`](../../app/festerm-mobile/src/host_clients.rs) — requires active unlocked app state and a matching privacy epoch
- [`files_admitted_token`](../../app/festerm-mobile/src/host_clients.rs) — binds the files UI to a cancellation token for this epoch

Evidence:
- [`files_privacy_invalidation_between_admission_and_registration_never_mints_a_new_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves stale admissions are cancelled and cannot reuse a new epoch
- [`files_retry_foreground_admission_after_device_lock_and_home_uses_fresh_epoch`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves a post-lock retry acquires a fresh epoch and token

Caveats:
- The app must be foregrounded and unlocked before admission is accepted.
- Native privacy and lock transitions invalidate old tokens even if queued UI work remains.
- Typed errors must avoid exposing remote paths, tokens, or native credential references.

## Protected originals

Use for: Verifying original host state and recovery fences before create or end actions can emit work.

- [`native_host_approval_root`](../../app/festerm-mobile/src/host_clients.rs) — roots approval and profile authority in the native app sandbox
- [`recover_mobile_originals`](../../app/festerm-mobile/src/host_clients.rs) — recovers protected originals from the sandbox or profile store
- [`review_end`](../../app/festerm-mobile/src/host_clients.rs) — builds a guarded end intent only after exact session and host checks

Evidence:
- [`mobile_host_recovery_fence_create_and_end_before_explicit_reopen_issue_nothing`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves create/end do nothing until protected originals are explicitly reopened
- [`mobile_host_end_registry_never_replaces_original_after_account_or_protected_authority_change`](../../app/festerm-mobile/src/host_clients_tests.rs) — proves end records reject account or authority drift

Caveats:
- Approval authority cannot fall back to a changed or legacy profile path.
- Originals remain inert until explicit reopen and authorization checks pass.
- Exact host identity, account, and protected principal must match before any end is accepted.
