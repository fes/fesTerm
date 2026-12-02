<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "9f126a1ee7bc388a7a62dbe6cdbdf45e4d1a643eb8466fcbf7240eb08d5f3ef0"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns desktop host consent, exact tunnel binding, rooted file trust boundaries, and enterprise PowerShell/SSH access for dev tunnels.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host consent

Use for: A host must approve settings before serving ordinary or file-access clients.

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Approved host settings and exact filesystem policy before enable.
- [`CurrentHostPolicySource`](../../crates/festerm-host-setup/src/ordinary.rs) — Provider-authenticated ordinary policy and fresh readiness checks.

Evidence:
- [`host_desktop_consent_atomically_binds_settings_and_exact_snapshot`](../../crates/festerm-host-setup/src/lifecycle.rs) — Approves only the current snapshot and rejects drift.
- [`readiness_diagnostic_is_bounded_per_static_reason_without_tick_noise`](../../crates/festerm-host-setup/src/ordinary.rs) — Coalesces repeated readiness refresh reasons.

Caveats:
- Settings must be re-confirmed after changes before runtime continues.
- Ordinary access requires approved policy, not just identity.

## Discovery binding

Use for: A UI resolves a selected hosted session and the exact host binding behind it.

- [`resolve_host`](../../crates/festerm-tunnel-client/src/service.rs) — Selects the exact host-labeled tunnel endpoint and binds to the host.
- [`Inventory`](../../app/festerm/src/discovery.rs) — Polls native, tmux, screen, and hosted runtime session inventory.

Evidence:
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — Publishes change and keeps polling alive.

Caveats:
- Selection must match the exact binding and tunnel port label.
- Discovery only publishes actual inventory changes, not stale snapshots.

## Rooted files

Use for: A client browses or transfers files through an authorized host boundary.

- [`Policy`](../../crates/festerm-tunnel-bridge/src/file_protocol.rs) — Rooted file policy with allowed directories and mutation rules.
- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Validates roots and serves only rooted file operations.

Evidence:
- [`rooted_files_enumerate_stream_and_refuse_escape_and_read_only_writes`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Rejects escape paths and read-only writes.

Caveats:
- Retained roots never follow reparse links outside the allowed union.
- Mutation checks compare exact held directories, not path strings.

## PowerShell SSH

Use for: A remote enterprise session runs PowerShell over explicit SSH trust and PSRP.

- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — Runs native PowerShell over explicit SSH subsystem PSRP.
- [`PowerShellCommand`](../../crates/festerm-powershell/src/lib.rs) — Executes one script through the authenticated PSRP stream.

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Real PSRP SSH session round-trips streams and rejects misuse.

Caveats:
- SSH uses explicit host-key trust and no PTY or shell fallback.
- Structured PSRP only runs over the authenticated stream.
