//! Explicit metadata-only first-host recovery, never ordinary Enable admission.
//! The retained private plan is evidence; it confers no owner/session authority.
use crate::lifecycle::{self, OrdinaryAccess, Origin, Settings, Snapshot, Startup, Store};
use festerm_sessiond::{
    host_control::{CatalogMetadataRecoveryPlan, RecoveryFileIdentity, SessionControl},
    private_storage as storage,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

const PLAN: &str = "profile-metadata-recovery.json";
// A source catalog is <=4MiB; a JSON string needs at most six encoded bytes per
// source byte. The remaining fixed fields/IDs/settings fit well within 36KiB.
const PLAN_LIMIT: usize = 6 * 4 * 1024 * 1024 + 32 * 1024 + 4096;
const RECORD: &str = "host-lifecycle.json";
const LOCK: &str = "host-lifecycle.lock";
fn refused() -> io::Error {
    io::Error::other("host.profile_metadata_recovery_refused")
}
fn control(error: festerm_sessiond::host_control::ControlError) -> io::Error {
    if error == festerm_sessiond::host_control::ControlError::Busy {
        io::Error::new(
            io::ErrorKind::WouldBlock,
            "host.profile_metadata_recovery_busy",
        )
    } else {
        refused()
    }
}
fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    version: u8,
    root: RecoveryFileIdentity,
    installation: String,
    settings: Settings,
    catalog: CatalogMetadataRecoveryPlan,
}
impl Plan {
    fn validate(&self) -> io::Result<()> {
        if self.version != 1 {
            return Err(refused());
        }
        let id = uuid::Uuid::parse_str(&self.installation).map_err(|_| refused())?;
        if id.get_version_num() != 4 || id.to_string() != self.installation {
            return Err(refused());
        }
        validate_initial_settings(&self.settings)?;
        self.catalog.validate().map_err(control)
    }
    fn bytes(&self) -> io::Result<Vec<u8>> {
        let bytes = serde_json::to_vec(self).map_err(|_| refused())?;
        if bytes.len() > PLAN_LIMIT {
            return Err(refused());
        }
        Ok(bytes)
    }
}
pub(crate) fn validate_initial_settings(settings: &Settings) -> io::Result<()> {
    settings.validate()?;
    if settings.allow_creation
        || settings.allow_session_termination
        || settings.startup != Startup::Manual
        || settings.ordinary_access != OrdinaryAccess::OwnerOnly
        || settings.filesystem.is_some()
    {
        return Err(refused());
    }
    Ok(())
}

