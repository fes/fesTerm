<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "7ca80197e30c00f6760d485c9ad2ab3880c0426c284f7284df61816757e8bd69"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns host-local consent, exact session discovery, authenticated HOST identity, and rooted execution/file trust boundaries for hosted dev tunnels and enterprise profiles.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host consent

Use for: Which host settings and saved profile generations are accepted before a tunnel starts?

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Protected desktop consent and filesystem policy before enable
- [`ensure`](../../crates/festerm-host-setup/src/local_profiles.rs) — Reopen or start only under stale-safe local profile checks

Evidence:
- [`host_enable_requires_exact_foreground_settings_and_binds_the_ticket`](../../crates/festerm-host-setup/src/lifecycle.rs) — Rejects stale snapshots and binds the approved ticket
- [`local_catalog_remote_off_disabled_host_create_reuse_unshare_and_restore_same_generation`](../../crates/festerm-host-setup/src/local_profiles.rs) — Keeps the exact generation across remote-off and restore

Caveats:
- Settings must be re-confirmed after drift before runtime continues.
- Local start checks refuse stale or unknown authority instead of silently reusing state.
- Filesystem policy is gated on explicit provider-authorized remote access.

## Session discovery

Use for: Which exact host endpoint and live inventory is selected for a hosted session?

- [`NativeSession`](../../app/festerm/src/discovery.rs) — Preserves exact runtime_root and hosted-source identity
- [`Discovery`](../../app/festerm/src/discovery.rs) — Coalesces refresh and publishes real inventory changes

Evidence:
- [`native_inventory_keeps_same_name_sessions_in_their_exact_roots`](../../app/festerm/src/discovery.rs) — Keeps sessions tied to their exact runtime roots
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — Publishes only real changes and keeps polling alive

Caveats:
- Selection must match the exact host label and current binding.
- Discovery only emits real changes, not stale snapshots.
- Hosted-runtime roots are deliberately separated from default native roots.

## HOST protocol

Use for: How is an authenticated HOST connection and terminal session admitted without trusting raw transports?

- [`Hello`](../../crates/festerm-tunnel-bridge/src/protocol.rs) — Negotiates files, takeover, and the snapshot schema
- [`Description`](../../crates/festerm-tunnel-bridge/src/protocol.rs) — Advertises attached-by and reclaim semantics for a target

Evidence:
- [`docs/adr/0084-host-based-dev-tunnels.md`](../../docs/adr/0084-host-based-dev-tunnels.md) — ADR splits host identity, session identity, and live generation from raw transport trust.
- [`docs/host-protocol.md`](../../docs/host-protocol.md) — Canonical HOST contract defines authenticated runtime composition and guarded admission.

Caveats:
- A control proof never authorizes a sibling terminal or file channel.
- Binding must match the approved host, account, endpoint, and key fingerprint.
- Takeover and reclaim semantics are gated by explicit host consent.

## Trust boundaries

Use for: Which local roots and explicit SSH trust boundaries keep file and shell access inside the intended authority?

- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Opens only rooted directories and blocks escape paths and writes
- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — Runs native PowerShell over an explicit SSH subsystem PSRP stream

Evidence:
- [`rooted_files_refuse_symlink_escape`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Rejects symlink escape attempts in the rooted namespace
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Round-trips PSRP over an explicit SSH subsystem

Caveats:
- Mutations must stay inside the validated root and allowed-location set.
- SSH uses explicit host-key trust and no PTY or shell fallback.
- Rejections must be bounded without invalidating the session.
