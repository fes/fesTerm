<!-- agent-navigation: {"domain": "config-secrets", "generator": "2", "model": "mai-code-1.1-flash", "sources": "15038494f2acaf35fbc8c035559e78f74e8bc2562e9e2bbc2890a290a95d04e5"} -->
# Configuration, workspace, and secrets

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns versioned configuration and workspace metadata plus opaque credential references, while native secret storage and platform file-security helpers protect the secret boundary and private publication.

Canonical docs: [docs/configuration.md](../../docs/configuration.md), [docs/adr/0008-versioned-toml-configuration.md](../../docs/adr/0008-versioned-toml-configuration.md), [docs/adr/0016-native-secret-store-boundary.md](../../docs/adr/0016-native-secret-store-boundary.md)

## Config startup

Use for: When startup must choose an override or native config file and gate automatic save/reload state.

- [`select_configuration_source`](../../app/festerm/src/configuration_startup.rs) — Chooses override precedence before the native config path.
- [`ConfigurationReloader`](../../app/festerm/src/configuration_startup.rs) — Tracks selected source, save gate, and unknown-save latching.

Evidence:
- [`unicode_override_takes_precedence_over_native_location`](../../app/festerm/src/configuration_startup.rs) — Proves override wins and native path is only fallback.

Caveats:
- Diagnostics intentionally hide the selected path and file contents.
- Unknown or busy writes latch the save gate until restart.

## Config metadata

Use for: When validating persisted workspace/profile metadata and opaque credential references.

- [`Configuration`](../../crates/festerm-config/src/lib.rs) — Versioned TOML schema for profiles, workspace, and settings.
- [`WorkspaceConfiguration`](../../crates/festerm-config/src/workspace.rs) — Validates tab/window layout and profile references without session state.
- [`CredentialReference`](../../crates/festerm-config/src/profiles.rs) — Stores only an opaque SecretReference ID in profile metadata.
- [`SecretStore`](../../crates/festerm-secret-store/src/lib.rs) — Native secret contract for bytes behind opaque references.

Evidence:
- [`workspace_replacement_preserves_profiles_and_validates_references`](../../crates/festerm-config/src/lib.rs) — Checks workspace/profile references and replacement validity.
- [`atomically_saves_and_loads_an_opaque_credential_reference`](../../crates/festerm-config/src/lib.rs) — Confirms config files keep only opaque IDs and round-trip exactly.

Caveats:
- Workspace metadata is only valid when workspace_enabled is true and the document is non-empty.
- Config files store IDs only; never secret bytes, plain values, or key material.

## File security

Use for: When creating private directories/files and verifying the parent chain for controlled publication.

- [`make_private_directory`](../../crates/festerm-unix-security/src/lib.rs) — Removes inherited ACLs and enforces mode 0700 on Unix directories.
- [`create_current_user_only_file`](../../crates/festerm-windows-security/src/lib.rs) — Creates a file with a current-user-only DACL and verifies the exact handle.

Evidence:
- [`private_directory_clears_inherited_access`](../../crates/festerm-unix-security/src/lib.rs) — Proves inherited ACLs are scrubbed before the directory is treated as private.

Caveats:
- These helpers protect publication and ownership, not transport or connection authority.
- The platform-secure boundary is separate from the config schema and secret-store contract.
