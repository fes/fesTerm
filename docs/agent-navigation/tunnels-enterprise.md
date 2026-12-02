<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "8724680dc6e7a93f6158098d3b24c022b2e548f6d273b65da7a9d8d67b439bbb"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns desktop host consent, exact tunnel host binding, rooted file boundaries, and enterprise PowerShell/SSH trust for dev tunnels.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host consent

Use for: A desktop host must approve settings before serving ordinary or file-access clients.

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Approved host settings and filesystem policy before enable.
- [`CurrentHostPolicySource`](../../crates/festerm-host-setup/src/ordinary.rs) — Fresh ordinary policy and readiness checks for remote access.

Evidence:
- [`host_desktop_consent_atomically_binds_settings_and_exact_snapshot`](../../crates/festerm-host-setup/src/lifecycle.rs) — Binds approval to the exact snapshot and rejects drift.
- [`readiness_diagnostic_is_bounded_per_static_reason_without_tick_noise`](../../crates/festerm-host-setup/src/ordinary.rs) — Coalesces repeated readiness refresh reasons.

Caveats:
- Settings must be re-confirmed after changes before runtime continues.
- Ordinary access requires approved policy, not just identity.
- File access requires ProviderOwner mode and a validated absolute root.

## Discovery binding

Use for: A UI resolves a selected hosted session and the exact host binding behind it.

- [`HostBinding`](../../crates/festerm-tunnel-client/src/service.rs) — Exact selected tunnel host identity and public key.
- [`Inventory`](../../app/festerm/src/discovery.rs) — Native, tmux, screen, and hosted runtime inventory with periodic refresh.

Evidence:
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — Publishes change and keeps polling alive.

Caveats:
- Configuration alone never authorizes a host or resource.
- Selection must match the exact binding and tunnel port label.
- Discovery only publishes actual inventory changes, not stale snapshots.

## Rooted files

Use for: A client browses or transfers files through an authorized host boundary.

- [`Policy`](../../crates/festerm-tunnel-bridge/src/file_protocol.rs) — Rooted file policy with allowed locations and write/delete constraints.
- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Validated root traversal and file operations behind the host boundary.

Evidence:
- [`rooted_files_enumerate_stream_and_refuse_escape_and_read_only_writes`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Rejects escape paths and read-only writes.

Caveats:
- Retained roots never follow reparse links outside the allowed union.
- Mutation checks compare exact held directories, not path strings.
- Traversal is denied before any read or write can proceed.

## PowerShell SSH

Use for: A remote enterprise session runs PowerShell over explicit SSH trust and PSRP.

- [`PowerShellCommand`](../../crates/festerm-powershell/src/lib.rs) — Runs scripts over the authenticated PSRP stream without shell fallback.
- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — SSH subsystem wrapper for structured PSRP over explicit host trust.

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Real PSRP SSH session round-trips streams and rejects misuse.

Caveats:
- SSH uses explicit host-key trust and no PTY or shell fallback.
- The subsystem opens a native PowerShell endpoint, not a shell.
- Structured PSRP is only used over the authenticated stream.
