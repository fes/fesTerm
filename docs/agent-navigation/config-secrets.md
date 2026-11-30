<!-- agent-navigation: {"domain": "config-secrets", "generator": "2", "model": "mai-code-1.1-flash", "sources": "479284c9dffbe1f761dd9e18cd44b8791d3bab1b1bf49eb8f0a45a2e2ccba8f4"} -->
# Configuration, workspace, and secrets

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns user-scoped configuration persistence, secret-free metadata validation, opaque native secret IDs, and current-user-only file publication in fesTerm.

Canonical docs: [docs/configuration.md](../../docs/configuration.md), [docs/adr/0008-versioned-toml-configuration.md](../../docs/adr/0008-versioned-toml-configuration.md), [docs/adr/0016-native-secret-store-boundary.md](../../docs/adr/0016-native-secret-store-boundary.md)

## Config startup

Use for: Startup needs the selected config path and save gate for automatic writes.

- [`select_configuration_source`](../../app/festerm/src/configuration_startup.rs) — resolves override first, otherwise picks the native config file
- [`ConfigurationReloader`](../../app/festerm/src/configuration_startup.rs) — keeps the selected path, save gate, and native-directory state
- [`ConfigurationStartupStatus`](../../app/festerm/src/configuration_startup.rs) — turns save outcomes into content-free startup diagnostics

Evidence:
- [`unicode_override_takes_precedence_over_native_location`](../../app/festerm/src/configuration_startup.rs) — proves override wins over native config discovery
- [`explicit_workspace_save_creates_only_the_missing_native_directory_and_loads`](../../app/festerm/src/configuration_startup.rs) — proves native config dirs are created lazily and reloaded cleanly

Caveats:
- Selected path and config content are intentionally hidden behind the reloader.
- Unknown or busy saves latch the gate until reconciliation or restart.
- Only the native directory is created automatically; overrides do not create directories.

## Config metadata

Use for: Workspace and profile metadata must validate without serializing secrets.

- [`Configuration`](../../crates/festerm-config/src/lib.rs) — versioned TOML document for profiles, workspace, and settings
- [`WorkspaceConfiguration`](../../crates/festerm-config/src/workspace.rs) — validates tab/window metadata without session or credential state
- [`CredentialReference`](../../crates/festerm-config/src/profiles.rs) — opaque native secret ID kept in profile metadata only

Evidence:
- [`workspace_replacement_preserves_profiles_and_validates_references`](../../crates/festerm-config/src/lib.rs) — proves workspace saves keep profiles and reject broken references

Caveats:
- Workspace metadata is valid only when settings and profile references are coherent.
- TOML stores opaque IDs only; it never carries secret bytes or key material.
- A profile can be metadata-valid without proving a live secret exists in storage.

## Secret boundary

Use for: A secret is created, updated, or retrieved through the native store instead of config.

- [`SecretReference`](../../crates/festerm-secret-store/src/lib.rs) — random UUIDv4 ID persisted outside the config document
- [`SecretStore`](../../crates/festerm-secret-store/src/lib.rs) — platform-native contract for put/get/update/delete behind opaque refs

Evidence:
- [`references_are_random_canonical_uuid_v4_values`](../../crates/festerm-secret-store/src/lib.rs) — proves generated references are canonical UUIDv4 IDs
- [`reserved_secret_creation_never_replaces_existing_authority`](../../crates/festerm-secret-store/src/lib.rs) — proves create_reserved cannot overwrite an existing reserved secret

Caveats:
- Unsupported backends fail instead of silently falling back to another store.
- Secret bytes are zeroized in memory and not serialized into config files.
- Config and metadata are weak evidence of secret existence; the store owns actuality.

## File security

Use for: A private directory or file must be created and published only with current-user ACLs.

- [`make_private_directory`](../../crates/festerm-unix-security/src/lib.rs) — removes inherited ACLs and enforces a user-private directory
- [`create_current_user_only_file`](../../crates/festerm-windows-security/src/lib.rs) — creates a current-user-only DACL before the file is published

Evidence:
- [`private_directory_clears_inherited_access`](../../crates/festerm-unix-security/src/lib.rs) — proves inherited ACL entries are stripped before a directory is considered private
- [`private_creation_and_conditional_publication_keep_the_current_user_only_dacl`](../../crates/festerm-windows-security/src/lib.rs) — proves create-and-publish preserves the current-user-only DACL

Caveats:
- These helpers protect publication and ownership, not transport, trust, or network authority.
- The secure boundary is orthogonal to config schema and secret-store contracts.
- A valid private file does not by itself mean the caller is authorized to use it.