/// Opaque, private, correlated review. Callers cannot supply catalog bytes/UUID.
pub struct RecoveryReview {
    root: PathBuf,
    plan: Plan,
    existing_plan: Option<[u8; 32]>,
    count: usize,
}
impl RecoveryReview {
    pub fn profile_count(&self) -> usize {
        self.count
    }
}
pub enum RecoveryInspection {
    Eligible(RecoveryReview),
    Pending(RecoveryReview),
    Completed(Snapshot),
}
pub enum RecoveryOutcome {
    NoEffect,
    Pending,
    Completed(Box<Snapshot>),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecoveryEffect {
    NoEffect,
    PlanPending,
    CatalogUnconfirmed,
    LifecycleUnconfirmed,
}
#[derive(Debug)]
pub struct RecoveryFailure {
    pub effect: RecoveryEffect,
    pub kind: io::ErrorKind,
}

/// Only this module creates the token, after fresh root+catalog closure proof.
pub(crate) struct RecordlessRoot {
    directory: File,
}
impl RecordlessRoot {
    pub(crate) fn into_directory(self) -> File {
        self.directory
    }
}

fn selected_root(path: &Path, expected: &RecoveryFileIdentity) -> io::Result<File> {
    let directory = storage::private_directory(path, false)?;
    if RecoveryFileIdentity::of(&directory)? != *expected {
        return Err(refused());
    }
    Ok(directory)
}
fn closed_root(path: &Path, directory: &File, planned: bool) -> io::Result<()> {
    let expected = RecoveryFileIdentity::of(directory)?;
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        match entry.file_name().to_str() {
            Some("daemon") if entry.file_type()?.is_dir() => {
                storage::private_directory(&path.join("daemon"), false)?;
            }
            Some(PLAN) if planned => {
                storage::open_private_file(directory, Path::new(PLAN), false)?;
            }
            Some(LOCK) if planned => {
                let lock = storage::open_private_file(directory, Path::new(LOCK), false)?;
                if lock.metadata()?.len() != 0 {
                    return Err(refused());
                }
            }
            _ => return Err(refused()),
        }
    }
    selected_root(path, &expected)?;
    Ok(())
}
fn read_plan(directory: &File) -> io::Result<Option<(Plan, [u8; 32])>> {
    let bytes = match storage::read_private(directory, Path::new(PLAN), PLAN_LIMIT) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let plan: Plan = serde_json::from_slice(&bytes).map_err(|_| refused())?;
    plan.validate()?;
    Ok(Some((plan, digest(&bytes))))
}
fn record_exists(directory: &File) -> io::Result<bool> {
    match storage::open_private_file(directory, Path::new(RECORD), false) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
fn completed(root: &Path, plan: &Plan) -> io::Result<Snapshot> {
    let snapshot = Store::open(root, Origin::Desktop)?.snapshot()?;
    if snapshot.installation != plan.installation {
        return Err(refused());
    }
    // A valid planned UUID is the publication fact, including same-epoch
    // Disabled metadata edits and later legitimate lifecycle/native activity.
    Ok(snapshot)
}

/// Reads existing private state only. No initialization, plan write or recovery.
pub fn inspect(root: &Path, friendly_name: &str) -> io::Result<RecoveryInspection> {
    let directory = storage::private_directory(root, false)?;
    let identity = RecoveryFileIdentity::of(&directory)?;
    let existing = read_plan(&directory)?;
    if let Some((plan, _)) = &existing {
        if plan.root != identity {
            return Err(refused());
        }
        if record_exists(&directory)? {
            return completed(root, plan).map(RecoveryInspection::Completed);
        }
    } else if record_exists(&directory)? {
        return Err(refused());
    }
    let lifecycle_probe = if existing.is_some() {
        lifecycle::inspect_metadata_recovery_lock(&directory)?
    } else {
        None
    };
    // Publication may have completed between the initial observation and our
    // nonblocking lease acquisition. Never reenter the lease for Store::open.
    if let Some((plan, _)) = &existing {
        if record_exists(&directory)? {
            drop(lifecycle_probe);
            return completed(root, plan).map(RecoveryInspection::Completed);
        }
    }
    closed_root(root, &directory, existing.is_some())?;
    let sessions = SessionControl::retained_namespace(&root.join("daemon")).map_err(control)?;
    let catalog = sessions
        .profile_metadata_recovery(existing.as_ref().map(|(p, _)| &p.catalog))
        .map_err(control)?;
    let count = catalog.profile_count();
    let (plan, existing_plan) = match existing {
        Some((plan, hash)) => (plan, Some(hash)),
        None => {
            let settings = Settings {
                friendly_name: friendly_name.into(),
                allow_creation: false,
                allow_session_termination: false,
                startup: Startup::Manual,
                ordinary_access: OrdinaryAccess::OwnerOnly,
                filesystem: None,
            };
            validate_initial_settings(&settings)?;
            (
                Plan {
                    version: 1,
                    root: identity,
                    installation: uuid::Uuid::new_v4().to_string(),
                    settings,
                    catalog: catalog.plan().clone(),
                },
                None,
            )
        }
    };
    plan.validate()?;
    plan.bytes()?;
    let review = RecoveryReview {
        root: root.into(),
        plan,
        existing_plan,
        count,
    };
    Ok(if review.existing_plan.is_some() {
        RecoveryInspection::Pending(review)
    } else {
        RecoveryInspection::Eligible(review)
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Boundary {
    BeforePlan,
    AfterPlan,
    AfterLock,
    BeforeLifecycle,
    AfterLifecycle,
    #[cfg(test)]
    Catalog(festerm_sessiond::host_control::MetadataRecoveryBoundary),
}
/// One foreground confirmation/resume, never invoked automatically by inspect.
pub fn confirm_or_resume(
    review: RecoveryReview,
    cancel: &AtomicBool,
) -> Result<RecoveryOutcome, RecoveryFailure> {
    run(review, cancel, &mut |_| Ok(()))
}
fn run(
    review: RecoveryReview,
    cancel: &AtomicBool,
    interrupt: &mut dyn FnMut(Boundary) -> io::Result<()>,
) -> Result<RecoveryOutcome, RecoveryFailure> {
    let mut effect = RecoveryEffect::NoEffect;
    let result = (|| -> io::Result<RecoveryOutcome> {
        if cancel.load(Ordering::Acquire) && review.existing_plan.is_none() {
            return Ok(RecoveryOutcome::NoEffect);
        }
        review.plan.validate()?;
        let directory = selected_root(&review.root, &review.plan.root)?;
        let actual_plan = read_plan(&directory)?;
        if actual_plan.as_ref().map(|(_, hash)| *hash) != review.existing_plan {
            return Err(refused());
        }
        if actual_plan.is_some() {
            effect = RecoveryEffect::PlanPending;
            if record_exists(&directory)? {
                return completed(&review.root, &review.plan)
                    .map(|snapshot| RecoveryOutcome::Completed(Box::new(snapshot)));
            }
        }
        if cancel.load(Ordering::Acquire) {
            return Ok(RecoveryOutcome::Pending);
        }
        closed_root(&review.root, &directory, actual_plan.is_some())?;
        let sessions =
            SessionControl::retained_namespace(&review.root.join("daemon")).map_err(control)?;
        let catalog = sessions
            .profile_metadata_recovery(Some(&review.plan.catalog))
            .map_err(control)?;
        if actual_plan.is_none() {
            interrupt(Boundary::BeforePlan)?;
            if cancel.load(Ordering::Acquire) {
                return Ok(RecoveryOutcome::NoEffect);
            }
            // Failure may retain a partial final plan; never classify it absent.
            effect = RecoveryEffect::PlanPending;
            storage::write_new_private(&directory, Path::new(PLAN), &review.plan.bytes()?)?;
        }
        drop(catalog); // Never acquire lifecycle while holding catalog.
        interrupt(Boundary::AfterPlan)?;
        if cancel.load(Ordering::Acquire) {
            return Ok(RecoveryOutcome::Pending);
        }
        closed_root(&review.root, &directory, true)?;
        let lifecycle = lifecycle::lock_profile_metadata_recovery(RecordlessRoot {
            directory: directory.try_clone()?,
        })?;
        interrupt(Boundary::AfterLock)?;
        selected_root(&review.root, &review.plan.root)?;
        closed_root(&review.root, &directory, true)?;
        let actual = read_plan(&directory)?.ok_or_else(refused)?.0;
        if actual.bytes()? != review.plan.bytes()? {
            return Err(refused());
        }
        let catalog = sessions
            .profile_metadata_recovery(Some(&review.plan.catalog))
            .map_err(control)?;
        if cancel.load(Ordering::Acquire) {
            return Ok(RecoveryOutcome::Pending);
        }
        effect = RecoveryEffect::CatalogUnconfirmed;
        #[cfg(test)]
        catalog
            .accept_disabled_interrupted(|stage| interrupt(Boundary::Catalog(stage)))
            .map_err(control)?;
        #[cfg(not(test))]
        catalog.accept_disabled().map_err(control)?;
        interrupt(Boundary::BeforeLifecycle)?;
        if cancel.load(Ordering::Acquire) {
            return Ok(RecoveryOutcome::Pending);
        }
        // Recheck complete root proof after durable catalog acceptance.
        selected_root(&review.root, &review.plan.root)?;
        closed_root(&review.root, &directory, true)?;
        effect = RecoveryEffect::LifecycleUnconfirmed;
        let snapshot =
            lifecycle.publish_disabled(&review.plan.installation, review.plan.settings.clone())?;
        interrupt(Boundary::AfterLifecycle)?;
        Ok(RecoveryOutcome::Completed(snapshot))
    })();
    result.map_err(|error| RecoveryFailure {
        effect,
        kind: error.kind(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use festerm_sessiond::host_control::MetadataRecoveryBoundary as Catalog;
    fn fixture() -> (storage::PrivateTestDirectory, PathBuf, String, String) {
        let directory = storage::private_test_directory();
        let root = directory.path().join("host");
        storage::private_directory(&root, true).unwrap();
        let control = SessionControl::existing_only(&root.join("daemon")).unwrap();
        let logical = uuid::Uuid::new_v4().to_string();
        let consent = uuid::Uuid::new_v4().to_string();
        control
            .set_profile(
                logical.clone().try_into().unwrap(),
                &consent,
                "retained",
                Default::default(),
                true,
            )
            .unwrap();
        // Formatting is intentionally not the canonical State serialization.
        let daemon = storage::private_directory(&root.join("daemon"), false).unwrap();
        let bytes =
            storage::read_private(&daemon, Path::new("host-sessions.json"), 4 * 1024 * 1024)
                .unwrap();
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        storage::replace_private(
            &daemon,
            Path::new("host-sessions.json"),
            &serde_json::to_vec_pretty(&value).unwrap(),
        )
        .unwrap();
        (directory, root, logical, consent)
    }
    fn review(root: &Path) -> RecoveryReview {
        match inspect(root, "recovered").unwrap() {
            RecoveryInspection::Eligible(review) | RecoveryInspection::Pending(review) => review,
            _ => panic!("review expected"),
        }
    }
    fn complete(root: &Path) -> Snapshot {
        match confirm_or_resume(review(root), &AtomicBool::new(false)).unwrap() {
            RecoveryOutcome::Completed(snapshot) => *snapshot,
            _ => panic!("completion expected"),
        }
    }
    fn catalog(root: &Path) -> Vec<u8> {
        std::fs::read(root.join("daemon/host-sessions.json")).unwrap()
    }
    fn assert_disabled(root: &Path, logical: &str, consent: &str) {
        let state: serde_json::Value = serde_json::from_slice(&catalog(root)).unwrap();
        let row = &state["profiles"][logical];
        assert_eq!(row["enabled"], false);
        assert_eq!(row["revision"], 2);
        assert_eq!(row["consent"], consent);
        assert!(state["sessions"].as_object().unwrap().is_empty());
        assert!(state["operations"].as_object().unwrap().is_empty());
        assert_eq!(state["last_generation"], 0);
        assert_eq!(state["issuance_epoch"], 1);
    }
    #[test]
    fn metadata_recovery_inspection_cancel_and_normal_create_have_no_effect() {
        let (_fixture, root, _, _) = fixture();
        let before = catalog(&root);
        let reviewed = review(&root);
        assert_eq!(reviewed.profile_count(), 1);
        assert!(!root.join(PLAN).exists());
        assert!(matches!(
            confirm_or_resume(reviewed, &AtomicBool::new(true)).unwrap(),
            RecoveryOutcome::NoEffect
        ));
        assert_eq!(catalog(&root), before);
        assert!(!root.join(LOCK).exists());
        assert!(!root.join(RECORD).exists());
        assert!(Store::create(
            &root,
            Origin::Desktop,
            Settings {
                friendly_name: "ordinary".into(),
                allow_creation: false,
                allow_session_termination: false,
                startup: Startup::Manual,
                ordinary_access: OrdinaryAccess::OwnerOnly,
                filesystem: None
            }
        )
        .is_err());
        assert!(!root.join(LOCK).exists());
    }
    #[test]
    fn metadata_recovery_retains_exact_original_and_initializes_only_disabled() {
        let (_fixture, root, logical, consent) = fixture();
        let before = catalog(&root);
        let snapshot = complete(&root);
        assert_eq!(snapshot.phase, lifecycle::Phase::Disabled);
        assert_eq!(snapshot.epoch, 0);
        assert!(snapshot.binding.is_none());
        assert!(snapshot.pending_ticket().is_none());
        validate_initial_settings(&snapshot.settings).unwrap();
        let plan: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join(PLAN)).unwrap()).unwrap();
        assert_eq!(
            plan["catalog"]["original"].as_str().unwrap().as_bytes(),
            before
        );
        assert_eq!(plan["installation"], snapshot.installation);
        assert_disabled(&root, &logical, &consent);
        assert!(matches!(
            inspect(&root, "ignored").unwrap(),
            RecoveryInspection::Completed(_)
        ));
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 4);
    }
    #[test]
    fn metadata_recovery_fault_boundaries_resume_one_uuid_and_one_revision() {
        for stop in [
            Boundary::AfterPlan,
            Boundary::AfterLock,
            Boundary::Catalog(Catalog::Prepared),
            Boundary::Catalog(Catalog::Published),
            Boundary::Catalog(Catalog::BeforeSync),
            Boundary::Catalog(Catalog::Accepted),
            Boundary::BeforeLifecycle,
            Boundary::AfterLifecycle,
        ] {
            let (_fixture, root, logical, consent) = fixture();
            let reviewed = review(&root);
            let installation = reviewed.plan.installation.clone();
            let original = catalog(&root);
            let error = run(reviewed, &AtomicBool::new(false), &mut |stage| {
                if stage == stop {
                    Err(io::Error::other("injected interruption"))
                } else {
                    Ok(())
                }
            })
            .err()
            .expect("fault must be returned");
            assert_ne!(error.effect, RecoveryEffect::NoEffect);
            let before_refresh = catalog(&root);
            match inspect(&root, "ignored").unwrap() {
                RecoveryInspection::Completed(snapshot) => {
                    assert_eq!(snapshot.installation, installation)
                }
                RecoveryInspection::Pending(review) => {
                    assert!(!root.join(RECORD).exists());
                    assert_eq!(review.plan.installation, installation);
                    assert_eq!(
                        catalog(&root),
                        before_refresh,
                        "inspection never replays writes"
                    );
                    let actual = match confirm_or_resume(review, &AtomicBool::new(false)).unwrap() {
                        RecoveryOutcome::Completed(actual) => actual,
                        _ => panic!("resume must complete"),
                    };
                    assert_eq!(actual.installation, installation);
                }
                _ => panic!("interrupted plan is not fresh eligibility"),
            }
            let plan: serde_json::Value =
                serde_json::from_slice(&std::fs::read(root.join(PLAN)).unwrap()).unwrap();
            assert_eq!(
                plan["catalog"]["original"].as_str().unwrap().as_bytes(),
                original
            );
            assert_disabled(&root, &logical, &consent);
        }
    }
    #[test]
    fn metadata_recovery_failed_existing_disabled_sync_blocks_initial_publish() {
        let (_fixture, root, logical, consent) = fixture();
        assert!(run(review(&root), &AtomicBool::new(false), &mut |stage| {
            if stage == Boundary::BeforeLifecycle {
                Err(io::Error::other("stop"))
            } else {
                Ok(())
            }
        })
        .is_err());
        let disabled = catalog(&root);
        assert!(run(review(&root), &AtomicBool::new(false), &mut |stage| {
            if stage == Boundary::Catalog(Catalog::BeforeSync) {
                Err(io::Error::other("sync failure"))
            } else {
                Ok(())
            }
        })
        .is_err());
        assert!(!root.join(RECORD).exists());
        assert_eq!(catalog(&root), disabled);
        complete(&root);
        assert_disabled(&root, &logical, &consent);
        assert_eq!(
            catalog(&root),
            disabled,
            "accepted resume never rewrites disabled metadata"
        );
    }
    #[test]
    fn metadata_recovery_cancel_retains_pending_or_actual_committed_fact() {
        for stop in [
            Boundary::AfterPlan,
            Boundary::Catalog(Catalog::Accepted),
            Boundary::AfterLifecycle,
        ] {
            let (_fixture, root, _, _) = fixture();
            let cancel = AtomicBool::new(false);
            let outcome = run(review(&root), &cancel, &mut |stage| {
                if stage == stop {
                    cancel.store(true, Ordering::Release);
                }
                Ok(())
            })
            .unwrap();
            if stop == Boundary::AfterLifecycle {
                assert!(matches!(outcome, RecoveryOutcome::Completed(_)));
            } else {
                assert!(matches!(outcome, RecoveryOutcome::Pending));
                assert!(!root.join(RECORD).exists());
                complete(&root);
            }
        }
    }
    #[test]
    fn metadata_recovery_cancelled_pending_review_observes_actual_completed_fact() {
        let (_fixture, root, _, _) = fixture();
        assert!(run(review(&root), &AtomicBool::new(false), &mut |stage| {
            if stage == Boundary::AfterPlan {
                Err(io::Error::other("stop"))
            } else {
                Ok(())
            }
        })
        .is_err());
        assert!(matches!(
            confirm_or_resume(review(&root), &AtomicBool::new(true)).unwrap(),
            RecoveryOutcome::Pending
        ));
        let retained = review(&root);
        let committed = complete(&root);
        assert!(
            matches!(confirm_or_resume(retained, &AtomicBool::new(true)).unwrap(), RecoveryOutcome::Completed(actual) if *actual == committed)
        );
    }

    #[test]
    fn metadata_recovery_completed_plan_never_blocks_same_epoch_edits_or_advanced_host() {
        let (_fixture, root, logical, consent) = fixture();
        let original = complete(&root);
        let sessions = SessionControl::retained_namespace(&root.join("daemon")).unwrap();
        sessions
            .set_profile(
                logical.clone().try_into().unwrap(),
                &consent,
                "legitimate metadata edit",
                Default::default(),
                false,
            )
            .unwrap();
        let changed_catalog = catalog(&root);
        let snapshot = match inspect(&root, "ignored").unwrap() {
            RecoveryInspection::Completed(snapshot) => snapshot,
            _ => panic!("same epoch completed"),
        };
        assert_eq!(snapshot, original);
        let store = Store::open(&root, Origin::Desktop).unwrap();
        let mut settings = original.settings;
        settings.friendly_name = "legitimately changed".into();
        store.configure(settings.clone()).unwrap();
        store.request_enable(&settings).unwrap();
        let advanced = store.snapshot().unwrap();
        assert!(advanced.epoch > 0);
        assert!(
            matches!(inspect(&root, "ignored").unwrap(), RecoveryInspection::Completed(actual) if actual == advanced)
        );
        assert_eq!(catalog(&root), changed_catalog);
    }
    #[test]
    fn metadata_recovery_unknown_residue_partial_plan_and_nonempty_lock_refuse() {
        for artifact in [".stage-crash", ".checkpoint-crash", "unknown", PLAN, LOCK] {
            let (_fixture, root, _, _) = fixture();
            if artifact == LOCK {
                assert!(run(review(&root), &AtomicBool::new(false), &mut |stage| {
                    if stage == Boundary::AfterPlan {
                        Err(io::Error::other("stop"))
                    } else {
                        Ok(())
                    }
                })
                .is_err());
            }
            let directory = storage::private_directory(&root, false).unwrap();
            storage::write_new_private(&directory, Path::new(artifact), b"partial").unwrap();
            let before = catalog(&root);
            assert!(inspect(&root, "ignored").is_err(), "{artifact}");
            assert_eq!(catalog(&root), before);
            assert_eq!(std::fs::read(root.join(artifact)).unwrap(), b"partial");
            assert!(!root.join(RECORD).exists());
        }
    }
    #[test]
    fn metadata_recovery_foreign_uuid_and_malformed_record_never_reinitialize() {
        for malformed in [false, true] {
            let (_fixture, root, _, _) = fixture();
            complete(&root);
            let directory = storage::private_directory(&root, false).unwrap();
            let bytes = if malformed {
                b"{".to_vec()
            } else {
                let mut record: serde_json::Value =
                    serde_json::from_slice(&std::fs::read(root.join(RECORD)).unwrap()).unwrap();
                record["installation"] = uuid::Uuid::new_v4().to_string().into();
                serde_json::to_vec(&record).unwrap()
            };
            storage::replace_private(&directory, Path::new(RECORD), &bytes).unwrap();
            assert!(inspect(&root, "ignored").is_err());
            assert_eq!(std::fs::read(root.join(RECORD)).unwrap(), bytes);
        }
    }
    #[test]
    fn metadata_recovery_catalog_history_and_revision_overflow_refuse_before_plan() {
        for overflow in [false, true] {
            let (_fixture, root, logical, _) = fixture();
            let mut state: serde_json::Value = serde_json::from_slice(&catalog(&root)).unwrap();
            if overflow {
                state["profiles"][&logical]["revision"] = u64::MAX.into();
            } else {
                state["last_generation"] = 1.into();
            }
            let daemon = storage::private_directory(&root.join("daemon"), false).unwrap();
            storage::replace_private(
                &daemon,
                Path::new("host-sessions.json"),
                &serde_json::to_vec(&state).unwrap(),
            )
            .unwrap();
            let before = catalog(&root);
            assert!(inspect(&root, "ignored").is_err());
            assert!(!root.join(PLAN).exists());
            assert!(!root.join(LOCK).exists());
            assert_eq!(catalog(&root), before);
        }
    }
    #[test]
    fn metadata_recovery_stale_review_and_directory_replacement_refuse() {
        for replace in [false, true] {
            let (fixture, root, logical, consent) = fixture();
            let reviewed = review(&root);
            if replace {
                std::fs::rename(&root, fixture.path().join("retained-original")).unwrap();
                storage::private_directory(&root, true).unwrap();
            } else {
                SessionControl::retained_namespace(&root.join("daemon"))
                    .unwrap()
                    .set_profile(
                        logical.try_into().unwrap(),
                        &consent,
                        "changed after review",
                        Default::default(),
                        true,
                    )
                    .unwrap();
            }
            let error = confirm_or_resume(reviewed, &AtomicBool::new(false))
                .err()
                .expect("stale");
            assert_eq!(error.effect, RecoveryEffect::NoEffect);
            assert!(!root.join(PLAN).exists());
            assert!(!root.join(RECORD).exists());
        }
    }
    #[test]
    fn metadata_recovery_refresh_reports_busy_for_held_planned_lock() {
        let (_fixture, root, _, _) = fixture();
        assert!(run(review(&root), &AtomicBool::new(false), &mut |stage| {
            if stage == Boundary::AfterLock {
                Err(io::Error::other("stop"))
            } else {
                Ok(())
            }
        })
        .is_err());
        let directory = storage::private_directory(&root, false).unwrap();
        let lock = storage::open_private_file(&directory, Path::new(LOCK), false).unwrap();
        fs2::FileExt::try_lock_exclusive(&lock).unwrap();
        let before = catalog(&root);
        let plan = std::fs::read(root.join(PLAN)).unwrap();
        let error = inspect(&root, "ignored")
            .err()
            .expect("held lifecycle lease must be Busy on Refresh");
        assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        assert_eq!(catalog(&root), before);
        assert_eq!(std::fs::read(root.join(PLAN)).unwrap(), plan);
        assert!(!root.join(RECORD).exists());
        drop(lock);
        assert!(matches!(
            inspect(&root, "ignored").unwrap(),
            RecoveryInspection::Pending(_)
        ));
    }

    #[test]
    fn metadata_recovery_existing_planned_empty_lock_requires_exclusive_lease() {
        let (_fixture, root, _, _) = fixture();
        assert!(run(review(&root), &AtomicBool::new(false), &mut |stage| {
            if stage == Boundary::AfterLock {
                Err(io::Error::other("stop"))
            } else {
                Ok(())
            }
        })
        .is_err());
        let pending_review = review(&root);
        let directory = storage::private_directory(&root, false).unwrap();
        let lock = storage::open_private_file(&directory, Path::new(LOCK), false).unwrap();
        fs2::FileExt::try_lock_exclusive(&lock).unwrap();
        assert!(confirm_or_resume(pending_review, &AtomicBool::new(false)).is_err());
        assert!(!root.join(RECORD).exists());
        drop(lock);
        complete(&root);
    }
}
