<!-- agent-navigation: {"domain": "config-secrets", "generator": "2", "model": "mai-code-1.1-flash", "sources": "6f2c96e0873d8070455146009c5a0294c1f086c0b23f8c50dd7b755334e0ea45"} -->
# Configuration, workspace, and secrets

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns native config discovery, versioned workspace/profile metadata, opaque secret references, and user-private file creation around configuration and credential persistence.

Canonical docs: [docs/configuration.md](../../docs/configuration.md), [docs/adr/0008-versioned-toml-configuration.md](../../docs/adr/0008-versioned-toml-configuration.md), [docs/adr/0016-native-secret-store-boundary.md](../../docs/adr/0016-native-secret-store-boundary.md)

## Config startup

Use for: Which config path wins when override and native location both exist?

- [`select_configuration_source`](../../app/festerm/src/configuration_startup.rs) — Chooses the effective config path before native discovery.
- [`ConfigurationReloader`](../../app/festerm/src/configuration_startup.rs) — Retains the selected source, save gate, and reload state.

Evidence:
- [`unicode_override_takes_precedence_over_native_location`](../../app/festerm/src/configuration_startup.rs) — Proves override wins over the native configuration location.

Caveats:
- Selected path and TOML content stay private to the reloader.
- Only the native directory is auto-created; overrides do not create parents.

## Config metadata

Use for: How are workspace and profile metadata validated without serializing secrets?

- [`Configuration`](../../crates/festerm-config/src/lib.rs) — Versioned TOML document for profiles, workspace, and reusable settings.
- [`WorkspaceConfiguration`](../../crates/festerm-config/src/workspace.rs) — Restores tab and window metadata without runtime or credential state.

Evidence:
- [`workspace_replacement_preserves_profiles_and_validates_references`](../../crates/festerm-config/src/lib.rs) — Proves workspace saves keep profiles and reject invalid profile references.

Caveats:
- Workspace validation checks tab/profile references and pane structure, not secret presence.
- TOML stores opaque IDs only; it never carries secret bytes or key material.

## Secret boundary

Use for: How are secrets kept outside configuration while references remain serializable?

- [`SecretReference`](../../crates/festerm-secret-store/src/lib.rs) — Opaque UUIDv4 identifier persisted in config metadata only.
- [`SecretStore`](../../crates/festerm-secret-store/src/lib.rs) — Platform-native contract for put/get/update/delete behind opaque refs.

Evidence:
- [`reserved_secret_creation_never_replaces_existing_authority`](../../crates/festerm-secret-store/src/lib.rs) — Proves create_reserved refuses overwriting an existing reserved secret.

Caveats:
- Metadata references are weak evidence of secret existence; the native store owns actuality.
- Unsupported backends must fail rather than silently falling back to another store.

## File security

Use for: How are private config or secret files created without inherited ACLs?

- [`make_private_directory`](../../crates/festerm-unix-security/src/lib.rs) — Strips inherited ACLs and enforces a user-private directory.
- [`create_current_user_only_file`](../../crates/festerm-windows-security/src/lib.rs) — Creates a current-user-only DACL before publication.

Evidence:
- [`private_creation_and_conditional_publication_keep_the_current_user_only_dacl`](../../crates/festerm-windows-security/src/lib.rs) — Proves private file creation and publication preserve the current-user-only DACL.

Caveats:
- These helpers protect publication and ownership, not transport or trust boundaries.
- A valid private file does not by itself guarantee the caller is authorized to use it.
