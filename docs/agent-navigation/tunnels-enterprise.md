<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "f5b4c2af81688bcdac77016c9dec15665a30058651cb224c60424cd05a9e894b"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns host-local approval, exact tunnel discovery, rooted file transfer, and SSH-backed PowerShell trust boundaries for hosted dev tunnels and enterprise profiles.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host lifecycle

Use for: Which host settings and profile generations are approved before remote access?

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Approved desktop consent and filesystem policy before enable
- [`Request`](../../crates/festerm-host-setup/src/local_profiles.rs) — Exact saved profile selection and local start gate under the lifecycle lease

Evidence:
- [`host_enable_requires_exact_foreground_settings_and_binds_the_ticket`](../../crates/festerm-host-setup/src/lifecycle.rs) — Rejects stale snapshots and binds the exact approved ticket
- [`local_catalog_remote_off_disabled_host_create_reuse_unshare_and_restore_same_generation`](../../crates/festerm-host-setup/src/local_profiles.rs) — Proves exact generation survives remote-off and restore transitions

Caveats:
- Settings must be re-confirmed after drift before runtime continues.
- Local start checks refuse stale or unknown authority instead of silently reusing state.

## Discovery binding

Use for: Which exact host endpoint and live inventory is selected for a hosted session?

- [`Inventory`](../../app/festerm/src/discovery.rs) — Polls native, tmux, screen, and hosted runtime session inventory
- [`Discovery`](../../app/festerm/src/discovery.rs) — Coalesces refresh work and emits real inventory change events

Evidence:
- [`native_inventory_keeps_same_name_sessions_in_their_exact_roots`](../../app/festerm/src/discovery.rs) — Keeps sessions tied to their exact runtime roots
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — Publishes real changes and keeps polling alive

Caveats:
- Selection must match the exact host label and current binding.
- Discovery only publishes real changes, not stale snapshots.

## Rooted files

Use for: Which file roots are allowed, and how are escapes and writes blocked?

- [`Policy`](../../crates/festerm-tunnel-bridge/src/file_protocol.rs) — Validated root and allowed-file policy for rooted transfer sessions
- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Opens only rooted directories and blocks escaping writes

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

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Validates a round-trip PSRP session over an explicit SSH subsystem
- [`assert_host_call_rejection_is_bounded_and_session_survives`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Proves rejected host calls stay bounded without invalidating the session

Caveats:
- SSH uses explicit host-key trust and no PTY or shell fallback.
- Structured PSRP only runs over the authenticated stream.
