//! Read-only orphan-catalog diagnostics, never a recovery authorization.
use super::*;

/// Content-free observation of one daemon namespace. Even `ProfileMetadataOnly`
/// proves neither Desktop origin, lifecycle identity nor absence of processes.
/// It must never be used as a token to initialize/adopt an existing host root.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogMetadataObservation {
    Missing,
    Incomplete,
    UnknownArtifacts,
    SessionHistory,
    ProfileMetadataOnly { profile_count: usize },
}

impl SessionControl {
    /// Inspect existing private metadata under a nonblocking existing journal
    /// lock. No directories, locks or anchors are created; no saves,
    /// reconciliation or IPC occur. Malformed/unsafe state returns a finite error.
    /// This observes only `self.root` (the daemon directory), not its parent
    /// lifecycle or native vault. A later recovery needs separate fresh proof.
    pub fn observe_catalog_metadata(&self) -> Result<CatalogMetadataObservation, ControlError> {
        let directory = match storage::runtime_directory(&self.root, false) {
            Ok(directory) => directory,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(CatalogMetadataObservation::Missing);
            }
            Err(error) => return Err(storage_error(error)),
        };
        // Reject unknown entries before parsing; in particular, never interpret
        // a binding anchor, native registry or generation lease as empty state.
        if !metadata_entries_only(&self.root)? {
            return Ok(CatalogMetadataObservation::UnknownArtifacts);
        }
        let Some(tx) = self.transaction_with_initialization(false)? else {
            return Ok(CatalogMetadataObservation::Incomplete);
        };
        // Directory enumeration uses the path, while journal reads use pinned
        // handles. Refuse a replaced directory and recheck entries under lock.
        if !same_directory(&directory, &tx.directory)? || !metadata_entries_only(&self.root)? {
            return Err(ControlError::Stale);
        }
        let selected = storage::runtime_directory(&self.root, false).map_err(storage_error)?;
        if !same_directory(&tx.directory, &selected)? {
            return Err(ControlError::Stale);
        }
        if !tx.state.sessions.is_empty()
            || !tx.state.operations.is_empty()
            || tx.state.last_generation != 0
        {
            return Ok(CatalogMetadataObservation::SessionHistory);
        }
        // A legacy/missing namespace or a previously advanced issuer cannot be
        // described as a never-used profile-only catalog.
        if !profile_metadata_only(&tx.state) {
            return Ok(CatalogMetadataObservation::Incomplete);
        }
        Ok(CatalogMetadataObservation::ProfileMetadataOnly {
            profile_count: tx.state.profiles.len(),
        })
    }
}

pub(super) fn profile_metadata_only(state: &State) -> bool {
    state.sessions.is_empty()
        && state.operations.is_empty()
        && state.last_generation == 0
        && state.namespace.is_some()
        && state.issuance_epoch.get() == 1
}

