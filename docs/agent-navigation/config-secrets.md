<!-- agent-navigation: {"domain": "config-secrets", "generator": "2", "model": "mai-code-1.1-flash", "sources": "e2ee1960d499dbb11d5a7b14364557c5457fbc44d5ebcfc67472364a8c45ec1e"} -->
# Configuration, workspace, and secrets

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Configuration startup, metadata-only workspace/profile validation, opaque secret references, and user-private file publication in fesTerm.

Canonical docs: [docs/configuration.md](../../docs/configuration.md), [docs/adr/0008-versioned-toml-configuration.md](../../docs/adr/0008-versioned-toml-configuration.md), [docs/adr/0016-native-secret-store-boundary.md](../../docs/adr/0016-native-secret-store-boundary.md)

## Config startup

Use for: Startup must choose an override or native config path and gate saves while files are being written.

- [`select_configuration_source`](../../app/festerm/src/configuration_startup.rs) — chooses explicit override first and otherwise picks the native config file
- [`ConfigurationReloader`](../../app/festerm/src/configuration_startup.rs) — holds the selected path, save gate, and native-directory state for reloads

Evidence:
- [`unicode_override_takes_precedence_over_native_location`](../../app/festerm/src/configuration_startup.rs) — proves override wins over native config discovery
- [`explicit_workspace_save_creates_only_the_missing_native_directory_and_loads`](../../app/festerm/src/configuration_startup.rs) — proves native config directories are created lazily and round-trip cleanly

Caveats:
- Selected path and contents stay private to the reloader.
- Unknown or busy writes latch the save gate until reconciliation or restart.

## Config metadata

Use for: Persisted workspace and profile metadata must validate without serializing secrets.

- [`Configuration`](../../crates/festerm-config/src/lib.rs) — versioned TOML document that validates profiles, workspace, and settings
- [`WorkspaceConfiguration`](../../crates/festerm-config/src/workspace.rs) — validates tab layout, focus, and profile references without session state
- [`CredentialReference`](../../crates/festerm-config/src/profiles.rs) — opaque secret ID stored in profile metadata only

Evidence:
- [`workspace_replacement_preserves_profiles_and_validates_references`](../../crates/festerm-config/src/lib.rs) — workspace saves preserve profiles and reject broken references

Caveats:
- Workspace metadata is only valid when workspace-enabled settings and profile references are coherent.
- Config files store IDs only; they never persist secret bytes or key material.

## Secret boundary

Use for: Secrets are created, updated, or retrieved through the native store instead of the config document.

- [`SecretReference`](../../crates/festerm-secret-store/src/lib.rs) — random UUIDv4 identifier for a secret kept outside config
- [`SecretStore`](../../crates/festerm-secret-store/src/lib.rs) — native contract for put/get/update/delete behind opaque references

Evidence:
- [`references_are_random_canonical_uuid_v4_values`](../../crates/festerm-secret-store/src/lib.rs) — proves generated references are canonical UUIDv4 IDs
- [`reserved_secret_creation_never_replaces_existing_authority`](../../crates/festerm-secret-store/src/lib.rs) — proves create_reserved cannot overwrite an existing reserved secret

Caveats:
- Unsupported backends fail instead of silently falling back.
- Secret bytes are zeroized in memory and config never serializes them.

## File security

Use for: Private directories or files must be created and publication gated by current-user-only ACLs.

- [`make_private_directory`](../../crates/festerm-unix-security/src/lib.rs) — removes inherited ACLs and enforces 0700 for Unix directories
- [`create_current_user_only_file`](../../crates/festerm-windows-security/src/lib.rs) — creates a current-user-only DACL and verifies the exact handle before return

Evidence:
- [`private_directory_clears_inherited_access`](../../crates/festerm-unix-security/src/lib.rs) — proves inherited ACL entries are stripped before a directory is treated as private
- [`private_creation_and_conditional_publication_keep_the_current_user_only_dacl`](../../crates/festerm-windows-security/src/lib.rs) — demonstrates current-user-only DACL preservation during private create and publish

Caveats:
- These helpers protect publication and ownership, not transport or connection authority.
- The secure boundary is separate from config schema and secret-store contract.
