<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "71dc9810e316dd5fb90e0694ceb9ab4b2be8be1a6b93e37049b5faef57a36cb6"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns host-local consent, exact session discovery, and host-rooted trust boundaries for enterprise dev tunnels.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Local bind selection

Use for: When choosing the socket source IP before SSH or tunnel startup.

- [`LocalBindDraft`](../../app/festerm/src/local_bind.rs) — Tracks mode, manual address, and discovered candidates.
- [`parse_local_bind_address`](../../app/festerm/src/local_bind.rs) — Rejects wildcard, multicast, link-local, and mapped addresses.

Evidence:
- [`malformed_and_scoped_source_addresses_are_rejected_before_connecting`](../../app/festerm/src/local_bind.rs) — Proves invalid source addresses are blocked before connection.

Caveats:
- Ask mode must resolve before the backend profile is built.
- Automatic mode must not inject a source bind address.
- Discovery must ignore unsupported routes silently.

## Host consent gating

Use for: When enabling or restoring a saved host profile before a tunnel can start.

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Validates consent, filesystem policy, and startup gates.
- [`Store`](../../crates/festerm-host-setup/src/lifecycle.rs) — Authorizes foreground settings and binds the exact enable ticket.

Evidence:
- [`host_enable_requires_exact_foreground_settings_and_binds_the_ticket`](../../crates/festerm-host-setup/src/lifecycle.rs) — Proves drifted settings are rejected and the approved ticket is bound.

Caveats:
- Settings must be re-confirmed after drift before runtime continues.
- Local start checks refuse stale or unknown authority instead of reusing state.
- Filesystem policy is gated on explicit provider-authorized remote access.

## Session discovery

Use for: When selecting the exact host endpoint and live session inventory item.

- [`Inventory`](../../app/festerm/src/discovery.rs) — Coalesces native and hosted roots without collapsing distinct sessions.
- [`NativeSession`](../../app/festerm/src/discovery.rs) — Carries each runtime root and source for exact selection.

Evidence:
- [`native_inventory_keeps_same_name_sessions_in_their_exact_roots`](../../app/festerm/src/discovery.rs) — Proves same-name sessions stay distinct and preserve exact labels.

Caveats:
- Selection must match the exact host label and current binding.
- Discovery emits real changes, not stale snapshots.
- Hosted-runtime roots are intentionally split from default native roots.

## Trust boundaries

Use for: When keeping file or PowerShell access inside the host-rooted trust boundary.

- [`crates/festerm-tunnel-bridge/src/filesystem.rs`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Opens only rooted directories and blocks escape writes in the local namespace.
- [`PowerShellEndpoint`](../../crates/festerm-powershell/src/lib.rs) — Holds the explicit SSH subsystem endpoint and bind address.

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Proves PSRP stays on the explicit SSH subsystem without PTY fallback.

Caveats:
- Mutations must stay inside the validated root and allowed locations.
- No shell or PTY fallback is accepted once the subsystem path is chosen.
- Either side fails closed when the trusted path or SSH channel is not proven.
