<!-- agent-navigation: {"domain": "config-secrets", "generator": "2", "model": "mai-code-1.1-flash", "sources": "2d8bf701ad633d40f759c825b0a385f14770207368ab8ae94eb3f491770b82ad"} -->
# Configuration, workspace, and secrets

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

User-scoped config metadata, native secret references, and current-user-only file publication are kept separate from actual secret values and OS-owned private files.

Canonical docs: [docs/configuration.md](../../docs/configuration.md), [docs/adr/0008-versioned-toml-configuration.md](../../docs/adr/0008-versioned-toml-configuration.md), [docs/adr/0016-native-secret-store-boundary.md](../../docs/adr/0016-native-secret-store-boundary.md)

## Config startup

Use for: Which config path is chosen and how do startup saves guard failures?

- [`select_configuration_source`](../../app/festerm/src/configuration_startup.rs) — chooses override first, otherwise native config path
- [`ConfigurationReloader`](../../app/festerm/src/configuration_startup.rs) — retains selected path, save gate, and native directory
- [`ConfigurationStartupStatus`](../../app/festerm/src/configuration_startup.rs) — exposes content-free save outcomes and reload diagnostics

Evidence:
- [`unicode_override_takes_precedence_over_native_location`](../../app/festerm/src/configuration_startup.rs) — override wins over native config discovery
- [`explicit_workspace_save_creates_only_the_missing_native_directory_and_loads`](../../app/festerm/src/configuration_startup.rs) — native config dir is created lazily and reloaded as expected

Caveats:
- Selected path and TOML content stay behind the reloader.
- Unknown or busy saves latch the save gate until reconciliation or restart.
- Only the native directory is auto-created; overrides do not create directories.

## Config metadata

Use for: How do workspace and profile metadata validate without serializing secrets?

- [`Configuration`](../../crates/festerm-config/src/lib.rs) — versioned TOML document for profiles, workspace, and settings
- [`WorkspaceConfiguration`](../../crates/festerm-config/src/workspace.rs) — validates tab and window metadata without session or credential state
- [`CredentialReference`](../../crates/festerm-config/src/profiles.rs) — opaque native secret ID kept in profile metadata only

Evidence:
- [`workspace_replacement_preserves_profiles_and_validates_references`](../../crates/festerm-config/src/lib.rs) — workspace saves keep profiles and reject broken references

Caveats:
- Workspace metadata is valid only when settings and profile references are coherent.
- TOML stores opaque IDs only; it never carries secret bytes or key material.
- A profile can be metadata-valid without proving a live secret exists in storage.

## Secret boundary

Use for: Where are secrets created and referenced beyond config?

- [`SecretReference`](../../crates/festerm-secret-store/src/lib.rs) — random UUIDv4 ID persisted outside the config document
- [`SecretStore`](../../crates/festerm-secret-store/src/lib.rs) — native contract for put/get/update/delete behind opaque refs

Evidence:
- [`references_are_random_canonical_uuid_v4_values`](../../crates/festerm-secret-store/src/lib.rs) — generated references are canonical UUIDv4 IDs
- [`reserved_secret_creation_never_replaces_existing_authority`](../../crates/festerm-secret-store/src/lib.rs) — create_reserved cannot overwrite an existing reserved secret

Caveats:
- Unsupported backends fail instead of silently falling back to another store.
- Secret bytes are zeroized in memory and not serialized into config files.
- Config metadata is weak evidence of secret existence; the store owns actuality.

## File security

Use for: How are user-private files and directories created without inherited ACLs?

- [`make_private_directory`](../../crates/festerm-unix-security/src/lib.rs) — removes inherited ACLs and enforces a user-private directory
- [`create_current_user_only_file`](../../crates/festerm-windows-security/src/lib.rs) — creates a current-user-only DACL before publication

Evidence:
- [`private_directory_clears_inherited_access`](../../crates/festerm-unix-security/src/lib.rs) — inherited ACL entries are stripped before the directory is private
- [`private_creation_and_conditional_publication_keep_the_current_user_only_dacl`](../../crates/festerm-windows-security/src/lib.rs) — create-and-publish preserves the current-user-only DACL

Caveats:
- These helpers protect publication and ownership, not transport or trust boundaries.
- The secure boundary is orthogonal to config schema and secret-store contracts.
- A valid private file does not by itself guarantee the caller is authorized to use it.
