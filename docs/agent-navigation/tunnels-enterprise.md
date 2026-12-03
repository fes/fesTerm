<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "0eb948cd8d37362cfff5cd800f4ad08651bb0123aeda58b1a3c6ea04d29ee883"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns host-local consent, exact session discovery, authenticated HOST protocol identity, rooted file transfer, and explicit SSH-backed PowerShell trust boundaries for hosted dev tunnels and enterprise profiles.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host consent

Use for: Which host settings and saved profile generations are accepted before a tunnel starts?

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Protected desktop consent and filesystem policy before enable
- [`Snapshot`](../../crates/festerm-host-setup/src/lifecycle.rs) — Exact approved ticket, epoch, and binding held by the lease
- [`ensure`](../../crates/festerm-host-setup/src/local_profiles.rs) — Local reopen or start only under stale-safe checks

Evidence:
- [`host_enable_requires_exact_foreground_settings_and_binds_the_ticket`](../../crates/festerm-host-setup/src/lifecycle.rs) — Rejects stale snapshots and binds the approved ticket
- [`local_catalog_remote_off_disabled_host_create_reuse_unshare_and_restore_same_generation`](../../crates/festerm-host-setup/src/local_profiles.rs) — Keeps the exact generation across remote-off and restore

Caveats:
- Settings must be re-confirmed after drift before runtime continues.
- Local start checks refuse stale or unknown authority instead of silently reusing state.
- Filesystem policy is gated on explicit provider-authorized remote access.

## Session discovery

Use for: Which exact host endpoint and live inventory is selected for a hosted session?

- [`Inventory`](../../app/festerm/src/discovery.rs) — Native, tmux, screen, and hosted runtime session inventory
- [`Discovery`](../../app/festerm/src/discovery.rs) — Coalesces refresh and publishes real inventory changes
- [`NativeSession`](../../app/festerm/src/discovery.rs) — Preserves exact runtime_root and hosted-source identity

Evidence:
- [`native_inventory_keeps_same_name_sessions_in_their_exact_roots`](../../app/festerm/src/discovery.rs) — Keeps sessions tied to their exact runtime roots
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — Publishes only real changes and keeps polling alive

Caveats:
- Selection must match the exact host label and current binding.
- Discovery only emits real changes, not stale snapshots.
- Hosted-runtime roots are deliberately separated from default native roots.

## Host protocol

Use for: How is an authenticated HOST connection and terminal session admitted without trusting raw transports?

- [`Hello`](../../crates/festerm-tunnel-bridge/src/protocol.rs) — Negotiates files, takeover, and the snapshot schema
- [`Description`](../../crates/festerm-tunnel-bridge/src/protocol.rs) — Advertises attached-by and reclaim semantics for a target

Evidence:
- [`docs/adr/0084-host-based-dev-tunnels.md`](../../docs/adr/0084-host-based-dev-tunnels.md) — ADR explains host-based tunnel identity and the resident approval model

Caveats:
- A control proof never authorizes a sibling terminal or file channel.
- Binding must match the approved host, account, endpoint, and key fingerprint.
- Takeover and reclaim are negotiated separately from raw transport admission.

## Rooted files

Use for: Which local roots are allowed, and how are escapes and writes blocked?

- [`Policy`](../../crates/festerm-tunnel-bridge/src/file_protocol.rs) — Portable root, allowed locations, and write/delete validation
- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Opens only rooted directories and blocks escaping writes
- [`validate_start_directory`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Validates the owner-selected start directory before HOST use

Evidence:
- [`rooted_files_refuse_symlink_escape`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Rejects symlink escape attempts in the rooted namespace
- [`rooted_files_refuse_windows_junction_escape`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Rejects Windows junction escape attempts

Caveats:
- Mutations must stay inside the validated root and allowed-location set.
- Root validation and write checks are separate trust boundaries and must agree.

## PowerShell SSH

Use for: How does enterprise PowerShell run over explicit SSH trust and PSRP?

- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — Runs native PowerShell over an explicit SSH subsystem PSRP stream
- [`PowerShellCommand`](../../crates/festerm-powershell/src/lib.rs) — Executes one script through the authenticated PSRP stream
- [`PowerShellSession`](../../crates/festerm-powershell/src/lib.rs) — Transport-agnostic session wrapper with explicit startup checks

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Round-trip PSRP session over an explicit SSH subsystem
- [`assert_host_call_rejection_is_bounded_and_session_survives`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Rejected host calls stay bounded without invalidating the session

Caveats:
- SSH uses explicit host-key trust and no PTY or shell fallback.
