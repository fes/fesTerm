<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "558f4906d030eb8af1e08c95daa69e8746a0a7220069c48e839440967574c95d"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns host consent, exact session discovery, authenticated HOST identity, and rooted file and PowerShell trust boundaries for enterprise dev tunnels.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host Consent

Use for: When enabling or restoring a saved host profile before a tunnel can start.

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Validates consent, filesystem policy, and binding before enable.
- [`ensure`](../../crates/festerm-host-setup/src/local_profiles.rs) — Reopens only the exact saved generation and rejects stale state.

Evidence:
- [`host_enable_requires_exact_foreground_settings_and_binds_the_ticket`](../../crates/festerm-host-setup/src/lifecycle.rs) — Rejects drifted settings and binds the approved ticket.

Caveats:
- Settings must be re-confirmed after drift.
- Local start checks refuse stale authorities.
- Filesystem access requires provider-authorized remote access.

## Session Discovery

Use for: When selecting the exact host endpoint and live inventory item.

- [`NativeSession`](../../app/festerm/src/discovery.rs) — Keeps runtime root and hosted-source identity exact.
- [`Discovery`](../../app/festerm/src/discovery.rs) — Coalesces polling and emits only real inventory changes.

Evidence:
- [`native_inventory_keeps_same_name_sessions_in_their_exact_roots`](../../app/festerm/src/discovery.rs) — Preserves exact runtime roots and hosted source names.

Caveats:
- Selection must match the host label and binding.
- Discovery does not collapse distinct runtime roots.
- Hosted roots are split from default native roots.

## HOST Identity

Use for: When a client authenticates a host and opens a terminal or file channel.

- [`Hello`](../../crates/festerm-tunnel-bridge/src/protocol.rs) — Negotiates files, takeover, and snapshot schema in the handshake.
- [`ApprovedContext`](../../crates/festerm-tunnel-bridge/src/host_client.rs) — Validates protected approval and network binding before access.

Evidence:
- [`selected_host_session_presents_only_after_frontend_adoption_and_confirmed_activation`](../../crates/festerm-tunnel-bridge/src/host_client/session_tests.rs) — Session appears only after adoption and activation.

Caveats:
- A control proof never authorizes a sibling session.
- Binding must match host, account, endpoint, and key fingerprint.
- Takeover and reclaim are gated by explicit host consent.

## Trust Boundaries

Use for: When file or PowerShell access must stay within the selected host-rooted boundary.

- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Opens rooted directories and blocks escape writes in the local namespace.
- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — Runs PSRP over an explicit SSH subsystem instead of a PTY.

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Round-trips PSRP over an SSH subsystem without a PTY fallback.

Caveats:
- Mutations must stay inside the validated root and allowed locations.
- No shell or PTY fallback is accepted after the SSH path is chosen.
- Either side fails closed when the trusted path or SSH channel is not proven.
