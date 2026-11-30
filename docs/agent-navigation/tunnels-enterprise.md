<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "dfaf3fd0f2a0c5c418eaa3f2bbe72d39d13034d99db3a89b94ddde107e64c055"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns host consent, tunnel discovery and binding, rooted file access, and enterprise-authorized PowerShell/SSH boundaries for dev tunnels.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host consent

Use for: Before a desktop host can serve ordinary or file-access clients

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Approved host settings and filesystem policy before enable
- [`CurrentHostPolicySource`](../../crates/festerm-host-setup/src/ordinary.rs) — Fresh ordinary policy and readiness checks for remote access

Evidence:
- [`host_desktop_consent_atomically_binds_settings_and_exact_snapshot`](../../crates/festerm-host-setup/src/lifecycle.rs) — Binds approved settings to the exact snapshot, rejecting drift
- [`readiness_diagnostic_is_bounded_per_static_reason_without_tick_noise`](../../crates/festerm-host-setup/src/ordinary.rs) — Coalesces repeated readiness refresh reasons

Caveats:
- Settings must be re-confirmed after changes before runtime continues
- Ordinary access requires a verified lease, not just identity
- Admission waits for the real service lease, not drifted consent

## Discovery binding

Use for: When a UI or workflow resolves a selected hosted session and its exact host binding

- [`Inventory`](../../app/festerm/src/discovery.rs) — Native, tmux, screen, and hosted runtime inventory with periodic refresh
- [`HostBinding`](../../crates/festerm-tunnel-client/src/service.rs) — Exact selected tunnel host identity and public key
- [`resolve_host`](../../crates/festerm-tunnel-client/src/service.rs) — Resolves the selected host by explicit label, not legacy bridge ports

Evidence:
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — Publishes change and keeps polling alive

Caveats:
- Configuration alone never authorizes a host or resource
- Selection must match the exact binding and tunnel port label
- Discovery redraws on actual change, not artifact churn

## Rooted files

Use for: When a client browses or transfers files through an authorized host boundary

- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Rooted file service with validated allowed roots and path checks
- [`FirstFailure`](../../crates/festerm-tunnel-bridge/src/files_endpoint/first_failure.rs) — Retains content-free uncertainty notices after transfer cleanup

Evidence:
- [`rooted_files_enumerate_stream_and_refuse_escape_and_read_only_writes`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Rejects escape paths and read-only write attempts
- [`failed_transfer_cleanup_retains_a_content_free_uncertainty_notice`](../../crates/festerm-tunnel-bridge/src/files_endpoint/first_failure.rs) — Keeps transfer notices content-free while preserving uncertainty

Caveats:
- Retained roots never follow reparse links outside the allowed union
- Mutation checks compare exact held directories, not path strings
- Transfer notices stay content-free while preserving uncertainty

## PowerShell SSH

Use for: When a remote enterprise session runs PowerShell over explicit SSH trust and PSRP

- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — SSH subsystem wrapper for structured PSRP over explicit host trust
- [`PowerShellCommand`](../../crates/festerm-powershell/src/lib.rs) — Runs scripts over the authenticated PSRP stream without shell fallback

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Real PSRP SSH session round-trips streams and rejects misuse

Caveats:
- SSH uses explicit host-key trust and no PTY or shell fallback
- The subsystem opens a native PowerShell endpoint, not a shell
- No client recipe may import host state or grants
