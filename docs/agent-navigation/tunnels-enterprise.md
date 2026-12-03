<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "48b9285ba25458e6e72c35a428c65d1e3e73be9b4af21e9953429ac33e2ba4b1"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns host-local consent, exact session discovery, authenticated HOST identity, and rooted runtime trust for enterprise dev tunnels and PowerShell access.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host consent

Use for: When enabling or restoring a saved host profile before a tunnel can start.

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Validates desktop consent, startup policy, and filesystem authorization before enable.
- [`ensure`](../../crates/festerm-host-setup/src/local_profiles.rs) — Reopens only the exact saved generation and refuses stale or mismatched authority.

Evidence:
- [`host_enable_requires_exact_foreground_settings_and_binds_the_ticket`](../../crates/festerm-host-setup/src/lifecycle.rs) — Rejects drifted settings and binds the approved ticket.
- [`local_catalog_remote_off_disabled_host_create_reuse_unshare_and_restore_same_generation`](../../crates/festerm-host-setup/src/local_profiles.rs) — Retains the same generation across remote-off and restore.

Caveats:
- Settings must be re-confirmed after drift before runtime continues.
- Local start checks refuse stale or unapproved authority instead of silently reusing state.
- Filesystem policy remains gated on explicit provider-authorized remote access.

## Session discovery

Use for: When choosing the exact host endpoint and live inventory to attach to.

- [`NativeSession`](../../app/festerm/src/discovery.rs) — Retains each session's exact runtime root and hosted-source identity.
- [`Discovery`](../../app/festerm/src/discovery.rs) — Coalesces polling and publishes only real inventory changes.

Evidence:
- [`native_inventory_keeps_same_name_sessions_in_their_exact_roots`](../../app/festerm/src/discovery.rs) — Preserves exact runtime roots and hosted labels for same-name sessions.
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — Publishes visible changes and keeps polling alive without stale replay.

Caveats:
- Selection must match the exact host label and current binding.
- Discovery emits real changes, not stale snapshots.
- Hosted-runtime roots are intentionally split from the default native root.

## HOST protocol

Use for: When a client authenticates a HOST and opens a terminal or file channel.

- [`Hello`](../../crates/festerm-tunnel-bridge/src/protocol.rs) — Negotiates files, takeover, and the negotiated snapshot schema.
- [`Description`](../../crates/festerm-tunnel-bridge/src/protocol.rs) — Advertises attachment state, takeover policy, and reclaim semantics.

Evidence:
- [`docs/adr/0084-host-based-dev-tunnels.md`](../../docs/adr/0084-host-based-dev-tunnels.md) — Separates host identity, session identity, and generation from transport trust.
- [`docs/host-protocol.md`](../../docs/host-protocol.md) — Defines guarded admission and reclaim semantics for HOST attachments.

Caveats:
- A control proof never authorizes a sibling terminal or file channel.
- Binding must match the approved host, account, endpoint, and key fingerprint.
- Takeover and reclaim semantics are gated by explicit host consent.

## Host runtime

Use for: When a terminal session must be created, adopted, and kept within the approved host boundary.

- [`ApprovedContext`](../../crates/festerm-tunnel-bridge/src/host_client.rs) — Validates protected approval and binding before any network access.
- [`HostSession`](../../crates/festerm-tunnel-bridge/src/host_client/session.rs) — Tracks activation, lifecycle, and bounded attachment events.
- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Enforces a rooted namespace and rejects traversal or symlink escape.

Evidence:
- [`selected_host_session_presents_only_after_frontend_adoption_and_confirmed_activation`](../../crates/festerm-tunnel-bridge/src/host_client/session_tests.rs) — The session appears only after adoption and confirmed activation.
- [`selected_host_session_active_app_lock_closes_transport_without_detach_or_replay`](../../crates/festerm-tunnel-bridge/src/host_client/session_tests.rs) — App lock closes transport without fabricated detach or input replay.
- [`rooted_files_refuse_symlink_escape`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Rejects traversal and symlink escape in the rooted namespace.

Caveats:
- Binding mismatch rejects changed host, account, endpoint, or key.
- Uncertain outcomes are not treated as absence or replaced by a new shell.

## PowerShell access

Use for: When using enterprise PowerShell over a trusted SSH subsystem.

- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — Connects a real PowerShell session over an explicit SSH subsystem and PSRP transport.
- [`PowerShellOptions`](../../crates/festerm-powershell/src/lib.rs) — Sets timeouts and runspace policy for structured command execution.

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Round-trips PSRP over an explicit SSH subsystem instead of a PTY.

Caveats:
- This path explicitly requires the opt-in fixture and a real PowerShell binary.