pub(super) fn metadata_entries_only(root: &Path) -> Result<bool, ControlError> {
    // At most two expected entries; stop at the first unexpected entry rather
    // than enumerating or collecting arbitrary names.
    for entry in std::fs::read_dir(root).map_err(storage_error)? {
        let entry = entry.map_err(storage_error)?;
        if !matches!(
            entry.file_name().to_str(),
            Some("host-sessions.json" | "host-sessions.lock")
        ) || !entry.file_type().map_err(storage_error)?.is_file()
        {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn same_directory(left: &File, right: &File) -> Result<bool, ControlError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let left = left.metadata().map_err(storage_error)?;
        let right = right.metadata().map_err(storage_error)?;
        Ok((left.dev(), left.ino()) == (right.dev(), right.ino()))
    }
    #[cfg(windows)]
    {
        festerm_windows_security::same_file_identity(left, right).map_err(storage_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(state: &State) -> (storage::PrivateTestDirectory, SessionControl) {
        let root = storage::private_test_directory();
        let directory = storage::runtime_directory(root.path(), false).unwrap();
        storage::write_new_runtime(&directory, Path::new("host-sessions.lock"), b"").unwrap();
        storage::write_new_runtime(
            &directory,
            Path::new(STATE_FILE),
            &serde_json::to_vec(state).unwrap(),
        )
        .unwrap();
        let control = SessionControl::retained_namespace(root.path()).unwrap();
        (root, control)
    }

    fn snapshot(
        root: &Path,
    ) -> BTreeMap<std::ffi::OsString, (Vec<u8>, Option<std::time::SystemTime>)> {
        std::fs::read_dir(root)
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let bytes = if entry.file_type().unwrap().is_file() {
                    std::fs::read(entry.path()).unwrap()
                } else {
                    Vec::new()
                };
                (
                    entry.file_name(),
                    (bytes, entry.metadata().unwrap().modified().ok()),
                )
            })
            .collect()
    }

    fn unchanged(
        control: &SessionControl,
        expected: Result<CatalogMetadataObservation, ControlError>,
    ) {
        let before = snapshot(&control.root);
        assert_eq!(control.observe_catalog_metadata(), expected);
        assert_eq!(
            snapshot(&control.root),
            before,
            "probe must preserve every fixture entry and byte"
        );
    }

    #[test]
    fn orphan_catalog_probe_reports_profiles_without_authority_or_writes() {
        let mut state = State::default();
        state.profiles.insert(
            LogicalSessionId::new(),
            ProfileRecord {
                consent: OperationId::new().to_string(),
                revision: Epoch::new(1).unwrap(),
                name: "controlled".into(),
                recipe: Recipe::default(),
                enabled: true,
            },
        );
        let (_root, control) = fixture(&state);
        unchanged(
            &control,
            Ok(CatalogMetadataObservation::ProfileMetadataOnly { profile_count: 1 }),
        );
        assert!(!control.root.join("host-binding-namespace.json").exists());
    }

    #[test]
    fn orphan_catalog_probe_never_initializes_missing_or_incomplete_state() {
        let root = storage::private_test_directory();
        let missing = root.path().join("missing");
        let control = SessionControl::retained_namespace(&missing).unwrap();
        assert_eq!(
            control.observe_catalog_metadata(),
            Ok(CatalogMetadataObservation::Missing)
        );
        assert!(!missing.exists());
        let control = SessionControl::retained_namespace(root.path()).unwrap();
        unchanged(&control, Ok(CatalogMetadataObservation::Incomplete));
        let directory = storage::runtime_directory(root.path(), false).unwrap();
        storage::write_new_runtime(
            &directory,
            Path::new(STATE_FILE),
            &serde_json::to_vec(&State::default()).unwrap(),
        )
        .unwrap();
        unchanged(&control, Err(ControlError::Storage));
        assert!(!root.path().join("host-sessions.lock").exists());
    }

    #[test]
    fn orphan_catalog_probe_refuses_unknown_binding_and_native_artifacts() {
        for name in [
            "host-binding-namespace.json",
            "registry.json",
            "host-daemon-1.json",
            "unknown",
        ] {
            let (root, control) = fixture(&State::default());
            let directory = storage::runtime_directory(root.path(), false).unwrap();
            storage::write_new_runtime(&directory, Path::new(name), b"retained").unwrap();
            unchanged(&control, Ok(CatalogMetadataObservation::UnknownArtifacts));
        }
        let (root, control) = fixture(&State::default());
        std::fs::create_dir(root.path().join("unknown-directory")).unwrap();
        unchanged(&control, Ok(CatalogMetadataObservation::UnknownArtifacts));
    }

    #[test]
    fn orphan_catalog_probe_refuses_session_and_operation_history_without_reconciliation() {
        for phase in [
            Phase::Launching,
            Phase::Running,
            Phase::Absent,
            Phase::Ending,
        ] {
            let mut state = State::default();
            let logical = LogicalSessionId::new();
            let owner = PrincipalId::new();
            let generation = GenerationId::new(1).unwrap();
            state.sessions.insert(
                logical.clone(),
                Record {
                    owner: owner.clone(),
                    logical: logical.clone(),
                    display_name: "controlled".into(),
                    recipe: Recipe::default(),
                    effective_recipe: Recipe::default(),
                    lifetime: Lifetime::Persistent {},
                    epoch: Epoch::new(1).unwrap(),
                    revoked: false,
                    name: native_slot(0),
                    launch: OperationId::new(),
                    generation,
                    fingerprint: "0".repeat(64),
                    phase,
                    identity: Some(Identity {
                        pid: 1,
                        endpoint: "never-contacted".into(),
                    }),
                    artifacts_retired: false,
                    binding: None,
                    profile_revision: None,
                    profile_enabled: true,
                },
            );
            state.last_generation = 1;
            state.operations.insert(
                OperationId::new(),
                Operation {
                    owner,
                    logical,
                    intent: "0".repeat(64),
                    generation,
                    created: true,
                    recreated: false,
                },
            );
            let (_root, control) = fixture(&state);
            unchanged(&control, Ok(CatalogMetadataObservation::SessionHistory));
        }
        let state = State {
            last_generation: 1,
            ..State::default()
        };
        let (_root, control) = fixture(&state);
        unchanged(&control, Ok(CatalogMetadataObservation::SessionHistory));
        let mut state = State::default();
        state.operations.insert(
            OperationId::new(),
            Operation {
                owner: PrincipalId::new(),
                logical: LogicalSessionId::new(),
                intent: "0".repeat(64),
                generation: GenerationId::new(1).unwrap(),
                created: true,
                recreated: false,
            },
        );
        let (_root, control) = fixture(&state);
        unchanged(&control, Err(ControlError::Storage));
    }

    #[test]
    fn orphan_catalog_probe_refuses_corrupt_journal_and_advanced_or_missing_namespace() {
        let (root, control) = fixture(&State::default());
        let directory = storage::runtime_directory(root.path(), false).unwrap();
        storage::replace_runtime(&directory, Path::new(STATE_FILE), b"corrupt").unwrap();
        unchanged(&control, Err(ControlError::Storage));
        for missing_namespace in [false, true] {
            let mut state = State::default();
            if missing_namespace {
                state.namespace = None;
            } else {
                state.issuance_epoch = Epoch::new(2).unwrap();
            }
            let (_root, control) = fixture(&state);
            unchanged(&control, Ok(CatalogMetadataObservation::Incomplete));
        }
    }

    #[test]
    fn orphan_catalog_probe_busy_keeps_existing_journal_and_lock() {
        let (_root, control) = fixture(&State::default());
        let before = snapshot(&control.root);
        let tx = control
            .transaction_with_initialization(false)
            .unwrap()
            .unwrap();
        assert_eq!(control.observe_catalog_metadata(), Err(ControlError::Busy));
        drop(tx);
        assert_eq!(snapshot(&control.root), before);
        unchanged(
            &control,
            Ok(CatalogMetadataObservation::ProfileMetadataOnly { profile_count: 0 }),
        );
    }

    #[cfg(unix)]
    #[test]
    fn orphan_catalog_probe_refuses_symlink_and_unsafe_directory_without_repairs() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let (root, control) = fixture(&State::default());
        symlink(
            root.path().join(STATE_FILE),
            root.path().join("unknown-link"),
        )
        .unwrap();
        unchanged(&control, Ok(CatalogMetadataObservation::UnknownArtifacts));
        let (root, control) = fixture(&State::default());
        std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        unchanged(&control, Err(ControlError::Storage));
        assert_eq!(
            std::fs::metadata(root.path()).unwrap().permissions().mode() & 0o777,
            0o755
        );
    }
}
