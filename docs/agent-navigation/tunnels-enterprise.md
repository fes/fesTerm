<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "399393f5f34e5efbd3b33f64e4cabf8ded80bef037f395ac30c96355bec2247b"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns desktop host consent, tunnel discovery and exact host binding, rooted file access boundaries, and enterprise PowerShell/SSH session trust for dev tunnels.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host consent

Use for: When a desktop host must approve settings before serving ordinary or file-access clients

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Approved host settings and filesystem policy before enable
- [`CurrentHostPolicySource`](../../crates/festerm-host-setup/src/ordinary.rs) — Fresh ordinary policy and readiness checks for remote access

Evidence:
- [`host_desktop_consent_atomically_binds_settings_and_exact_snapshot`](../../crates/festerm-host-setup/src/lifecycle.rs) — Binds approval to the exact snapshot and rejects drift
- [`readiness_diagnostic_is_bounded_per_static_reason_without_tick_noise`](../../crates/festerm-host-setup/src/ordinary.rs) — Coalesces repeated readiness refresh reasons

Caveats:
- Settings must be re-confirmed after changes before runtime continues
- Ordinary access requires a verified lease, not just identity

## Discovery binding

Use for: When a UI resolves a selected hosted session and the exact host binding behind it

- [`HostBinding`](../../crates/festerm-tunnel-client/src/service.rs) — Exact selected tunnel host identity and public key
- [`Inventory`](../../app/festerm/src/discovery.rs) — Native, tmux, screen, and hosted runtime inventory with periodic refresh

Evidence:
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — Publishes change and keeps polling alive

Caveats:
- Configuration alone never authorizes a host or resource
- Selection must match the exact binding and tunnel port label

## Rooted files

Use for: When a client browses or transfers files through an authorized host boundary

- [`Policy`](../../crates/festerm-tunnel-bridge/src/file_protocol.rs) — Rooted file policy with allowed locations and write/delete constraints
- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Validated root traversal and file operations behind the host boundary

Evidence:
- [`rooted_files_enumerate_stream_and_refuse_escape_and_read_only_writes`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Rejects escape paths and read-only writes

Caveats:
- Retained roots never follow reparse links outside the allowed union
- Mutation checks compare exact held directories, not path strings

## PowerShell SSH

Use for: When a remote enterprise session runs PowerShell over explicit SSH trust and PSRP

- [`PowerShellCommand`](../../crates/festerm-powershell/src/lib.rs) — Runs scripts over the authenticated PSRP stream without shell fallback
- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — SSH subsystem wrapper for structured PSRP over explicit host trust

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Real PSRP SSH session round-trips streams and rejects misuse

Caveats:
- SSH uses explicit host-key trust and no PTY or shell fallback
- The subsystem opens a native PowerShell endpoint, not a shell
