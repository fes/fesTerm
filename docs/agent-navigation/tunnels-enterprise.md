<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "f35bfabb56ee13bc389fbd0430312bd4c6331ef96cbda08645c7138f77953163"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns host-local consent, exact live-session discovery, authenticated HOST binding, and rooted file and PowerShell trust boundaries for enterprise dev tunnels.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host Consent

Use for: When enabling or restoring a saved host profile before a tunnel can start.

- [`Store`](../../crates/festerm-host-setup/src/lifecycle.rs) — Authorizes foreground settings and reserves the exact enable ticket.
- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Validates desktop consent, filesystem policy, and startup gates.

Evidence:
- [`host_enable_requires_exact_foreground_settings_and_binds_the_ticket`](../../crates/festerm-host-setup/src/lifecycle.rs) — Rejects drift and binds the approved ticket.
- [`host_provisioning_refuses_settings_that_drift_from_the_approved_ticket`](../../crates/festerm-host-setup/src/lifecycle.rs) — Prevents forged provisioning after approval.

Caveats:
- Settings must be re-confirmed after drift before runtime continues.
- Local start checks refuse stale or unknown authority instead of silently reusing state.
- Filesystem policy is gated on explicit provider-authorized remote access.

## Session Discovery

Use for: When choosing which exact host endpoint and live session inventory item is selected.

- [`NativeSession`](../../app/festerm/src/discovery.rs) — Retains each runtime root and hosted-source identity exactly.
- [`Discovery`](../../app/festerm/src/discovery.rs) — Coalesces polling and publishes only real inventory changes.

Evidence:
- [`native_inventory_keeps_same_name_sessions_in_their_exact_roots`](../../app/festerm/src/discovery.rs) — Keeps same-name sessions in distinct runtime roots and tags.

Caveats:
- Selection must match the exact host label and current binding.
- Discovery emits real changes, not stale snapshots.
- Hosted-runtime roots are intentionally split from default native roots.

## HOST Identity

Use for: When a client authenticates a host and opens a terminal or file channel.

- [`ApprovedContext`](../../crates/festerm-tunnel-bridge/src/host_client.rs) — Revalidates protected approval and the chosen binding before network access.
- [`HostSession`](../../crates/festerm-tunnel-bridge/src/host_client/session.rs) — Presents a live session only after adoption and confirmed activation.

Evidence:
- [`selected_host_session_presents_only_after_frontend_adoption_and_confirmed_activation`](../../crates/festerm-tunnel-bridge/src/host_client/session_tests.rs) — Session appears only after adoption and confirmed activation.

Caveats:
- A control proof never authorizes a sibling terminal or file channel.
- Binding must match the approved host, account, endpoint, and fingerprint.
- Takeover and reclaim semantics are gated by explicit host consent.

## Trust Boundaries

Use for: When file or PowerShell access must stay inside the selected host-rooted trust boundary.

- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Opens only rooted directories and blocks escape writes in the local namespace.
- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — Runs structured PSRP over an explicit SSH subsystem instead of a PTY or shell.

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Round-trips PSRP over a clear SSH subsystem without a PTY fallback.

Caveats:
- Mutations must stay inside the validated root and allowed locations.
- No shell or PTY fallback is accepted after the SSH subsystem path is chosen.
- Either side fails closed when the trusted path or SSH channel is not proven.
