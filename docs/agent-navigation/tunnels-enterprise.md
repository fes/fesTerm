<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "d8de9b0830e768b756a7ff16d0eb2a8ea7fb46ce18e5b39806e8f385fd29f29e"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns local host consent, hosted-runtime discovery, rooted file access, and the enterprise gates that authorize ordinary and PowerShell remote sessions.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host lifecycle

Use for: When a local host is being enabled or reviewed before it can host sessions

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — Validated host policy for friendly name, startup, and filesystem roots.
- [`SetupBoundary`](../../crates/festerm-host-setup/src/controller.rs) — Explicit setup contract for local admission, sign-in, and native provisioning.

Evidence:
- [`host_desktop_consent_atomically_binds_settings_and_exact_snapshot`](../../crates/festerm-host-setup/src/lifecycle.rs) — Proves desktop consent binds exact reviewed settings and blocks stale replays.

Caveats:
- Changed settings require foreground review before runtime can proceed.
- Admission waits for the real service lease, not drifted consent.
- The journal rejects mismatched in-flight tickets and host reconfiguration.

## Discovery and binding

Use for: When hosted sessions and exact host bindings are discovered without stale UI state

- [`Inventory`](../../app/festerm/src/discovery.rs) — Coalesced native, tmux, screen, and hosted-session discovery without stale UI churn.
- [`HostBinding`](../../crates/festerm-tunnel-client/src/service.rs) — Exact resolved tunnel host identity and public key used for client routing.

Evidence:
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — Proves inventory changes publish promptly and periodic discovery keeps polling.

Caveats:
- Configuration alone never authorizes a host or resource creation.
- Discovery redraws only on actual change, not refresh churn.
- Hosted runtime checks use private storage paths and guard on missing entries.

## Rooted file access

Use for: When file access must stay inside approved roots and surface safe failure notices

- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Explicit rooted file service with validated start directory and approved locations.
- [`FilesEndpoint`](../../crates/festerm-tunnel-bridge/src/files_endpoint.rs) — Bounded SFTP adapter for authenticated browsing, reads, and transfers.

Evidence:
- [`rooted_files_enumerate_stream_and_refuse_escape_and_read_only_writes`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — Proves rooted reads and writes stay inside approved locations and reject traversal.
- [`failed_transfer_cleanup_retains_a_content_free_uncertainty_notice`](../../crates/festerm-tunnel-bridge/src/files_endpoint/first_failure.rs) — Proves cleanup uncertainties stay content-free before surfacing.

Caveats:
- Retained roots never follow reparse links outside the allowed union.
- Mutation checks compare exact held directories, not just path names.
- Transfer failure notices strip private recovery payloads before surfacing to the UI.

## Access and transport

Use for: When ordinary access and PowerShell sessions are bounded to policy and SSH transport

- [`CurrentHostPolicySource`](../../crates/festerm-host-setup/src/ordinary.rs) — Provider-ready ordinary policy source refreshed against the native owner anchor.
- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — SSH subsystem connection with explicit fingerprint and bounded transport.

Evidence:
- [`readiness_diagnostic_is_bounded_per_static_reason_without_tick_noise`](../../crates/festerm-host-setup/src/ordinary.rs) — Proves readiness events are deduplicated per closed reason and not emitted each tick.
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — Proves a real PSRP SSH session round-trips streams and rejects host-call misuse.

Caveats:
- Readiness is deduplicated per reason, not per refresh tick.
- SSH subsystem uses explicit host-key trust and no PTY or shell fallback.
- Ordinary access still requires the native owner policy anchor to stay consistent.
