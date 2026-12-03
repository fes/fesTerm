<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "c26036977f7276ec9d948f9aea8035ebd4f90fd0e286ec71afaea3d597281616"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

The domain owns host-local consent, exact session discovery, authenticated HOST identity, and rooted execution/file trust boundaries for hosted dev tunnels and enterprise profiles.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host consent

Use for: When enabling or restoring a saved host profile before a tunnel can start.

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Protects desktop consent and filesystem policy before enable.
- [`ensure`](../../crates/festerm-host-setup/src/local_profiles.rs) — Reopens only the exact saved generation and rejects stale bindings.

Evidence:
- [`host_enable_requires_exact_foreground_settings_and_binds_the_ticket`](../../crates/festerm-host-setup/src/lifecycle.rs) — Rejects drifted settings and binds the approved ticket.
- [`local_catalog_remote_off_disabled_host_create_reuse_unshare_and_restore_same_generation`](../../crates/festerm-host-setup/src/local_profiles.rs) — Retains one generation across remote-off and restore.

Caveats:
- Settings must be re-confirmed after drift before runtime continues.
- Local start checks refuse stale or unknown authority instead of silently reusing state.
- Filesystem policy is gated on explicit provider-authorized remote access.

## Session discovery

Use for: When choosing which exact host endpoint and live inventory is selected.

- [`NativeSession`](../../app/festerm/src/discovery.rs) — Keeps runtime_root and hosted-source identity exact.
- [`Discovery`](../../app/festerm/src/discovery.rs) — Coalesces polling and publishes only real inventory changes.

Evidence:
- [`native_inventory_keeps_same_name_sessions_in_their_exact_roots`](../../app/festerm/src/discovery.rs) — Preserves a session's exact runtime root and hosted source.
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — Publishes only real changes and keeps polling alive.

Caveats:
- Selection must match the exact host label and current binding.
- Discovery emits real changes, not stale snapshots.
- Hosted-runtime roots are intentionally split from default native roots.

## HOST protocol

Use for: When a client authenticates a HOST and opens a terminal or file channel.

- [`Hello`](../../crates/festerm-tunnel-bridge/src/protocol.rs) — Negotiates files, takeover, and the snapshot schema.
- [`Description`](../../crates/festerm-tunnel-bridge/src/protocol.rs) — Advertises attached-by and reclaim semantics for a target.

Evidence:
- [`docs/adr/0084-host-based-dev-tunnels.md`](../../docs/adr/0084-host-based-dev-tunnels.md) — ADR separates host identity, session identity, and generation from transport trust.
- [`docs/host-protocol.md`](../../docs/host-protocol.md) — Canonical HOST contract defines guarded admission and reclaim semantics.

Caveats:
- A control proof never authorizes a sibling terminal or file channel.
- Binding must match the approved host, account, endpoint, and key fingerprint.
- Takeover and reclaim semantics are gated by explicit host consent.

## Host runtime

Use for: When creating, attaching, and holding an authenticated host session.

- [`ApprovedContext`](../../crates/festerm-tunnel-bridge/src/host_client.rs) — Validates protected approval and binding before any network access.
- [`HostSession`](../../crates/festerm-tunnel-bridge/src/host_client/session.rs) — Tracks activation, lifecycle, and bounded session events.

Evidence:
- [`selected_host_session_presents_only_after_frontend_adoption_and_confirmed_activation`](../../crates/festerm-tunnel-bridge/src/host_client/session_tests.rs) — Session appears only after adoption and confirmed activation.
- [`selected_host_session_active_app_lock_closes_transport_without_detach_or_replay`](../../crates/festerm-tunnel-bridge/src/host_client/session_tests.rs) — App lock closes transport without fabricated detach or input replay.

Caveats:
- Binding mismatch rejects changed host, account, endpoint, or key.
- Uncertain outcomes are not treated as absence or replaced by a new shell.
- No replay occurs after a transport close or cancellation.

## Trust boundaries

Use for: When file and PowerShell access must remain inside the chosen root and SSH trust boundary.

- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Opens only rooted directories and blocks symlink and escape writes.
- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — Runs PSRP over an explicit SSH subsystem stream, not a PTY or shell.

Evidence:
- [`rooted_files_refuse_symlink_escape`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Rejects path traversal and symlink escape attempts in the rooted namespace.
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Round-trips PSRP over an explicit SSH subsystem.

Caveats:
- Mutations must stay inside the validated root and allowed locations.
- SSH uses host-key trust and no PTY or shell fallback.
- Rejections must be bounded without invalidating the session.
