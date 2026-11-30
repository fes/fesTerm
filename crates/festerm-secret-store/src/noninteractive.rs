//! Fresh native reads with no unlock, prompt, initialization, or fallback path.
use super::*;

#[cfg(target_os = "macos")]
struct HeadlessKeychainFence;
#[cfg(target_os = "macos")]
static HEADLESS_FENCE: std::sync::OnceLock<HeadlessKeychainFence> = std::sync::OnceLock::new();

#[cfg(target_os = "macos")]
pub(super) fn initialize_headless_keychain() -> Result<(), SecretStoreError> {
    use security_framework::os::macos::keychain::SecKeychain;
    install_headless_fence(
        || {
            let guard = SecKeychain::disable_user_interaction()
                .map_err(|_| SecretStoreError::LockedOrUnavailable)?;
            // Drop would re-enable process UI. This dedicated worker keeps the
            // fence for its whole lifetime, including failed startup/cleanup.
            std::mem::forget(guard);
            Ok(())
        },
        || {
            SecKeychain::user_interaction_allowed()
                .map_err(|_| SecretStoreError::LockedOrUnavailable)
        },
    )?;
    let _ = HEADLESS_FENCE.set(HeadlessKeychainFence);
    Ok(())
}

#[cfg(any(target_os = "macos", test))]
fn install_headless_fence(
    set: impl FnOnce() -> Result<(), SecretStoreError>,
    read: impl FnOnce() -> Result<bool, SecretStoreError>,
) -> Result<(), SecretStoreError> {
    set()?;
    match read()? {
        false => Ok(()),
        true => Err(SecretStoreError::LockedOrUnavailable),
    }
}

#[cfg(target_os = "macos")]
pub(super) fn headless_keychain_fenced() -> bool {
    HEADLESS_FENCE.get().is_some()
        && matches!(
            security_framework::os::macos::keychain::SecKeychain::user_interaction_allowed(),
            Ok(false)
        )
}

#[cfg(any(target_os = "macos", test))]
fn mac_results(results: Vec<Option<Vec<u8>>>) -> Result<SecretBytes, SecretStoreError> {
    let mut selected = None;
    let mut invalid = false;
    // Consume and zeroize every returned data buffer, even on ambiguity/shape errors.
    for result in results {
        match result {
            Some(bytes) => {
                let secret = SecretBytes::from_vec(bytes);
                if selected.is_some() {
                    invalid = true;
                } else {
                    selected = Some(secret);
                }
            }
            None => invalid = true,
        }
    }
    if invalid {
        return Err(SecretStoreError::BackendFailure);
    }
    // UISkip cannot distinguish absent items from items omitted for authentication.
    let secret = selected.ok_or(SecretStoreError::LockedOrUnavailable)?;
    check_size(&secret)?;
    Ok(secret)
}

#[cfg(target_os = "macos")]
pub(super) fn get(reference: &SecretReference) -> Result<SecretBytes, SecretStoreError> {
    use security_framework::{
        item::{ItemClass, ItemSearchOptions, SearchResult},
        os::macos::keychain::{SecKeychain, SecPreferencesDomain},
    };
    let keychain = SecKeychain::default_for_domain(SecPreferencesDomain::User)
        .map_err(|e| map_keyring_error(apple_native_keyring_store::keychain::decode_error(e)))?;
    let mut query = ItemSearchOptions::new();
    // Apple: silently omit authentication-requiring items for SecItemCopyMatching.
    // https://developer.apple.com/documentation/security/ksecuseauthenticationuiskip
    // Same User/login keychain, generic class, service/account as NativeSecretStore.
    query
        .keychains(&[keychain])
        .class(ItemClass::generic_password())
        .case_insensitive(Some(false))
        .service(SERVICE_NAMESPACE)
        .account(&reference.account_name())
        .load_data(true)
        .limit(2)
        .skip_authenticated_items(true);
    let results = query.search().map_err(|e| {
        if e.code() == -25300 {
            SecretStoreError::LockedOrUnavailable
        } else {
            map_keyring_error(apple_native_keyring_store::keychain::decode_error(e))
        }
    })?;
    mac_results(
        results
            .into_iter()
            .map(|r| match r {
                SearchResult::Data(bytes) => Some(bytes),
                _ => None,
            })
            .collect(),
    )
}

