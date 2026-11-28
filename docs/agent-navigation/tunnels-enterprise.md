<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "72f87d55218a160f556b398044577828e36cd2148a645d4b6c3c882a84481280"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns host consent, hosted discovery, rooted file access, and the enterprise authorization boundaries for ordinary and PowerShell access.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host lifecycle

Use for: Which local settings and identity are accepted before hosting can start?

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — validated desktop consent and filesystem policy
- [`SetupBoundary`](../../crates/festerm-host-setup/src/controller.rs) — native setup boundary for sign-in and service admission

Evidence:
- [`host_desktop_consent_atomically_binds_settings_and_exact_snapshot`](../../crates/festerm-host-setup/src/lifecycle.rs) — proves consent binds the exact snapshot atomically

Caveats:
- Changed settings require foreground review before runtime proceeds.
- Admission waits for the real service lease, not drifted consent.
- No client recipe may import host state or grants.

## Discovery binding

Use for: How are hosted sessions and exact host bindings discovered without stale UI state?

- [`Inventory`](../../app/festerm/src/discovery.rs) — native, tmux, screen, and hosted runtime inventory
- [`HostBinding`](../../crates/festerm-tunnel-client/src/service.rs) — resolved tunnel host identity and public key

Evidence:
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — proves changes publish and polling continues

Caveats:
- Configuration alone never authorizes a host or resource.
- Discovery redraws on actual change, not artifact churn.
- Selection must match the exact binding and tunnel port label.

## Rooted files

Use for: Which file boundary prevents escape and preserves safe transfer failure notices?

- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — rooted file service with validated start directories
- [`FilesEndpoint`](../../crates/festerm-tunnel-bridge/src/files_endpoint.rs) — bounded SFTP adapter for browsing and transfers

Evidence:
- [`rooted_files_enumerate_stream_and_refuse_escape_and_read_only_writes`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — proves rooted reads and writes stay inside allowed locations
- [`failed_transfer_cleanup_retains_a_content_free_uncertainty_notice`](../../crates/festerm-tunnel-bridge/src/files_endpoint/first_failure.rs) — proves transfer notices stay content-free while preserving uncertainty

Caveats:
- Retained roots never follow reparse links outside the allowed union.
- Mutation checks compare exact held directories, not path strings.
- Transfer notices stay content-free while preserving uncertainty.

## Access transport

Use for: How are ordinary access and PS sessions bounded to policy and SSH transport?

- [`CurrentHostPolicySource`](../../crates/festerm-host-setup/src/ordinary.rs) — ordinary policy source anchored to owner and cloud session
- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — SSH subsystem PSRP with explicit host-key trust

Evidence:
- [`readiness_diagnostic_is_bounded_per_static_reason_without_tick_noise`](../../crates/festerm-host-setup/src/ordinary.rs) — proves readiness is deduplicated per closed reason
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — proves a real PSRP SSH session round-trips streams and rejects misuse

Caveats:
- Readiness is deduplicated per reason, not per polling tick.
- SSH uses explicit host-key trust and no PTY or shell fallback.
- Ordinary access never acquires permission from identity alone.
