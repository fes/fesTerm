<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "68cd812c0d15c18cab30c3a36cf4bfa3f8b255cde8ed1b96c4592ca7c3a4e730"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns host consent, hosted discovery, rooted file access, and enterprise authorization boundaries for ordinary and PowerShell access.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host consent

Use for: Which local settings and identity are accepted before hosting can start?

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Validated desktop consent and exact policy snapshot
- [`CurrentHostPolicySource`](../../crates/festerm-host-setup/src/ordinary.rs) — Fresh ordinary policy and readiness gating

Evidence:
- [`host_desktop_consent_atomically_binds_settings_and_exact_snapshot`](../../crates/festerm-host-setup/src/lifecycle.rs) — Binds approved settings to the exact snapshot and rejects drift
- [`readiness_diagnostic_is_bounded_per_static_reason_without_tick_noise`](../../crates/festerm-host-setup/src/ordinary.rs) — Deduplicates readiness refresh reasons per cause

Caveats:
- Changed settings require foreground review before runtime proceeds.
- Admission waits for the real service lease, not drifted consent.
- Ordinary access never acquires permission from identity alone.

## Discovery binding

Use for: How are hosted sessions and exact host bindings discovered without stale UI state?

- [`Inventory`](../../app/festerm/src/discovery.rs) — Native, tmux, screen, and hosted runtime inventory
- [`HostBinding`](../../crates/festerm-tunnel-client/src/service.rs) — Resolved tunnel host identity and public key

Evidence:
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — Publishes inventory changes and keeps polling alive

Caveats:
- Configuration alone never authorizes a host or resource.
- Selection must match the exact binding and tunnel port label.
- Discovery redraws on actual change, not artifact churn.

## Rooted files

Use for: Which file boundary prevents escape and preserves safe transfer failure notices?

- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Rooted file service with validated allowed roots
- [`FirstFailure`](../../crates/festerm-tunnel-bridge/src/files_endpoint/first_failure.rs) — Content-free uncertainty notice after transfer failures

Evidence:
- [`rooted_files_enumerate_stream_and_refuse_escape_and_read_only_writes`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Refuses escape paths and read-only writes
- [`failed_transfer_cleanup_retains_a_content_free_uncertainty_notice`](../../crates/festerm-tunnel-bridge/src/files_endpoint/first_failure.rs) — Keeps transfer notices content-free and uncertain

Caveats:
- Retained roots never follow reparse links outside the allowed union.
- Mutation checks compare exact held directories, not path strings.
- Transfer notices stay content-free while preserving uncertainty.

## PowerShell SSH

Use for: How are PowerShell sessions bounded to explicit SSH trust and PSRP transport?

- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — SSH subsystem wrapping PSRP with explicit host-key trust

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Real PSRP SSH session round-trips streams and rejects misuse

Caveats:
- SSH uses explicit host-key trust and no PTY or shell fallback.
- The subsystem is opened as a native PowerShell endpoint, not a shell.
- No client recipe may import host state or grants.
