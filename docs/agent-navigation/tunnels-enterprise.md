<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "ad91ccb1c50e64291a04038eba0e2bba43764762d4a72a764e62fa31807b50b3"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns host approval, exact tunnel discovery binding, rooted file trust, and enterprise PowerShell over explicit SSH and PSRP.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host approval

Use for: Which host settings and policy are approved before remote access or file roots are enabled?

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — approved desktop host settings and protected file policy before enable
- [`CurrentHostPolicySource`](../../crates/festerm-host-setup/src/ordinary.rs) — provider-authenticated ordinary policy and staged readiness refresh

Evidence:
- [`host_desktop_consent_atomically_binds_settings_and_exact_snapshot`](../../crates/festerm-host-setup/src/lifecycle.rs) — rejects stale snapshot and drift when consent is approved
- [`readiness_diagnostic_is_bounded_per_static_reason_without_tick_noise`](../../crates/festerm-host-setup/src/ordinary.rs) — coalesces repeated readiness warnings to one event per reason

Caveats:
- Settings must be re-confirmed after changes before runtime continues.
- Ordinary access requires approved policy, not just identity.

## Discovery binding

Use for: Which exact host endpoint and live inventory is selected for a hosted session?

- [`Inventory`](../../app/festerm/src/discovery.rs) — polls native, tmux, screen, and hosted runtime session inventory
- [`Discovery`](../../app/festerm/src/discovery.rs) — coalesces refresh work and emits real inventory change events

Evidence:
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — publishes real inventory changes and keeps polling alive

Caveats:
- Selection must match the exact host label and current binding.
- Discovery only publishes real changes, not stale snapshots.

## Rooted files

Use for: Which file roots are allowed, and how are escapes and writes blocked?

- [`Policy`](../../crates/festerm-tunnel-bridge/src/file_protocol.rs) — validated root and allowed-file policy for rooted transfer sessions
- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — opens only rooted directories and blocks escaping writes

Evidence:
- [`rooted_files_enumerate_stream_and_refuse_escape_and_read_only_writes`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — rejects escape paths and read-only writes

Caveats:
- Allowed roots never follow reparse links outside the configured union.
- Mutation checks compare exact held directories, not path strings.

## PowerShell SSH

Use for: How does enterprise PowerShell run over explicit SSH trust and PSRP?

- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — runs native PowerShell over an explicit SSH subsystem PSRP stream
- [`PowerShellCommand`](../../crates/festerm-powershell/src/lib.rs) — executes one script through the authenticated PSRP stream

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — validates a round-trip PSRP session over an explicit SSH subsystem

Caveats:
- SSH uses explicit host-key trust and no PTY or shell fallback.
- Structured PSRP only runs over the authenticated stream.
