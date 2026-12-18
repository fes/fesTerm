<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-2-flash", "sources": "5b9c435e982836c845f4c7d13eeca76689a3d56f7181eaf4e7441fa913e7c901"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns host-local consent, exact tunnel/session discovery, rooted file and PowerShell trust, and native host lifecycle enforcement.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Local source binding

Use for: Choosing or applying the socket source IP for SSH or tunnel connections.

- [`LocalBindDraft`](../../app/festerm/src/local_bind.rs) — Tracks automatic, fixed, and unresolved Ask binding modes.
- [`parse_local_bind_address`](../../app/festerm/src/local_bind.rs) — Validates numeric source addresses before profile construction.

Evidence:
- [`malformed_and_scoped_source_addresses_are_rejected_before_connecting`](../../app/festerm/src/local_bind.rs) — Rejects wildcard, multicast, link-local, mapped, and malformed inputs.

Caveats:
- Automatic mode must not add a fixed bind address.

## Consent lifecycle

Use for: Enabling, restoring, provisioning, or stopping a host profile.

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Validates startup, filesystem consent, and ordinary-access policy.
- [`Store`](../../crates/festerm-host-setup/src/lifecycle.rs) — Owns the protected lifecycle journal and exact operation leases.
- [`setup_if_current`](../../crates/festerm-host-setup/src/controller.rs) — Foreground entry point that binds setup to the reviewed exact snapshot.
- [`update_if_current`](../../crates/festerm-host-setup/src/controller.rs) — Binds stopped replacement work to the current consent and identity.

Evidence:
- [`host_enable_requires_exact_foreground_settings_and_binds_the_ticket`](../../crates/festerm-host-setup/src/lifecycle.rs) — Rejects settings drift and binds the approved enable ticket.

Caveats:
- A pending ticket never survives settings drift; users must re-confirm.

## Exact local startup

Use for: Starting or reusing a saved local profile from the exact catalog session.

- [`ensure`](../../crates/festerm-host-setup/src/local_profiles.rs) — Checks lifecycle, recipe, authority, and startup context before creating a session.
- [`Services`](../../crates/festerm-host-setup/src/services.rs) — Resolves the native helper stage and opens the local profile operation.

Evidence:
- [`local_profile_settings_mismatch_is_actionable_without_start_reservation`](../../crates/festerm-host-setup/src/local_profiles.rs) — Rejects drift without reserving or starting another generation.

Caveats:
- Cleanup, removed, stale, and settings-pending states cannot start a fallback shell.

## Native service replacement

Use for: Reconfiguring a stopped host or replacing old and candidate helper releases.

- [`complete_setup`](../../crates/festerm-host-setup/src/services/reconfiguration.rs) — Fences policy projection and requires the exact stopped native state.
- [`complete_setup_with`](../../crates/festerm-host-setup/src/services/reconfiguration.rs) — Reopens and authenticates both the old and selected complete releases.
- [`ReleaseMetadata`](../../crates/festerm-host-setup/src/services/replacement.rs) — Read-only update eligibility metadata, not execution authority.
- [`ReplacementReport`](../../crates/festerm-host-setup/src/services/replacement.rs) — Reports durable replacement state and pinned old/new provenance.

Evidence:
- [`windows_stopped_update_commits_exact_task_and_preserves_bundle_policy_and_grants`](../../crates/festerm-host-setup/src/services/replacement/windows_tests.rs) — Proves exact task, policy, bundle, and grant fences survive commit.

Caveats:
- Startup policy changes that cannot be projected require explicit replacement.

## Session and trust routes

Use for: Selecting exact hosted sessions or keeping file and PowerShell operations inside host-rooted trust.

- [`Inventory`](../../app/festerm/src/discovery.rs) — Coalesces native and hosted roots without collapsing same-name sessions.
- [`NativeSession`](../../app/festerm/src/discovery.rs) — Carries exact runtime root and source for selection.
- [`PowerShellEndpoint`](../../crates/festerm-powershell/src/lib.rs) — Defines the explicit SSH subsystem endpoint and bind address.
- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — Runs bounded structured PSRP over the SSH subsystem.

Evidence:
- [`native_inventory_keeps_same_name_sessions_in_their_exact_roots`](../../app/festerm/src/discovery.rs) — Keeps same-name sessions distinct with exact labels.

Caveats:
- Selection must match the exact host label and live binding.

## Cloud host setup

Use for: Qualifying cloud identity, helper artifacts, consent, and native setup.

- [`CloudHostAdapter`](../../crates/festerm-host-setup/src/cloud.rs) — Desktop and headless cloud setup with exact lifetime and scope checks.
- [`Manifest`](../../crates/festerm-host-setup/src/artifacts.rs) — Signed helper and host artifact metadata that gates qualification.

Evidence:
- [`host_owner_setup_missing_mac_helper_capability_refuses_before_ticket_or_sign_in`](../../crates/festerm-host-setup/src/cloud.rs) — Checks helper qualification before ticket or sign-in effects.

Caveats:
- Helper qualification is separate from account authorization.
