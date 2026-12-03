//! Explicit profile-metadata recovery; this lease never creates a namespace.
use super::*;
use serde::{Deserialize, Serialize};

/// Stable identity of a verified open private object, not portable authority.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecoveryFileIdentity([u64; 2]);
impl RecoveryFileIdentity {
    pub fn of(file: &File) -> io::Result<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let m = file.metadata()?;
            Ok(Self([m.dev(), m.ino()]))
        }
        #[cfg(windows)]
        {
            let (volume, index) = festerm_windows_security::file_identity(file)?;
            Ok(Self([u64::from(volume), index]))
        }
    }
}

/// Private original bytes remain private even in diagnostics.
#[derive(Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogMetadataRecoveryPlan {
    directory: RecoveryFileIdentity,
    lock: RecoveryFileIdentity,
    original_file: RecoveryFileIdentity,
    original: String,
    original_hash: [u8; 32],
    disabled_hash: [u8; 32],
}
impl fmt::Debug for CatalogMetadataRecoveryPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CatalogMetadataRecoveryPlan { private }")
    }
}
fn hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}
// Recovery cannot canonicalize a last-wins object and thereby discard private
// metadata. This structural pass is local to recovery: it retains only decoded
// keys, not values/State, and uses the existing JSON recursion and byte bounds.
fn unique_recovery_keys(bytes: &[u8]) -> Result<(), ControlError> {
    use serde::de::{Error as _, MapAccess, SeqAccess, Visitor};
    struct Unique;
    impl<'de> Deserialize<'de> for Unique {
        fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> Result<Self, D::Error> {
            struct Keys;
            impl<'de> Visitor<'de> for Keys {
                type Value = Unique;
                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("recovery JSON without duplicate object keys")
                }
                fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Unique, A::Error> {
                    let mut keys = std::collections::BTreeSet::new();
                    while let Some(key) = map.next_key::<String>()? {
                        if !keys.insert(key) {
                            return Err(A::Error::custom("duplicate recovery object key"));
                        }
                        map.next_value::<Unique>()?;
                    }
                    Ok(Unique)
                }
                fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Unique, A::Error> {
                    while seq.next_element::<Unique>()?.is_some() {}
                    Ok(Unique)
                }
                fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Unique, E> {
                    Ok(Unique)
                }
                fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<Unique, E> {
                    Ok(Unique)
                }
                fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<Unique, E> {
                    Ok(Unique)
                }
                fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<Unique, E> {
                    Ok(Unique)
                }
                fn visit_str<E: serde::de::Error>(self, _: &str) -> Result<Unique, E> {
                    Ok(Unique)
                }
                fn visit_unit<E: serde::de::Error>(self) -> Result<Unique, E> {
                    Ok(Unique)
                }
            }
            decoder.deserialize_any(Keys)
        }
    }
    if bytes.len() > STATE_LIMIT {
        return Err(ControlError::Invalid);
    }
    let mut decoder = serde_json::Deserializer::from_slice(bytes);
    Unique::deserialize(&mut decoder).map_err(|_| ControlError::Invalid)?;
    decoder.end().map_err(|_| ControlError::Invalid)
}

fn disabled_bytes(original: &[u8]) -> Result<Vec<u8>, ControlError> {
    if original.len() > STATE_LIMIT {
        return Err(ControlError::Invalid);
    }
    unique_recovery_keys(original)?;
    let mut state: State = serde_json::from_slice(original).map_err(|_| ControlError::Storage)?;
    if !orphan_catalog::profile_metadata_only(&state) {
        return Err(ControlError::Denied);
    }
    for profile in state.profiles.values_mut() {
        if profile.enabled {
            profile.enabled = false;
            profile.revision = profile.revision.next().map_err(|_| ControlError::Storage)?;
        }
    }
    let bytes = serde_json::to_vec(&state).map_err(|_| ControlError::Storage)?;
    if bytes.len() > STATE_LIMIT {
        return Err(ControlError::Invalid);
    }
    Ok(bytes)
}
impl CatalogMetadataRecoveryPlan {
    pub fn validate(&self) -> Result<(), ControlError> {
        if hash(self.original.as_bytes()) != self.original_hash
            || hash(&disabled_bytes(self.original.as_bytes())?) != self.disabled_hash
        {
            return Err(ControlError::Stale);
        }
        Ok(())
    }
}

