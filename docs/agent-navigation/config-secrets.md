<!-- agent-navigation: {"domain": "config-secrets", "generator": "2", "model": "mai-code-1.1-flash", "sources": "a912bb0a3dbf33afe0d039f7f57886129230528da3cf79183707a2981d9c483b"} -->
# Configuration, workspace, and secrets

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Versioned configuration and workspace metadata live in config files with opaque secret IDs, while native secret stores and platform-private file helpers enforce the actual secret and publication boundary.

Canonical docs: [docs/configuration.md](../../docs/configuration.md), [docs/adr/0008-versioned-toml-configuration.md](../../docs/adr/0008-versioned-toml-configuration.md), [docs/adr/0016-native-secret-store-boundary.md](../../docs/adr/0016-native-secret-store-boundary.md)

## Config startup

Use for: Startup must choose an override or native config file and gate automatic save/reload state.

- [`select_configuration_source`](../../app/festerm/src/configuration_startup.rs) — Override wins; native config is the fallback source.
- [`ConfigurationReloader`](../../app/festerm/src/configuration_startup.rs) — Retains the selected path, save gate, and private native-directory handling.

Evidence:
- [`unicode_override_takes_precedence_over_native_location`](../../app/festerm/src/configuration_startup.rs) — Proves explicit override precedence and native fallback.

Caveats:
- Selected path and contents stay private to the reloader.
- Unknown or busy writes latch the save gate until restart.

## Config metadata

Use for: Validating persisted workspace/profile metadata and opaque credential references.

- [`Configuration`](../../crates/festerm-config/src/lib.rs) — Versioned TOML schema for profiles, workspace, and settings.
- [`WorkspaceConfiguration`](../../crates/festerm-config/src/workspace.rs) — Validates tab/window layout and profile references without runtime session state.

Evidence:
- [`workspace_replacement_preserves_profiles_and_validates_references`](../../crates/festerm-config/src/lib.rs) — Checks workspace/profile references and replacement validity.

Caveats:
- Workspace metadata is only valid when workspace_enabled is true and the document is non-empty.
- Config files store IDs only; they never persist secret bytes or key material.

## Secret boundary

Use for: Secrets are created, updated, and retrieved through native storage without exposing bytes in config.

- [`CredentialReference`](../../crates/festerm-config/src/profiles.rs) — Opaque secret ID stored in profile metadata only.
- [`SecretStore`](../../crates/festerm-secret-store/src/lib.rs) — Native contract for put/get/update/delete behind opaque references.

Evidence:
- [`references_are_random_canonical_uuid_v4_values`](../../crates/festerm-secret-store/src/lib.rs) — Proves the stored IDs are random UUIDv4 references.

Caveats:
- Unsupported backends fail instead of silently falling back.
- Secret bytes are zeroized in memory; config never serializes them.

## File security

Use for: Creating private directories and files and verifying the parent chain before publication.

- [`make_private_directory`](../../crates/festerm-unix-security/src/lib.rs) — Removes inherited ACLs and enforces mode 0700 for Unix directories.
- [`create_current_user_only_file`](../../crates/festerm-windows-security/src/lib.rs) — Creates a current-user-only DACL and verifies the exact handle before return.

Evidence:
- [`private_directory_clears_inherited_access`](../../crates/festerm-unix-security/src/lib.rs) — Proves inherited ACLs are scrubbed before the directory is treated as private.

Caveats:
- These helpers protect publication and ownership, not transport or connection authority.
- The secure boundary is separate from config schema and secret-store contract.
