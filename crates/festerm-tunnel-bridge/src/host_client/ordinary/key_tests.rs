use super::*;
use festerm_secret_store::MemorySecretStore;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

fn guard() -> OrdinaryAccountGuard {
    OrdinaryAccountGuard::new(CancellationToken::new(), Arc::new(|| Ok(())))
}
fn binding(account: u64) -> KeyBinding {
    let host = festerm_host_protocol::HostId::new();
    KeyBinding::new(
        account,
        OrdinaryRoute {
            tunnel_id: "fixture".into(),
            cluster: "usw3".into(),
            endpoint_id: format!("{host}-relay"),
            port: 47461,
            host: crate::owner_auth::PinnedHost {
                host,
                host_key_fingerprint: format!("SHA256:{}", "A".repeat(43)),
            },
        },
    )
    .unwrap()
}
struct Vault {
    inner: MemorySecretStore,
    writes: AtomicUsize,
    gets: AtomicUsize,
    cancel_write: AtomicBool,
    cancel_get: AtomicBool,
    cancel: CancellationToken,
}
impl Vault {
    fn new(cancel: CancellationToken) -> Self {
        Self {
            inner: MemorySecretStore::new(),
            writes: AtomicUsize::new(0),
            gets: AtomicUsize::new(0),
            cancel_write: AtomicBool::new(false),
            cancel_get: AtomicBool::new(false),
            cancel,
        }
    }
}
impl SecretStore for Vault {
    fn create_reserved(
        &self,
        r: &SecretReference,
        s: &SecretBytes,
    ) -> Result<(), SecretStoreError> {
        self.inner.create_reserved(r, s)?;
        self.writes.fetch_add(1, Ordering::SeqCst);
        if self.cancel_write.load(Ordering::SeqCst) {
            self.cancel.cancel();
        }
        Ok(())
    }
    fn put(&self, s: &SecretBytes) -> Result<SecretReference, SecretStoreError> {
        self.inner.put(s)
    }
    fn get(&self, r: &SecretReference) -> Result<SecretBytes, SecretStoreError> {
        self.gets.fetch_add(1, Ordering::SeqCst);
        let s = self.inner.get(r);
        if self.cancel_get.load(Ordering::SeqCst) {
            self.cancel.cancel();
        }
        s
    }
    fn update(&self, r: &SecretReference, s: &SecretBytes) -> Result<(), SecretStoreError> {
        self.inner.update(r, s)
    }
    fn delete(&self, r: &SecretReference) -> Result<bool, SecretStoreError> {
        self.inner.delete(r)
    }
}

#[test]
fn ordinary_native_key_reopens_exact_account_route_and_uses_distinct_purpose() {
    let root = festerm_sessiond::private_storage::private_test_directory();
    let index = OrdinaryKeyIndex::in_app_sandbox(root.path()).unwrap();
    let vault = Arc::new(MemorySecretStore::new());
    let selected = binding(42);
    let first = index
        .prepare_with(vault.clone(), &selected, &guard())
        .unwrap();
    let second = index
        .prepare_with(vault.clone(), &selected, &guard())
        .unwrap();
    assert!(first.reference == second.reference);
    assert_eq!(first.key.public_key(), second.key.public_key());
    vault.get(&first.reference).unwrap().with_bytes(|bytes| {
        assert!(bytes.starts_with(KEY_RECORD));
        assert!(!bytes.starts_with(b"fesTerm owner signing key v1\0"));
    });
    let other_account = KeyBinding::new(43, selected.route.clone()).unwrap();
    let other = index
        .prepare_with(vault.clone(), &other_account, &guard())
        .unwrap();
    assert!(first.reference != other.reference);
    // A ready key from another scope cannot be substituted even at a valid ref.
    let wrong = vault.get(&first.reference).unwrap();
    vault.update(&other.reference, &wrong).unwrap();
    assert!(matches!(
        index.prepare_with(vault, &other_account, &guard()),
        Err(KeyError::Diagnosed(KeyDiagnostic {
            stage: KeyStage::SeedBinding,
            ..
        }))
    ));
    for entry in std::fs::read_dir(root.path().join("host-client-approvals")).unwrap() {
        assert!(entry
            .unwrap()
            .file_name()
            .to_str()
            .unwrap()
            .starts_with("ordinary-v1-"));
    }
}