/// Owns the real noninitializing transaction and its exclusive catalog lock.
pub struct CatalogMetadataRecovery {
    root: PathBuf,
    tx: Transaction,
    plan: CatalogMetadataRecoveryPlan,
    disabled: Vec<u8>,
}
impl SessionControl {
    pub fn profile_metadata_recovery(
        &self,
        expected: Option<&CatalogMetadataRecoveryPlan>,
    ) -> Result<CatalogMetadataRecovery, ControlError> {
        if !orphan_catalog::metadata_entries_only(&self.root)? {
            return Err(ControlError::Denied);
        }
        let tx = self
            .transaction_with_initialization(false)?
            .ok_or(ControlError::Denied)?;
        if !orphan_catalog::profile_metadata_only(&tx.state)
            || !orphan_catalog::metadata_entries_only(&self.root)?
        {
            return Err(ControlError::Denied);
        }
        let selected = storage::runtime_directory(&self.root, false).map_err(storage_error)?;
        if !orphan_catalog::same_directory(&selected, &tx.directory)? {
            return Err(ControlError::Stale);
        }
        let file = storage::open_runtime_file(&tx.directory, Path::new(STATE_FILE), false)
            .map_err(storage_error)?;
        let current = storage::read_runtime(&tx.directory, Path::new(STATE_FILE), STATE_LIMIT)
            .map_err(storage_error)?;
        // The transaction validator is authoritative. Compare its canonical
        // State to this same-lock raw read before retaining original bytes.
        let parsed: State = serde_json::from_slice(&current).map_err(|_| ControlError::Storage)?;
        if serde_json::to_vec(&parsed).map_err(|_| ControlError::Storage)?
            != serde_json::to_vec(&tx.state).map_err(|_| ControlError::Storage)?
        {
            return Err(ControlError::Stale);
        }
        let directory = RecoveryFileIdentity::of(&tx.directory).map_err(storage_error)?;
        let lock = RecoveryFileIdentity::of(&tx._lock).map_err(storage_error)?;
        let original_file = RecoveryFileIdentity::of(&file).map_err(storage_error)?;
        let plan = match expected {
            Some(plan) => {
                plan.validate()?;
                if directory != plan.directory || lock != plan.lock {
                    return Err(ControlError::Stale);
                }
                let current_hash = hash(&current);
                if current.as_slice() == plan.original.as_bytes() {
                    if original_file != plan.original_file {
                        return Err(ControlError::Stale);
                    }
                } else if current_hash != plan.disabled_hash
                    || current.as_slice() != disabled_bytes(plan.original.as_bytes())?
                {
                    return Err(ControlError::Stale);
                }
                plan.clone()
            }
            None => CatalogMetadataRecoveryPlan {
                directory,
                lock,
                original_file,
                original: String::from_utf8(current.to_vec()).map_err(|_| ControlError::Storage)?,
                original_hash: hash(&current),
                disabled_hash: hash(&disabled_bytes(&current)?),
            },
        };
        let disabled = disabled_bytes(plan.original.as_bytes())?;
        Ok(CatalogMetadataRecovery {
            root: self.root.clone(),
            tx,
            plan,
            disabled,
        })
    }
}

