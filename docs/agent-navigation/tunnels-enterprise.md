<!-- agent-navigation: {"domain": "tunnels-enterprise", "generator": "2", "model": "mai-code-1.1-flash", "sources": "f7ca1ac14b8327a71f581db12bea3aa5a91852cd2f854b8fd51ff90874791598"} -->
# Dev tunnels, enterprise, and PowerShell

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns host-local consent, exact tunnel discovery, rooted file transfer policy, and SSH-backed PowerShell trust boundaries for hosted dev tunnels and enterprise profiles.

Canonical docs: [docs/dev-tunnels-experiment.md](../../docs/dev-tunnels-experiment.md), [docs/dev-tunnel-files-protocol.md](../../docs/dev-tunnel-files-protocol.md), [docs/remote-observation-protocol.md](../../docs/remote-observation-protocol.md), [docs/powershell-enterprise.md](../../docs/powershell-enterprise.md), [docs/host-release-artifacts.md](../../docs/host-release-artifacts.md), [docs/adr/0084-host-based-dev-tunnels.md](../../docs/adr/0084-host-based-dev-tunnels.md)

## Host consent

Use for: Which host settings and policy are approved before remote access or file roots are enabled?

- [`Settings`](../../crates/festerm-host-setup/src/lifecycle.rs) — approved desktop settings and file-root policy before enable
- [`CurrentHostPolicySource`](../../crates/festerm-host-setup/src/ordinary.rs) — provider-authenticated ordinary policy and readiness refresh

Evidence:
- [`host_enable_requires_exact_foreground_settings_and_binds_the_ticket`](../../crates/festerm-host-setup/src/lifecycle.rs) — rejects stale snapshots and binds the exact approved ticket
- [`readiness_diagnostic_is_bounded_per_static_reason_without_tick_noise`](../../crates/festerm-host-setup/src/ordinary.rs) — coalesces repeated readiness warnings to one event

Caveats:
- Settings must be re-confirmed after drift before runtime continues.
- Ordinary access requires verified provider ownership, not just identity.

## Discovery binding

Use for: Which exact host endpoint and live inventory is selected for a hosted session?

- [`Inventory`](../../app/festerm/src/discovery.rs) — polls native, tmux, screen, and hosted runtime session inventory
- [`Discovery`](../../app/festerm/src/discovery.rs) — coalesces refresh work and emits real inventory change events

Evidence:
- [`changed_inventory_is_published_and_periodic_discovery_continues`](../../app/festerm/src/discovery.rs) — publishes real inventory changes and keeps polling alive
- [`native_inventory_keeps_same_name_sessions_in_their_exact_roots`](../../app/festerm/src/discovery.rs) — keeps sessions tied to their exact runtime roots

Caveats:
- Selection must match the exact host label and current binding.
- Discovery only publishes real changes, not stale snapshots.

## Rooted files

Use for: Which file roots are allowed, and how are escapes and writes blocked?

- [`Policy`](../../crates/festerm-tunnel-bridge/src/file_protocol.rs) — validated root and allowed-file policy for rooted transfer sessions
- [`Filesystem`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — opens only rooted directories and blocks escaping writes

Evidence:
- [`rooted_files_refuse_symlink_escape`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — rejects symlink escape attempts in the rooted namespace
- [`rooted_files_refuse_windows_junction_escape`](../../crates/festerm-tunnel-bridge/src/filesystem.rs) — rejects Windows junction escape attempts

Caveats:
- Allowed roots never follow reparse links outside the configured union.
- Mutation checks compare exact held directories, not path strings.

## PowerShell SSH

Use for: How does enterprise PowerShell run over explicit SSH trust and PSRP?

- [`PowerShellSshSession`](../../crates/festerm-powershell/src/lib.rs) — runs native PowerShell over an explicit SSH subsystem PSRP stream
- [`PowerShellCommand`](../../crates/festerm-powershell/src/lib.rs) — executes one script through the authenticated PSRP stream

Evidence:
- [`opt_in_real_pwsh_ssh_subsystem_runs_structured_psrp`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — validates a round-trip PSRP session over an explicit SSH subsystem
- [`assert_host_call_rejection_is_bounded_and_session_survives`](../../crates/festerm-powershell/tests/psrp_ssh_pwsh.rs) — proves rejected host calls stay bounded without invalidating the session

Caveats:
- SSH uses explicit host-key trust and no PTY or shell fallback.
- Structured PSRP only runs over the authenticated stream.

## Host catalogs

Use for: How are exact local profile catalogs and host registration kept consistent with consent?

- [`Request`](../../crates/festerm-host-setup/src/local_profiles.rs) — exact saved profile selection and local start gate
- [`CatalogRegistration`](../../crates/festerm-host-setup/src/catalog_registration.rs) — catalog metadata mutation under the lifecycle lease

Evidence:
- [`local_catalog_remote_off_disabled_host_create_reuse_unshare_and_restore_same_generation`](../../crates/festerm-host-setup/src/local_profiles.rs) — proves local catalog generation is exact and survives remote-off state transitions
- [`catalog_registration_known_save_survives_cancel_and_catalog_cas_failure`](../../crates/festerm-host-setup/src/catalog_registration.rs) — retains the exact saved catalog fact through cancel and CAS uncertainty

Caveats:
- Catalog writes must preserve the lifecycle epoch and exact prior snapshot.
- Local start checks refuse stale or unknown authority rather than silently reusing state.
