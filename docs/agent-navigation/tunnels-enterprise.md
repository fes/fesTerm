<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "c800d2ce228708e50ef10d0691febdf8de4bdea75186cf3c1f5f34b88cd079da"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns host-local consent, exact live-session discovery, authenticated HOST binding, and rooted file and PowerShell trust boundaries for enterprise dev tunnels.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Local bind selection

Use for: Choosing a socket source IP before SSH or tunnel connection setup.

- [`LocalBindDraft`](../../app/festerm/src/local_bind.rs) — Tracks mode, manual address, and discovered source candidates.
- [`parse_local_bind_address`](../../app/festerm/src/local_bind.rs) — Rejects wildcard, multicast, link-local, and mapped addresses.
- [`show_local_bind_draft_with_discovery`](../../app/festerm/src/local_bind.rs) — Shows the UI, refreshes addresses, and filters unsupported routes.

Evidence:
- [`malformed_and_scoped_source_addresses_are_rejected_before_connecting`](../../app/festerm/src/local_bind.rs) — Rejects invalid and scoped source addresses before connection.

Caveats:
- Ask mode must resolve before the backend profile is built.
- Automatic mode must not inject any source bind address.
- Discovery must ignore unsupported routes silently instead of accepting them.

## Host consent gating

Use for: Enabling or restoring a saved host profile before a tunnel can start.

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Validates desktop consent, filesystem policy, and startup gates.
- [`Store`](../../crates/festerm-host-setup/src/lifecycle.rs) — Authorizes foreground settings and reserves the exact enable ticket.
- [`request_enable`](../../crates/festerm-host-setup/src/lifecycle.rs) — Binds the approved configuration to the current epoch and installation.

Evidence:
- [`host_enable_requires_exact_foreground_settings_and_binds_the_ticket`](../../crates/festerm-host-setup/src/lifecycle.rs) — Rejects drift and binds the approved ticket before provisioning.
- [`host_provisioning_refuses_settings_that_drift_from_the_approved_ticket`](../../crates/festerm-host-setup/src/lifecycle.rs) — Prevents forged provisioning by checking drift against the approved ticket.

Caveats:
- Settings must be re-confirmed after drift before runtime continues.
- Local start checks refuse stale or unknown authority instead of reusing state.
- Filesystem policy is gated on explicit provider-authorized remote access.

## Session discovery

Use for: Choosing the exact host endpoint and live session inventory item.

- [`NativeSession`](../../app/festerm/src/discovery.rs) — Retains each runtime root and hosted-source identity exactly.
- [`Inventory`](../../app/festerm/src/discovery.rs) — Coalesces native and hosted discovery while preserving distinct runtime roots.
- [`Discovery`](../../app/festerm/src/discovery.rs) — Publishes only real inventory changes and refreshes the background worker.

Evidence:
- [`native_inventory_keeps_same_name_sessions_in_their_exact_roots`](../../app/festerm/src/discovery.rs) — Keeps same-name sessions in distinct runtime roots and labels.

Caveats:
- Selection must match the exact host label and current binding.
- Discovery emits real changes, not stale snapshots.
- Hosted-runtime roots are intentionally split from default native roots.

## Host session identity

Use for: Authenticating a selected host before opening a terminal or file channel.

- [`ApprovedContext`](../../crates/festerm-tunnel-bridge/src/host_client.rs) — Revalidates approval and binding before any network access.
- [`HostSession`](../../crates/festerm-tunnel-bridge/src/host_client/session.rs) — Presents a live session only after adoption and confirmed activation.

Evidence:
- [`selected_host_session_presents_only_after_frontend_adoption_and_confirmed_activation`](../../crates/festerm-tunnel-bridge/src/host_client/session_tests.rs) — Session appears only after adoption and activation are confirmed.

Caveats:
- A control proof never authorizes a sibling terminal or file channel.
- Binding must match the approved host, account, endpoint, and fingerprint.
- Takeover and reclaim are gated by explicit host consent.

## Trust boundaries

Use for: Keeping file or PowerShell access inside the selected host-rooted trust boundary.

- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Opens only rooted directories and blocks escape writes in the local namespace.
- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — Runs structured PSRP over an explicit SSH subsystem, not PTY or shell.

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Round-trips PSRP over a clear SSH subsystem without PTY fallback.

Caveats:
- Mutations must stay inside the validated root and allowed locations.
- No shell or PTY fallback is accepted once the SSH subsystem path is chosen.
- Either side fails closed when the trusted path or SSH channel is not proven.