#[test]
fn background_files_key_reopen_only_uses_existing_ready_bound_state() {
    let root = festerm_sessiond::private_storage::private_test_directory();
    let index = OrdinaryKeyIndex::in_app_sandbox(root.path()).unwrap();
    let vault = Arc::new(Vault::new(CancellationToken::new()));
    let selected = binding(42);
    let count = std::fs::read_dir(root.path()).unwrap().count();
    assert!(index
        .reopen_bound_with(vault.clone(), &selected, None, &guard())
        .is_err());
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), count);
    assert_eq!(vault.writes.load(Ordering::SeqCst), 0);
    assert_eq!(vault.gets.load(Ordering::SeqCst), 0);

    let first = index
        .prepare_with(vault.clone(), &selected, &guard())
        .unwrap();
    let reopened = index
        .reopen_bound_with(vault.clone(), &selected, None, &guard())
        .unwrap();
    assert_eq!(first.key.public_key(), reopened.key.public_key());
    assert!(first.reference == reopened.reference);
    let mut other_account = selected.clone();
    other_account.account = "github:43".into();
    assert!(index
        .reopen_bound_with(vault.clone(), &other_account, None, &guard())
        .is_err());
    let path = root
        .path()
        .join("host-client-approvals")
        .join(selected.name("json").unwrap());
    let mut record: Record = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    record.ready = false;
    let unready = serde_json::to_vec(&record).unwrap();
    std::fs::write(&path, &unready).unwrap();
    let gets = vault.gets.load(Ordering::SeqCst);
    assert!(index
        .reopen_bound_with(vault.clone(), &selected, None, &guard())
        .is_err());
    assert_eq!(vault.gets.load(Ordering::SeqCst), gets);
    assert_eq!(vault.writes.load(Ordering::SeqCst), 1);
    assert_eq!(std::fs::read(path).unwrap(), unready);
}

