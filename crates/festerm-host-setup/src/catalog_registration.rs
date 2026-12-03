//! Catalog metadata mutation composed under the existing Desktop lifecycle lease.
use super::*;
use festerm_sessiond::private_storage as storage;
use std::io;

pub struct CatalogRegistration<'a> {
    pub expected: &'a Snapshot,
    pub logical: &'a LogicalSessionId,
    pub consent: &'a str,
    pub name: &'a str,
    pub recipe: &'a Recipe,
    pub enabled: bool,
    pub explicit_enable: bool,
}

/// A failed write is not absence. The composition caller classifies its own
/// conditional writer and retains its existing unknown-outcome latch.
pub enum ConfigurationCommit<T, E> {
    NoEffect(E),
    KnownSaved(T),
    Unknown(E),
}

pub enum CatalogSaveRefusal<E> {
    Policy(Error),
    Configuration(E),
}

/// A known configuration fact survives cancellation and a later catalog error.
/// Catalog errors may have effects; retain the exact saved candidate and prior
/// proof for explicit reconciliation, never regenerate consent or retry blindly.
pub enum CatalogSaveOutcome<T, E> {
    NoEffect(CatalogSaveRefusal<E>),
    ConfigOutcomeUnknown(E),
    KnownConfigCommit {
        saved: T,
        prior: Box<festerm_sessiond::host_control::CatalogProfileSnapshot>,
        catalog: Result<Epoch, ControlError>,
    },
}

fn refusal<T, E>(error: Error) -> CatalogSaveOutcome<T, E> {
    CatalogSaveOutcome::NoEffect(CatalogSaveRefusal::Policy(error))
}

fn storage_failure(error: io::Error) -> Error {
    if error.kind() == io::ErrorKind::WouldBlock {
        Error::Busy
    } else {
        Error::Unavailable
    }
}

fn same_directory(left: &std::fs::File, right: &std::fs::File) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let left = left.metadata()?;
        let right = right.metadata()?;
        Ok((left.dev(), left.ino()) == (right.dev(), right.ino()))
    }
    #[cfg(windows)]
    {
        festerm_windows_security::same_file_identity(left, right)
    }
}

/// No raw lease leaves host-setup. Lock ordering is lifecycle -> catalog
/// preflight (released) -> conditional configuration gate (released) -> catalog
/// compare-and-set. The lifecycle lease spans the complete operation.
pub fn register_catalog_with_save<T, E>(
    state: &Path,
    request: CatalogRegistration<'_>,
    cancel: &AtomicBool,
    save: impl FnOnce() -> ConfigurationCommit<T, E>,
) -> CatalogSaveOutcome<T, E> {
    if cancel.load(Ordering::Acquire) {
        return refusal(Error::Cancelled);
    }
    if request.recipe.validate().is_err()
        || request.name.is_empty()
        || request.name.len() > 128
        || request.name.chars().any(char::is_control)
    {
        return refusal(Error::Stale);
    }
    let store = match Store::open(state, Origin::Desktop) {
        Ok(store) => store,
        Err(error) => return refusal(storage_failure(error)),
    };
    store
        .with_locked(|directory, current| {
            if current != request.expected
                || current.origin != Origin::Desktop
                || !matches!(current.phase, Phase::Disabled | Phase::Provisioned)
            {
                return Ok(refusal(Error::Stale));
            }
            let selected = storage::private_directory(state, false)?;
            if !same_directory(directory, &selected)? {
                return Ok(refusal(Error::Stale));
            }
            let root = state.join("daemon");
            let sessions = match SessionControl::retained_namespace(&root) {
                Ok(sessions) => sessions,
                Err(error) => return Ok(refusal(control(error))),
            };
            let prior = match sessions.catalog_profile_snapshot(request.logical, request.consent) {
                Ok(prior) => prior,
                Err(error) => return Ok(refusal(control(error))),
            };
            let increase = request.enabled && prior.enabled() != Some(true);
            if !prior.permits_registration(request.enabled)
                || (increase && (current.phase != Phase::Provisioned || !request.explicit_enable))
                || (prior.enabled().is_none() && !increase)
            {
                return Ok(refusal(Error::Unavailable));
            }
            if cancel.load(Ordering::Acquire) {
                return Ok(refusal(Error::Cancelled));
            }
            let prior = Box::new(prior);
            let saved = match save() {
                ConfigurationCommit::NoEffect(error) => {
                    return Ok(CatalogSaveOutcome::NoEffect(
                        CatalogSaveRefusal::Configuration(error),
                    ))
                }
                ConfigurationCommit::Unknown(error) => {
                    return Ok(CatalogSaveOutcome::ConfigOutcomeUnknown(error))
                }
                ConfigurationCommit::KnownSaved(saved) => saved,
            };
            // Once the configuration is known committed, report/adopt that fact even
            // after Cancel. Complete one bounded catalog attempt, with exact CAS.
            let catalog = SessionControl::existing_only(&root).and_then(|sessions| {
                let revision = sessions.set_profile_if_current(
                    &prior,
                    request.name,
                    request.recipe.clone(),
                    request.enabled,
                )?;
                match sessions.reconcile_catalog_profile(
                    &prior,
                    request.name,
                    request.recipe,
                    request.enabled,
                    false,
                )? {
                    festerm_sessiond::host_control::CatalogReconciliation::ConfirmedApplied => {
                        Ok(revision)
                    }
                    _ => Err(ControlError::Unknown),
                }
            });
            Ok(CatalogSaveOutcome::KnownConfigCommit {
                saved,
                prior,
                catalog,
            })
        })
        .unwrap_or_else(|error| refusal(storage_failure(error)))
}