#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MetadataRecoveryBoundary {
    Prepared,
    Published,
    BeforeSync,
    Accepted,
}
impl CatalogMetadataRecovery {
    pub fn plan(&self) -> &CatalogMetadataRecoveryPlan {
        &self.plan
    }
    pub fn profile_count(&self) -> usize {
        self.tx.state.profiles.len()
    }
    pub fn accept_disabled(&self) -> Result<(), ControlError> {
        self.accept_using(|_| Ok(()))
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn accept_disabled_interrupted(
        &self,
        interrupt: impl FnMut(MetadataRecoveryBoundary) -> io::Result<()>,
    ) -> Result<(), ControlError> {
        self.accept_using(interrupt)
    }
    fn accept_using(
        &self,
        mut interrupt: impl FnMut(RecoveryBoundary) -> io::Result<()>,
    ) -> Result<(), ControlError> {
        let selected = storage::runtime_directory(&self.root, false).map_err(storage_error)?;
        if !orphan_catalog::same_directory(&selected, &self.tx.directory)?
            || !orphan_catalog::metadata_entries_only(&self.root)?
        {
            return Err(ControlError::Stale);
        }
        let bytes = storage::read_runtime(&self.tx.directory, Path::new(STATE_FILE), STATE_LIMIT)
            .map_err(storage_error)?;
        if bytes.as_slice() != self.disabled {
            if bytes.as_slice() != self.plan.original.as_bytes() {
                return Err(ControlError::Stale);
            }
            let mut prepared = storage::RuntimePreparedCheckpoint::prepare(
                &self.tx.directory,
                Path::new(STATE_FILE),
                &self.disabled,
            )
            .map_err(storage_error)?;
            interrupt(RecoveryBoundary::Prepared).map_err(storage_error)?;
            prepared.publish().map_err(storage_error)?;
            interrupt(RecoveryBoundary::Published).map_err(storage_error)?;
            prepared.sync().map_err(storage_error)?;
        }
        // Matching readback is not a durability receipt. This is also required
        // on resume after a checkpoint publication/sync error, without rewriting.
        interrupt(RecoveryBoundary::BeforeSync).map_err(storage_error)?;
        let file = storage::open_runtime_file(&self.tx.directory, Path::new(STATE_FILE), false)
            .map_err(storage_error)?;
        if storage::read_runtime(&self.tx.directory, Path::new(STATE_FILE), STATE_LIMIT)
            .map_err(storage_error)?
            .as_slice()
            != self.disabled
        {
            return Err(ControlError::Stale);
        }
        file.sync_all().map_err(storage_error)?;
        #[cfg(unix)]
        self.tx.directory.sync_all().map_err(storage_error)?;
        interrupt(RecoveryBoundary::Accepted).map_err(storage_error)?;
        Ok(())
    }
}
#[cfg(any(test, feature = "test-support"))]
type RecoveryBoundary = MetadataRecoveryBoundary;
#[cfg(not(any(test, feature = "test-support")))]
#[derive(Clone, Copy)]
enum RecoveryBoundary {
    Prepared,
    Published,
    BeforeSync,
    Accepted,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadata_recovery_catalog_probe_never_initializes_missing_state() {
        let directory = storage::private_test_directory();
        let control = SessionControl::retained_namespace(directory.path()).unwrap();
        assert!(control.profile_metadata_recovery(None).is_err());
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }
    #[test]
    fn metadata_recovery_catalog_plan_original_limit_and_advanced_issuer_refuse() {
        let directory = storage::private_test_directory();
        let control = SessionControl::existing_only(directory.path()).unwrap();
        control
            .set_profile(
                LogicalSessionId::new(),
                &OperationId::new().to_string(),
                "controlled",
                Recipe::default(),
                true,
            )
            .unwrap();
        let lease = control.profile_metadata_recovery(None).unwrap();
        let mut plan = lease.plan().clone();
        plan.original = " ".repeat(STATE_LIMIT + 1);
        plan.original_hash = hash(plan.original.as_bytes());
        assert!(plan.validate().is_err());
        drop(lease);
        let mut tx = control.transaction().unwrap();
        tx.state.issuance_epoch = tx.state.issuance_epoch.next().unwrap();
        tx.save().unwrap();
        drop(tx);
        let before = std::fs::read(directory.path().join(STATE_FILE)).unwrap();
        assert!(control.profile_metadata_recovery(None).is_err());
        assert_eq!(
            std::fs::read(directory.path().join(STATE_FILE)).unwrap(),
            before
        );
    }
}

#[cfg(test)]
mod duplicate_key_tests {
    use super::*;
    #[test]
    fn metadata_recovery_duplicate_profile_keys_refuse_without_rewriting() {
        for escaped in [false, true] {
            let directory = storage::private_test_directory();
            let control = SessionControl::existing_only(directory.path()).unwrap();
            let logical: LogicalSessionId = "10000000-0000-4000-8000-000000000001"
                .to_owned()
                .try_into()
                .unwrap();
            let consent = OperationId::new().to_string();
            control
                .set_profile(
                    logical.clone(),
                    &consent,
                    "retained",
                    Recipe::default(),
                    true,
                )
                .unwrap();
            let original = std::fs::read(directory.path().join(STATE_FILE)).unwrap();
            let mut plan = control
                .profile_metadata_recovery(None)
                .unwrap()
                .plan()
                .clone();
            let state: serde_json::Value = serde_json::from_slice(&original).unwrap();
            let row = &state["profiles"][logical.to_string()];
            let mut lost = row.clone();
            lost["name"] = "metadata which last-wins would discard".into();
            lost["consent"] = OperationId::new().to_string().into();
            let key = if escaped {
                "\\u00310000000-0000-4000-8000-000000000001"
            } else {
                "10000000-0000-4000-8000-000000000001"
            };
            let profiles = format!(
                "{{\"{key}\":{},\"{logical}\":{}}}",
                serde_json::to_string(&lost).unwrap(),
                serde_json::to_string(row).unwrap()
            );
            let before = serde_json::to_string(&state)
                .unwrap()
                .replace(
                    &format!(
                        "\"profiles\":{}",
                        serde_json::to_string(&state["profiles"]).unwrap()
                    ),
                    &format!("\"profiles\":{profiles}"),
                )
                .into_bytes();
            assert_ne!(
                before, original,
                "raw duplicate injection must not be a no-op"
            );
            assert!(
                String::from_utf8_lossy(&before).contains("metadata which last-wins would discard")
            );
            let opened = storage::runtime_directory(directory.path(), false).unwrap();
            storage::replace_runtime(&opened, Path::new(STATE_FILE), &before).unwrap();
            // Ordinary parser compatibility is not changed by this recovery gate.
            assert!(control
                .profile_status(&logical, &consent)
                .unwrap()
                .is_some());
            let rejected = control.profile_metadata_recovery(None).is_err();
            assert_eq!(
                std::fs::read(directory.path().join(STATE_FILE)).unwrap(),
                before
            );
            assert!(
                rejected,
                "recovery must refuse duplicate logical keys before normalization"
            );
            // The same duplicate rejection applies to retained original bytes,
            // even if their checksums have been recomputed consistently.
            plan.original = String::from_utf8(before).unwrap();
            plan.original_hash = hash(plan.original.as_bytes());
            assert!(
                plan.validate().is_err(),
                "plan original cannot hide duplicate logical keys"
            );
        }
    }
}
