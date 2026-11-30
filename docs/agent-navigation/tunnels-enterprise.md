<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "93ee898a1322e6a096c4133b1392825b0a10a36552531d013996ffef9eae5cda"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns host consent, tunnel discovery and binding, rooted file access, and enterprise-authorized PowerShell/SSH boundaries.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host consent

Use for: Which local settings and identity are accepted before a host can serve clients?

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Approved desktop snapshot and explicit host permissions before enable
- [`CurrentHostPolicySource`](../../crates/festerm-host-setup/src/ordinary.rs) — Fresh ordinary policy and readiness gate without drifted identity grant

Evidence:
- [`host_desktop_consent_atomically_binds_settings_and_exact_snapshot`](../../crates/festerm-host-setup/src/lifecycle.rs) — Binds approved settings to the exact snapshot and rejects drift
- [`readiness_diagnostic_is_bounded_per_static_reason_without_tick_noise`](../../crates/festerm-host-setup/src/ordinary.rs) — Coalesces repeated readiness refresh reasons per cause

Caveats:
- Changed settings require foreground confirmation before runtime proceeds.
- Ordinary access requires a verified lease, not identity alone.
- Admission waits for the real service lease, not drifted consent.

## Discovery binding

Use for: How are hosted sessions and exact host bindings discovered without stale UI state?

- [`Inventory`](../../app/festerm/src/discovery.rs) — Native, tmux, screen, and hosted runtime inventory with periodic refresh
- [`HostBinding`](../../crates/festerm-tunnel-client/src/service.rs) — Exact selected tunnel host identity and public key for the chosen endpoint

Evidence:
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — Publishes inventory changes and keeps polling alive
- [`resolve_host`](../../crates/festerm-tunnel-client/src/service.rs) — Resolves the selected tunnel by explicit host label instead of legacy bridge ports

Caveats:
- Configuration alone never authorizes a host or resource.
- Selection must match the exact binding and tunnel port label.
- Discovery redraws on actual change, not artifact churn.

## Rooted files

Use for: Which file boundary prevents escape and preserves safe transfer failure notices?

- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Rooted file service with validated allowed roots and path checks
- [`FirstFailure`](../../crates/festerm-tunnel-bridge/src/files_endpoint/first_failure.rs) — Content-free uncertainty notice retained after transfer cleanup

Evidence:
- [`rooted_files_enumerate_stream_and_refuse_escape_and_read_only_writes`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Rejects escape paths and read-only write attempts
- [`failed_transfer_cleanup_retains_a_content_free_uncertainty_notice`](../../crates/festerm-tunnel-bridge/src/files_endpoint/first_failure.rs) — Keeps transfer notices content-free while preserving uncertainty

Caveats:
- Retained roots never follow reparse links outside the allowed union.
- Mutation checks compare exact held directories, not path strings.
- Transfer notices stay content-free while preserving uncertainty.

## PowerShell SSH

Use for: How are PowerShell sessions bounded to explicit SSH trust and PSRP transport?

- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — SSH subsystem wrapper for structured PSRP over explicit host trust
- [`PowerShellCommand`](../../crates/festerm-powershell/src/lib.rs) — Runs scripts over the authenticated PSRP stream without shell fallback

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Real PSRP SSH session round-trips streams and rejects misuse

Caveats:
- SSH uses explicit host-key trust and no PTY or shell fallback.
- The subsystem opens a native PowerShell endpoint, not a shell.
- No client recipe may import host state or grants.