/// Explicit observation only. A changed lifecycle epoch may revoke exposure,
/// but never redirects this check into a different installation. No writes or
/// initializations are used to learn whether a retained catalog intent applied.
pub fn reconcile_catalog_registration(
    state: &Path,
    request: CatalogRegistration<'_>,
    prior: &festerm_sessiond::host_control::CatalogProfileSnapshot,
    known_no_effect: bool,
    cancel: &AtomicBool,
) -> Result<festerm_sessiond::host_control::CatalogReconciliation, Error> {
    if cancel.load(Ordering::Acquire) {
        return Err(Error::Cancelled);
    }
    if !prior.matches_identity(request.logical, request.consent) {
        return Err(Error::Stale);
    }
    let store = Store::open(state, Origin::Desktop).map_err(storage_failure)?;
    store
        .with_locked(|directory, current| {
            if current.origin != Origin::Desktop
                || current.installation != request.expected.installation
                || !matches!(current.phase, Phase::Disabled | Phase::Provisioned)
            {
                return Ok(Err(Error::Stale));
            }
            let selected = storage::private_directory(state, false)?;
            if !same_directory(directory, &selected)? {
                return Ok(Err(Error::Stale));
            }
            if cancel.load(Ordering::Acquire) {
                return Ok(Err(Error::Cancelled));
            }
            Ok(SessionControl::retained_namespace(&state.join("daemon"))
                .and_then(|sessions| {
                    sessions.reconcile_catalog_profile(
                        prior,
                        request.name,
                        request.recipe,
                        request.enabled,
                        known_no_effect,
                    )
                })
                .map_err(control))
        })
        .map_err(storage_failure)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lifecycle::{Binding, OrdinaryAccess, Settings, Startup};

    fn settings() -> Settings {
        Settings {
            friendly_name: "controlled".into(),
            allow_creation: false,
            allow_session_termination: false,
            startup: Startup::Manual,
            ordinary_access: OrdinaryAccess::OwnerOnly,
            filesystem: None,
        }
    }
    fn fixture(provisioned: bool) -> (storage::PrivateTestDirectory, std::path::PathBuf, Snapshot) {
        let fixture = storage::private_test_directory();
        let root = fixture.path().join("host");
        let store = Store::create(&root, Origin::Desktop, settings()).unwrap();
        if provisioned {
            let ticket = store.request_enable(&settings()).unwrap();
            store
                .record_provisioned(
                    &ticket,
                    Binding {
                        host_id: uuid::Uuid::new_v4().to_string(),
                        account: "controlled".into(),
                        qualified_tunnel: "controlled".into(),
                        cloud_incarnation: "controlled".into(),
                        host_key_fingerprint: "controlled".into(),
                    },
                )
                .unwrap();
        }
        let expected = store.snapshot().unwrap();
        (fixture, root, expected)
    }
    fn request<'a>(
        expected: &'a Snapshot,
        logical: &'a LogicalSessionId,
        consent: &'a str,
        recipe: &'a Recipe,
        enabled: bool,
    ) -> CatalogRegistration<'a> {
        CatalogRegistration {
            expected,
            logical,
            consent,
            name: "controlled",
            recipe,
            enabled,
            explicit_enable: true,
        }
    }

    #[test]
    fn catalog_registration_absent_headless_stale_and_cancel_never_save_or_initialize() {
        let (_fixture, root, expected) = fixture(false);
        let logical = LogicalSessionId::new();
        let consent = OperationId::new().to_string();
        let recipe = Recipe::default();
        let absent = root.join("absent");
        for selected in [&absent, &root] {
            let result = register_catalog_with_save(
                selected,
                request(&expected, &logical, &consent, &recipe, true),
                &AtomicBool::new(false),
                || -> ConfigurationCommit<(), ()> { panic!("invalid lifecycle must not save") },
            );
            assert!(matches!(result, CatalogSaveOutcome::NoEffect(_)));
        }
        assert!(!absent.exists());
        assert!(!root.join("daemon").exists());
        let foreign = root.parent().unwrap().join("headless");
        Store::create(&foreign, Origin::Headless, settings()).unwrap();
        assert!(matches!(
            register_catalog_with_save(
                &foreign,
                request(&expected, &logical, &consent, &recipe, true),
                &AtomicBool::new(false),
                || -> ConfigurationCommit<(), ()> { panic!("headless") }
            ),
            CatalogSaveOutcome::NoEffect(_)
        ));
        assert!(!foreign.join("daemon").exists());
        let store = Store::open(&root, Origin::Desktop).unwrap();
        let mut changed = settings();
        changed.friendly_name = "changed".into();
        store.configure(changed).unwrap();
        assert!(matches!(
            register_catalog_with_save(
                &root,
                request(&expected, &logical, &consent, &recipe, true),
                &AtomicBool::new(false),
                || -> ConfigurationCommit<(), ()> { panic!("stale") }
            ),
            CatalogSaveOutcome::NoEffect(_)
        ));
        assert!(matches!(
            register_catalog_with_save(
                &root,
                request(
                    &store.snapshot().unwrap(),
                    &logical,
                    &consent,
                    &recipe,
                    true
                ),
                &AtomicBool::new(true),
                || -> ConfigurationCommit<(), ()> { panic!("cancel") }
            ),
            CatalogSaveOutcome::NoEffect(_)
        ));
        assert!(!root.join("daemon").exists());
    }

    #[test]
    fn catalog_registration_disabled_preserves_metadata_and_reduces_without_new_grants() {
        let (_fixture, root, expected) = fixture(false);
        let logical = LogicalSessionId::new();
        let consent = OperationId::new().to_string();
        let sessions = SessionControl::existing_only(&root.join("daemon")).unwrap();
        sessions
            .set_profile(logical.clone(), &consent, "old", Recipe::default(), true)
            .unwrap();
        for enabled in [true, false] {
            let recipe = Recipe {
                shell: Some("controlled".into()),
                args: vec![],
                cwd: None,
            };
            let result = register_catalog_with_save(
                &root,
                request(&expected, &logical, &consent, &recipe, enabled),
                &AtomicBool::new(false),
                || ConfigurationCommit::<(), ()>::KnownSaved(()),
            );
            assert!(matches!(
                result,
                CatalogSaveOutcome::KnownConfigCommit { catalog: Ok(_), .. }
            ));
        }
        assert!(matches!(
            register_catalog_with_save(
                &root,
                request(&expected, &logical, &consent, &Recipe::default(), true),
                &AtomicBool::new(false),
                || -> ConfigurationCommit<(), ()> { panic!("Disabled cannot renew sharing") }
            ),
            CatalogSaveOutcome::NoEffect(_)
        ));
        assert_eq!(
            Store::open(&root, Origin::Desktop)
                .unwrap()
                .snapshot()
                .unwrap(),
            expected
        );
    }

    #[test]
    fn catalog_registration_unknown_configuration_never_initializes_catalog() {
        let (_fixture, root, expected) = fixture(true);
        let logical = LogicalSessionId::new();
        let consent = OperationId::new().to_string();
        let recipe = Recipe::default();
        let result = register_catalog_with_save(
            &root,
            request(&expected, &logical, &consent, &recipe, true),
            &AtomicBool::new(false),
            || ConfigurationCommit::<(), _>::Unknown("controlled"),
        );
        assert!(matches!(
            result,
            CatalogSaveOutcome::ConfigOutcomeUnknown("controlled")
        ));
        assert!(!root.join("daemon").exists());
        let mut no_opt_in = request(&expected, &logical, &consent, &recipe, true);
        no_opt_in.explicit_enable = false;
        assert!(matches!(
            register_catalog_with_save(
                &root,
                no_opt_in,
                &AtomicBool::new(false),
                || -> ConfigurationCommit<(), ()> { panic!("no explicit opt-in") }
            ),
            CatalogSaveOutcome::NoEffect(_)
        ));
    }

    #[test]
    fn catalog_registration_known_save_survives_cancel_and_catalog_cas_failure() {
        let (_fixture, root, expected) = fixture(true);
        let logical = LogicalSessionId::new();
        let consent = OperationId::new().to_string();
        let recipe = Recipe::default();
        let cancel = AtomicBool::new(false);
        let result = register_catalog_with_save(
            &root,
            request(&expected, &logical, &consent, &recipe, true),
            &cancel,
            || {
                cancel.store(true, Ordering::Release);
                ConfigurationCommit::<_, ()>::KnownSaved(17)
            },
        );
        assert!(matches!(
            result,
            CatalogSaveOutcome::KnownConfigCommit {
                saved: 17,
                catalog: Ok(_),
                ..
            }
        ));
        let result = register_catalog_with_save(
            &root,
            request(&expected, &logical, &consent, &recipe, false),
            &AtomicBool::new(false),
            || {
                // Deterministic concurrent journal churn after preflight. It must be
                // detected even with unchanged selected consent; never overwritten.
                SessionControl::existing_only(&root.join("daemon"))
                    .unwrap()
                    .set_profile(
                        logical.clone(),
                        &consent,
                        "changed-target",
                        Recipe::default(),
                        false,
                    )
                    .unwrap();
                ConfigurationCommit::<_, ()>::KnownSaved(23)
            },
        );
        assert!(matches!(
            result,
            CatalogSaveOutcome::KnownConfigCommit {
                saved: 23,
                catalog: Err(ControlError::Stale),
                ..
            }
        ));
        assert!(
            !SessionControl::retained_namespace(&root.join("daemon"))
                .unwrap()
                .profile_status(&logical, &consent)
                .unwrap()
                .unwrap()
                .1
        );
    }
}