#[test]
fn ordinary_ready_mismatched_key_diagnostic_never_replaces_key_or_record() {
    let root = festerm_sessiond::private_storage::private_test_directory();
    let index = OrdinaryKeyIndex::in_app_sandbox(root.path()).unwrap();
    let vault = Arc::new(Vault::new(CancellationToken::new()));
    let selected = binding(42);
    let key = index
        .prepare_with(vault.clone(), &selected, &guard())
        .unwrap();
    let path = root
        .path()
        .join("host-client-approvals")
        .join(selected.name("json").unwrap());
    let before = std::fs::read(&path).unwrap();
    vault
        .update(
            &key.reference,
            &SecretBytes::copy_from_slice(b"ghp_secret /private/key reference=opaque"),
        )
        .unwrap();
    let error = index
        .prepare_with(vault.clone(), &selected, &guard())
        .err()
        .expect("ready payload mismatch");
    assert!(error
        .diagnostic_message()
        .contains("stage=seed_binding; class=binding-mismatch"));
    assert!(!error.diagnostic_message().contains("ghp_"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(vault.writes.load(Ordering::SeqCst), 1);
    vault
        .get(&key.reference)
        .unwrap()
        .with_bytes(|bytes| assert_eq!(bytes, b"ghp_secret /private/key reference=opaque"));
}

#[test]
fn ordinary_malformed_record_diagnostic_precedes_vault_or_replacement() {
    let root = festerm_sessiond::private_storage::private_test_directory();
    let index = OrdinaryKeyIndex::in_app_sandbox(root.path()).unwrap();
    let vault = Arc::new(Vault::new(CancellationToken::new()));
    let selected = binding(42);
    index
        .prepare_with(vault.clone(), &selected, &guard())
        .unwrap();
    let path = root
        .path()
        .join("host-client-approvals")
        .join(selected.name("json").unwrap());
    std::fs::write(&path, b"{ghp_sensitive invalid}").unwrap();
    let gets = vault.gets.load(Ordering::SeqCst);
    let error = index
        .prepare_with(vault.clone(), &selected, &guard())
        .err()
        .expect("malformed record");
    assert!(error
        .diagnostic_message()
        .contains("stage=record_decode; class=storage"));
    assert_eq!(vault.gets.load(Ordering::SeqCst), gets);
    assert_eq!(vault.writes.load(Ordering::SeqCst), 1);
    assert_eq!(std::fs::read(path).unwrap(), b"{ghp_sensitive invalid}");
}

#[test]
fn ordinary_ready_missing_key_never_generates_replacement() {
    let root = festerm_sessiond::private_storage::private_test_directory();
    let index = OrdinaryKeyIndex::in_app_sandbox(root.path()).unwrap();
    let vault = Arc::new(Vault::new(CancellationToken::new()));
    let selected = binding(42);
    let key = index
        .prepare_with(vault.clone(), &selected, &guard())
        .unwrap();
    vault.delete(&key.reference).unwrap();
    assert!(matches!(
        index.prepare_with(vault.clone(), &selected, &guard()),
        Err(KeyError::Vault(SecretStoreError::Missing))
    ));
    assert_eq!(vault.writes.load(Ordering::SeqCst), 1);
}

#[test]
fn ordinary_native_cancel_before_and_after_write_never_publishes_key_or_replaces_seed() {
    let root = festerm_sessiond::private_storage::private_test_directory();
    let index = OrdinaryKeyIndex::in_app_sandbox(root.path()).unwrap();
    let cancel = CancellationToken::new();
    let vault = Arc::new(Vault::new(cancel.clone()));
    let selected = binding(42);
    let cancelled = OrdinaryAccountGuard::new(cancel.clone(), Arc::new(|| Ok(())));
    cancel.cancel();
    assert!(index
        .prepare_with(vault.clone(), &selected, &cancelled)
        .is_err());
    assert_eq!(vault.gets.load(Ordering::SeqCst), 0);
    assert_eq!(vault.writes.load(Ordering::SeqCst), 0);
    let cancel = CancellationToken::new();
    let vault = Arc::new(Vault::new(cancel.clone()));
    vault.cancel_write.store(true, Ordering::SeqCst);
    let g = OrdinaryAccountGuard::new(cancel, Arc::new(|| Ok(())));
    assert!(index.prepare_with(vault.clone(), &selected, &g).is_err());
    assert_eq!(vault.writes.load(Ordering::SeqCst), 1);
    let directory = index.index.directory(false).unwrap();
    let pending = OrdinaryKeyIndex::read(&directory, &selected).unwrap();
    assert!(!pending.ready);
    let reference = SecretReference::parse(&pending.reference).unwrap();
    let secret = vault.get(&reference).unwrap();
    let seed = decode_key(&secret, &selected).unwrap();
    let expected = OrdinaryDeviceKey::from_seed(&seed).public_key();
    vault.cancel_write.store(false, Ordering::SeqCst);
    let resumed = index
        .prepare_with(vault.clone(), &selected, &guard())
        .unwrap();
    assert!(resumed.reference == reference);
    assert_eq!(resumed.key.public_key(), expected);
    assert_eq!(vault.writes.load(Ordering::SeqCst), 1);
}

#[test]
fn ordinary_native_cancel_during_read_suppresses_ready_snapshot() {
    let root = festerm_sessiond::private_storage::private_test_directory();
    let index = OrdinaryKeyIndex::in_app_sandbox(root.path()).unwrap();
    let cancel = CancellationToken::new();
    let vault = Arc::new(Vault::new(cancel.clone()));
    let selected = binding(42);
    let key = index
        .prepare_with(vault.clone(), &selected, &guard())
        .unwrap();
    vault.cancel_get.store(true, Ordering::SeqCst);
    assert!(index
        .prepare_with(
            vault.clone(),
            &selected,
            &OrdinaryAccountGuard::new(cancel, Arc::new(|| Ok(())))
        )
        .is_err());
    assert_eq!(vault.writes.load(Ordering::SeqCst), 1);
    vault.cancel_get.store(false, Ordering::SeqCst);
    assert!(
        index
            .prepare_with(vault, &selected, &guard())
            .unwrap()
            .reference
            == key.reference
    );
}

#[test]
fn ordinary_request_cancel_during_native_write_preserves_account_and_reserved_seed() {
    let root = festerm_sessiond::private_storage::private_test_directory();
    let index = OrdinaryKeyIndex::in_app_sandbox(root.path()).unwrap();
    let request = CancellationToken::new();
    let account = OrdinaryAccountGuard::new(CancellationToken::new(), Arc::new(|| Ok(())));
    let task_guard = super::super::key_guard_for_request(&account, &request);
    let vault = Arc::new(Vault::new(request.clone()));
    vault.cancel_write.store(true, Ordering::SeqCst);
    let selected = binding(42);
    assert!(index
        .prepare_with(vault.clone(), &selected, &task_guard)
        .is_err());
    assert!(request.is_cancelled());
    assert!(
        account.check().is_ok(),
        "chooser cancellation must not revoke live tabs"
    );
    let directory = index.index.directory(false).unwrap();
    let pending = OrdinaryKeyIndex::read(&directory, &selected).unwrap();
    assert!(!pending.ready);
    let reference = SecretReference::parse(&pending.reference).unwrap();
    vault.cancel_write.store(false, Ordering::SeqCst);
    let next = super::super::key_guard_for_request(&account, &CancellationToken::new());
    let resumed = index.prepare_with(vault.clone(), &selected, &next).unwrap();
    assert!(resumed.reference == reference);
    assert_eq!(vault.writes.load(Ordering::SeqCst), 1);
    account.cancel.cancel();
    assert!(next.check().is_err());
}

#[test]
fn reconnect_existing_key_never_bootstraps_missing_unready_or_replaced_state() {
    for change in [
        "missing-record",
        "missing-lock",
        "unready",
        "replaced-reference",
        "missing-secret",
        "replaced-secret",
        "different-public-key",
    ] {
        let root = festerm_sessiond::private_storage::private_test_directory();
        let index = OrdinaryKeyIndex::in_app_sandbox(root.path()).unwrap();
        let vault = Arc::new(Vault::new(CancellationToken::new()));
        let selected = binding(42);
        let key = index
            .prepare_with(vault.clone(), &selected, &guard())
            .unwrap();
        assert!(index
            .existing_with(
                vault.clone(),
                &selected,
                &key.reference,
                key.key.public_key(),
                &guard()
            )
            .is_ok());
        let path = root
            .path()
            .join("host-client-approvals")
            .join(selected.name("json").unwrap());
        let mut record: Record = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        let mut public = key.key.public_key();
        match change {
            "missing-record" => std::fs::remove_file(&path).unwrap(),
            "missing-lock" => {
                std::fs::remove_file(path.with_file_name(selected.name("lock").unwrap())).unwrap()
            }
            "unready" => {
                record.ready = false;
                std::fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
            }
            "replaced-reference" => {
                record.reference = SecretReference::generate().to_persisted_string();
                std::fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
            }
            "missing-secret" => {
                vault.delete(&key.reference).unwrap();
            }
            "replaced-secret" => {
                vault
                    .update(
                        &key.reference,
                        &SecretBytes::copy_from_slice(b"invalid private payload"),
                    )
                    .unwrap();
            }
            "different-public-key" => public[0] ^= 1,
            _ => unreachable!(),
        }
        let before = std::fs::read(&path).ok();
        let entries = std::fs::read_dir(path.parent().unwrap()).unwrap().count();
        assert!(
            index
                .existing_with(vault.clone(), &selected, &key.reference, public, &guard())
                .is_err(),
            "{change}"
        );
        assert_eq!(std::fs::read(&path).ok(), before, "{change}");
        assert_eq!(
            std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
            entries,
            "{change}"
        );
        assert_eq!(vault.writes.load(Ordering::SeqCst), 1, "{change}");
    }
}