#[cfg(any(
    all(
        unix,
        not(any(target_os = "macos", target_os = "ios", target_os = "android"))
    ),
    test
))]
fn unlocked_result<T>(
    locked: usize,
    mut unlocked: Vec<T>,
    read: impl FnOnce(T) -> Result<Vec<u8>, SecretStoreError>,
) -> Result<SecretBytes, SecretStoreError> {
    if locked != 0 {
        return Err(SecretStoreError::LockedOrUnavailable);
    }
    if unlocked.is_empty() {
        return Err(SecretStoreError::Missing);
    }
    if unlocked.len() != 1 {
        return Err(SecretStoreError::BackendFailure);
    }
    let secret = SecretBytes::from_vec(read(unlocked.remove(0))?);
    check_size(&secret)?;
    Ok(secret)
}

#[cfg(any(
    all(
        unix,
        not(any(target_os = "macos", target_os = "ios", target_os = "android"))
    ),
    test
))]
fn unlocked_update<T>(
    locked: usize,
    mut unlocked: Vec<T>,
    write: impl FnOnce(T) -> Result<(), SecretStoreError>,
) -> Result<(), SecretStoreError> {
    if locked != 0 {
        return Err(SecretStoreError::LockedOrUnavailable);
    }
    if unlocked.is_empty() {
        return Err(SecretStoreError::Missing);
    }
    if unlocked.len() != 1 {
        return Err(SecretStoreError::BackendFailure);
    }
    write(unlocked.remove(0))
}

#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
pub(super) fn update(
    reference: &SecretReference,
    secret: &SecretBytes,
) -> Result<(), SecretStoreError> {
    check_size(secret)?;
    let account = reference.account_name();
    linux_session::with_session(|service, retire| {
        let error = |error| linux_session::error(error, retire);
        let found = service
            .search_items(HashMap::from([
                ("service", SERVICE_NAMESPACE),
                ("username", account.as_str()),
            ]))
            .map_err(error)?;
        // Retain exactly the searched unlocked item. SetSecret has no prompt
        // output; a lock/deletion race refuses, never Unlock/CreateItem/Prompt.
        unlocked_update(found.locked.len(), found.unlocked, |item| {
            item.ensure_unlocked().map_err(error)?;
            item.set_secret(secret.as_slice(), "text/plain")
                .map_err(error)
        })
    })
}

#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
pub(super) fn get(reference: &SecretReference) -> Result<SecretBytes, SecretStoreError> {
    let account = reference.account_name();
    linux_session::with_session(|service, retire| {
        let error = |error| linux_session::error(error, retire);
        let result = service
            .search_items(HashMap::from([
                ("service", SERVICE_NAMESPACE),
                ("username", account.as_str()),
            ]))
            .map_err(error)?;
        // SearchItems and GetSecret do not call Unlock or Prompt. A lock race must
        // fail from GetSecret; it never retries via the interactive keyring adapter.
        unlocked_result(result.locked.len(), result.unlocked, |item| {
            item.get_secret().map_err(error)
        })
    })
}

#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
mod linux_session {
    use super::SecretStoreError;
    use secret_service::{blocking::SecretService, EncryptionType};
    use std::{cell::Cell, sync::Mutex};

    // Retain only the encrypted transport session, never item results or secret
    // values. Every operation still searches and reads the current native item.
    // Opening a new D-Bus/DH session for every Files chunk burdens the provider.
    static SESSION: Mutex<Option<SecretService<'static>>> = Mutex::new(None);

    pub(super) fn with_session<T>(
        operation: impl FnOnce(&SecretService<'_>, &Cell<bool>) -> Result<T, SecretStoreError>,
    ) -> Result<T, SecretStoreError> {
        let mut session = SESSION
            .lock()
            .map_err(|_| SecretStoreError::BackendFailure)?;
        super::use_session(
            &mut session,
            || {
                SecretService::connect(EncryptionType::Dh)
                    .map_err(|cause| error(cause, &Cell::new(false)))
            },
            operation,
        )
    }
    pub(super) fn error(cause: secret_service::Error, retire: &Cell<bool>) -> SecretStoreError {
        match cause {
            secret_service::Error::Locked | secret_service::Error::Prompt => {
                SecretStoreError::LockedOrUnavailable
            }
            secret_service::Error::NoResult => SecretStoreError::Missing,
            secret_service::Error::Unavailable => {
                retire.set(true);
                SecretStoreError::LockedOrUnavailable
            }
            _ => {
                retire.set(true);
                SecretStoreError::BackendFailure
            }
        }
    }
}

#[cfg(any(
    test,
    all(
        unix,
        not(any(target_os = "macos", target_os = "ios", target_os = "android"))
    )
))]
fn use_session<S, T>(
    slot: &mut Option<S>,
    connect: impl FnOnce() -> Result<S, SecretStoreError>,
    operation: impl FnOnce(&S, &std::cell::Cell<bool>) -> Result<T, SecretStoreError>,
) -> Result<T, SecretStoreError> {
    if slot.is_none() {
        *slot = Some(connect()?);
    }
    let retire = std::cell::Cell::new(false);
    let result = operation(slot.as_ref().expect("initialized above"), &retire);
    // Fail this operation without reconnecting or replaying a read/update. A
    // later separately admitted operation may establish a fresh native session.
    if retire.get() {
        *slot = None;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reused_encrypted_session_keeps_reads_fresh_and_semantic_refusals_do_not_reconnect() {
        use std::cell::Cell;
        let connections = Cell::new(0);
        let current = Cell::new(0);
        let mut slot = None;
        for value in 0..2000 {
            current.set(value);
            let got = use_session(
                &mut slot,
                || {
                    connections.set(connections.get() + 1);
                    Ok(())
                },
                |_, _| Ok(current.get()),
            );
            assert_eq!(got, Ok(value));
        }
        assert_eq!(connections.get(), 1);
        for error in [
            SecretStoreError::Missing,
            SecretStoreError::LockedOrUnavailable,
            SecretStoreError::TooLarge,
            SecretStoreError::BackendFailure,
        ] {
            assert_eq!(
                use_session(
                    &mut slot,
                    || panic!("session already connected"),
                    |_, _| Err::<(), _>(error)
                ),
                Err(error)
            );
            assert!(slot.is_some());
        }
    }

    #[test]
    fn broken_native_session_is_retired_without_replaying_read_or_update() {
        use std::cell::Cell;
        let sent = Cell::new(0);
        let mut slot = Some(());
        assert_eq!(
            use_session(
                &mut slot,
                || panic!("no same-call reconnect"),
                |_, retire| {
                    retire.set(true);
                    sent.set(sent.get() + 1);
                    Err::<(), _>(SecretStoreError::BackendFailure)
                }
            ),
            Err(SecretStoreError::BackendFailure)
        );
        assert_eq!(sent.get(), 1);
        assert!(slot.is_none());
        let connected = Cell::new(0);
        assert_eq!(
            use_session(
                &mut slot,
                || {
                    connected.set(connected.get() + 1);
                    Ok(())
                },
                |_, _| Ok(17)
            ),
            Ok(17)
        );
        assert_eq!(connected.get(), 1);
        assert_eq!(sent.get(), 1);
    }
    #[test]
    fn headless_fence_requires_successful_set_and_false_readback() {
        let reads = std::cell::Cell::new(0);
        assert_eq!(
            install_headless_fence(
                || Err(SecretStoreError::BackendFailure),
                || {
                    reads.set(1);
                    Ok(false)
                }
            ),
            Err(SecretStoreError::BackendFailure)
        );
        assert_eq!(reads.get(), 0);
        assert_eq!(
            install_headless_fence(|| Ok(()), || Ok(true)),
            Err(SecretStoreError::LockedOrUnavailable)
        );
        assert_eq!(
            install_headless_fence(|| Ok(()), || Err(SecretStoreError::BackendFailure)),
            Err(SecretStoreError::BackendFailure)
        );
        assert_eq!(install_headless_fence(|| Ok(()), || Ok(false)), Ok(()));
    }
    #[test]
    fn noninteractive_update_requires_one_unlocked_item_and_never_retries() {
        for (locked, unlocked, expected) in [
            (1, vec![], SecretStoreError::LockedOrUnavailable),
            (1, vec![1], SecretStoreError::LockedOrUnavailable),
            (0, vec![], SecretStoreError::Missing),
            (0, vec![1, 2], SecretStoreError::BackendFailure),
        ] {
            assert_eq!(
                unlocked_update(locked, unlocked, |_| panic!(
                    "no update/create/unlock allowed"
                )),
                Err(expected)
            );
        }
        let calls = std::cell::Cell::new(0);
        for error in [
            SecretStoreError::LockedOrUnavailable,
            SecretStoreError::Missing,
        ] {
            assert_eq!(
                unlocked_update(0, vec![1], |_| {
                    calls.set(calls.get() + 1);
                    Err(error)
                }),
                Err(error)
            );
        }
        assert_eq!(calls.get(), 2);
        assert_eq!(
            unlocked_update(0, vec![1], |item| {
                assert_eq!(item, 1);
                Ok(())
            }),
            Ok(())
        );
    }
    #[test]
    fn locked_missing_and_ambiguous_searches_never_read_or_unlock() {
        for (locked, unlocked, error) in [
            (1, vec![], SecretStoreError::LockedOrUnavailable),
            (1, vec![1], SecretStoreError::LockedOrUnavailable),
            (0, vec![], SecretStoreError::Missing),
            (0, vec![1, 2], SecretStoreError::BackendFailure),
        ] {
            assert!(
                matches!(unlocked_result(locked,unlocked,|_|panic!("no read/unlock/prompt allowed")),Err(e) if e==error)
            );
        }
    }
    #[test]
    fn unlocked_read_is_fresh_and_lock_race_never_retries() {
        let reads = std::cell::Cell::new(0);
        assert!(matches!(
            unlocked_result(0, vec![1], |_| {
                reads.set(reads.get() + 1);
                Err(SecretStoreError::LockedOrUnavailable)
            }),
            Err(SecretStoreError::LockedOrUnavailable)
        ));
        assert_eq!(reads.get(), 1);
        let secret = unlocked_result(0, vec![1], |_| Ok(vec![7])).unwrap();
        secret.with_bytes(|v| assert_eq!(v, [7]));
        assert!(matches!(
            unlocked_result(0, vec![1], |_| Ok(vec![0; MAX_SECRET_BYTES + 1])),
            Err(SecretStoreError::TooLarge)
        ));
    }
    #[test]
    fn mac_skip_empty_ambiguity_shape_and_size_fail_closed() {
        assert!(matches!(
            mac_results(vec![]),
            Err(SecretStoreError::LockedOrUnavailable)
        ));
        assert!(matches!(
            mac_results(vec![Some(vec![1]), Some(vec![2])]),
            Err(SecretStoreError::BackendFailure)
        ));
        assert!(matches!(
            mac_results(vec![Some(vec![1]), None]),
            Err(SecretStoreError::BackendFailure)
        ));
        assert!(matches!(
            mac_results(vec![Some(vec![0; MAX_SECRET_BYTES + 1])]),
            Err(SecretStoreError::TooLarge)
        ));
        mac_results(vec![Some(vec![1])])
            .unwrap()
            .with_bytes(|v| assert_eq!(v, [1]));
    }
}
