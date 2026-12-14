//! Composition-owned desktop hosting. Config is intent; private consent is
//! authority, and background replies never change either.

#[path = "profile_hosting_account.rs"]
#[allow(dead_code)]
mod account;
#[path = "profile_hosting_stage.rs"]
mod staging;

use super::{screens, FesTermApp};
use crate::tabs::{LocalHostAction, TabId};
use eframe::egui;
#[cfg(feature = "local-host-settings")]
use festerm_config::PendingProfilePublication;
use festerm_config::{Configuration, LocalTunnelHosting, PersistenceProviderKind, Profile};
#[cfg(test)]
use festerm_tunnel_bridge::profile_hosting::HostedLaunch;
use festerm_tunnel_bridge::{
    profile_hosting::{
        self, BindExistingRequest, Consent, Failure, ManagedHostStatus, ManagementOperation,
        ManagementReply, ManagementRequest, Origin, Phase, Store, Target,
    },
    setup_storage,
};
use festerm_ui_egui::controls::{action_button, ActionButtonRole};
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::mpsc,
    time::{Duration, Instant},
};
use tokio::io::AsyncReadExt;
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

const QUEUE_LIMIT: usize = 64;
const MANUAL_RESTART_MESSAGE: &str = "Hosting is pending. When ready, end the existing session yourself, then open this profile again. Ending it stops its programs and disconnects its clients; fesTerm will not stop it automatically.";

#[derive(Clone)]
pub(super) struct LocalProfileEdit {
    pub original_id: Option<String>,
    pub profile: Profile,
    pub expose: bool,
    pub explicit_enable: bool,
}

#[derive(Clone)]
enum Work {
    Ensure(Box<Profile>, usize),
    FreshAfterExit(Box<Profile>, usize, Target),
    Suspend(LocalTunnelHosting),
    Remove(LocalTunnelHosting),
    Status(LocalTunnelHosting),
    Login(Box<Work>),
}

impl Work {
    fn is_removal(&self) -> bool {
        match self {
            Self::Remove(_) => true,
            Self::Login(next) => next.is_removal(),
            _ => false,
        }
    }

    fn same_operation(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Ensure(..), Self::Ensure(..))
            | (Self::FreshAfterExit(..), Self::FreshAfterExit(..))
            | (Self::Suspend(_), Self::Suspend(_))
            | (Self::Remove(_), Self::Remove(_))
            | (Self::Status(_), Self::Status(_)) => true,
            (Self::Login(next), Self::Login(other)) => next.same_operation(other),
            _ => false,
        }
    }

    fn binding(&self) -> Option<&LocalTunnelHosting> {
        match self {
            Self::Ensure(profile, _) | Self::FreshAfterExit(profile, ..) => binding(profile),
            Self::Login(next) => next.binding(),
            Self::Suspend(binding) | Self::Remove(binding) | Self::Status(binding) => Some(binding),
        }
    }

    fn profile(&self) -> Option<&Profile> {
        match self {
            Self::Ensure(profile, _) | Self::FreshAfterExit(profile, ..) => Some(profile),
            Self::Login(next) => next.profile(),
            Self::Suspend(_) | Self::Remove(_) | Self::Status(_) => None,
        }
    }

    fn requires_host_access(&self) -> bool {
        match self {
            Self::Ensure(..) | Self::FreshAfterExit(..) => true,
            Self::Login(next) => next.requires_host_access(),
            Self::Suspend(_) | Self::Remove(_) | Self::Status(_) => false,
        }
    }

    fn fences_activation(&self) -> bool {
        matches!(self, Self::Suspend(_) | Self::Remove(_))
            || matches!(self, Self::Login(next) if next.fences_activation())
    }
}

type Completion = (Result<ManagementReply, String>, Option<staging::Helpers>);

#[cfg(feature = "local-host-settings")]
struct ProfileExport {
    tab: Option<TabId>,
    request: egui::Id,
    target: Option<super::desktop_remote_access::ShareTarget>,
    profile: Profile,
    configuration_path: Option<PathBuf>,
    receiver: mpsc::Receiver<ProfileCompletion>,
    recovery: Option<RecoveryAction>,
    catalog: Option<CatalogOnly>,
    recovery_owner: Option<RecoveryOwner>,
    #[cfg(test)]
    recovery_thread: Option<std::thread::JoinHandle<()>>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    next: Option<(TabId, egui::Id, Profile)>,
    reconcile_stale: bool,
}

#[cfg(feature = "local-host-settings")]
struct RecoveryOwner {
    alive: std::sync::Arc<std::sync::atomic::AtomicBool>,
    writer: crate::configuration_startup::ProfilePublicationSaveHandle,
}

#[cfg(feature = "local-host-settings")]
enum ProfileCompletion {
    Export(Result<(), ExportError>),
    Recovery(Box<RecoveryResult>),
    Catalog(
        Box<
            festerm_host_setup::local_profiles::CatalogSaveOutcome<
                Configuration,
                crate::configuration_startup::PublicationSaveError,
            >,
        >,
    ),
    CatalogReconcile(
        Result<
            festerm_sessiond::host_control::CatalogReconciliation,
            festerm_host_setup::local_profiles::Error,
        >,
    ),
}

#[cfg(feature = "local-host-settings")]
struct CatalogOnly {
    previous: Option<Profile>,
    expected: festerm_host_setup::lifecycle::Snapshot,
    explicit_enable: bool,
    reconcile: bool,
    editor: Option<screens::LocalProfileSaveOwner>,
}

#[cfg(feature = "local-host-settings")]
#[derive(Clone)]
struct FailedCatalogAttempt {
    profile: Profile,
    expected: festerm_host_setup::lifecycle::Snapshot,
    prior: festerm_sessiond::host_control::CatalogProfileSnapshot,
    error: festerm_sessiond::host_control::ControlError,
}

#[cfg(feature = "local-host-settings")]
#[derive(Clone)]
enum RecoveryAction {
    Save(Box<LocalProfileEdit>),
    Delete(String),
}

#[cfg(feature = "local-host-settings")]
struct RecoveryResult {
    saved: Option<Configuration>,
    status: Option<super::ConfigurationStartupStatus>,
    outcome: Result<(), String>,
}

#[cfg(feature = "local-host-settings")]
impl RecoveryResult {
    fn refused(message: impl Into<String>) -> Self {
        Self {
            saved: None,
            status: None,
            outcome: Err(message.into()),
        }
    }
    fn saved(
        result: Result<Configuration, crate::configuration_startup::PublicationSaveError>,
    ) -> Self {
        use crate::configuration_startup::PublicationSaveError;
        match result {
            Ok(saved) => Self { saved: Some(saved), status: Some(super::ConfigurationStartupStatus::ProfileSaved), outcome: Ok(()) },
            Err(PublicationSaveError::Cancelled) => Self::refused("Profile recovery was cancelled before saving."),
            Err(PublicationSaveError::Configuration(error)) => Self { saved: None, status: Some(super::ConfigurationStartupStatus::ProfileSaveFailure(error)), outcome: Err("Profile recovery could not be saved. Its outcome may be unconfirmed; no operation was replayed.".into()) },
        }
    }
}

#[cfg(feature = "local-host-settings")]
fn recover_publication(
    profile: &Profile,
    action: &RecoveryAction,
    target: Option<&super::desktop_remote_access::ShareTarget>,
    writer: &crate::configuration_startup::ProfilePublicationSaveHandle,
    path: Option<&Path>,
    cancel: &std::sync::atomic::AtomicBool,
) -> RecoveryResult {
    if cancel.load(std::sync::atomic::Ordering::Acquire) {
        return RecoveryResult::refused("Profile recovery was cancelled.");
    }
    let Some(intent) = publication_intent(profile) else {
        return RecoveryResult::refused("No pending publication.");
    };
    let enabling = matches!(action, RecoveryAction::Save(edit) if edit.expose);
    if enabling
        && (target.is_none()
            || matches!(action, RecoveryAction::Save(edit) if publication_recipe_digest(&edit.profile).ok().as_deref() != Some(intent.recipe_digest())))
    {
        return RecoveryResult::refused(
            "The pending publication requires its exact connected source and recipe.",
        );
    }
    if enabling
        && target
            .and_then(|target| target.source.as_ref())
            .and_then(|source| {
                festerm_host_setup::private_session_sharing::Sharing::profile_source_digest(source)
                    .ok()
            })
            .as_deref()
            != Some(intent.source_digest())
    {
        return RecoveryResult::refused(
            "The pending publication belongs to a different exact connected source.",
        );
    }
    let replacement = if enabling {
        profile.clone()
    } else {
        match profile.clone().with_pending_profile_publication(None) {
            Ok(profile) => profile,
            Err(_) => return RecoveryResult::refused("Invalid pending profile."),
        }
    };
    let no_effect = target.and_then(|target| {
        with_pending_no_effect(profile, target, || {
            writer.save(profile, &replacement, cancel)
        })
        .ok()
        .flatten()
    });
    if let Some(saved) = no_effect {
        let result = RecoveryResult::saved(saved);
        if result.outcome.is_err() || !enabling {
            return result;
        }
        let target = target.expect("enabling requires a captured source");
        let candidate = match profile
            .clone()
            .with_local_tunnel_hosting(Some(intent.candidate().clone()))
        {
            Ok(profile) => profile,
            Err(_) => return RecoveryResult::refused("Invalid publication candidate."),
        };
        let explicit_enable =
            matches!(action, RecoveryAction::Save(edit) if edit.expose && edit.explicit_enable);
        if let Err(error) = sync_live_profile(&candidate, target, cancel, explicit_enable, || {
            publication_intent_is_current(path, profile)
        }) {
            return RecoveryResult {
                outcome: Err(error.message),
                ..result
            };
        }
    }
    if cancel.load(std::sync::atomic::Ordering::Acquire) {
        return RecoveryResult::refused(
            "Profile recovery was cancelled; its exact publication was not promoted.",
        );
    }
    let promoted = match profile
        .clone()
        .with_local_tunnel_hosting(Some(intent.candidate().clone()))
        .and_then(|p| p.with_pending_profile_publication(None))
    {
        Ok(profile) => profile,
        Err(_) => return RecoveryResult::refused("Invalid publication candidate."),
    };
    match with_confirmed_pending_publication(profile, !enabling, || writer.save(profile, &promoted, cancel)) {
        Ok(Some(saved)) => RecoveryResult::saved(saved),
        _ => RecoveryResult::refused("The exact publication remains unconfirmed. Its original route and pending intent were retained."),
    }
}

#[cfg(feature = "local-host-settings")]
struct ExportError {
    message: String,
    may_have_effect: bool,
}
#[cfg(feature = "local-host-settings")]
impl From<&str> for ExportError {
    fn from(message: &str) -> Self {
        Self {
            message: message.into(),
            may_have_effect: false,
        }
    }
}
#[cfg(feature = "local-host-settings")]
impl From<String> for ExportError {
    fn from(message: String) -> Self {
        Self {
            message,
            may_have_effect: true,
        }
    }
}

#[cfg(feature = "local-host-settings")]
fn publication_intent(profile: &Profile) -> Option<&PendingProfilePublication> {
    profile.as_local()?.pending_profile_publication()
}

#[cfg(feature = "local-host-settings")]
fn publication_recipe_digest(profile: &Profile) -> Result<String, &'static str> {
    use sha2::{Digest, Sha256};
    let bytes = serde_json::to_vec(&(
        "festerm-profile-recipe-v1",
        profile.identifier(),
        catalog_recipe(profile)?,
    ))
    .map_err(|_| "Invalid publication recipe.")?;
    Ok(Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

#[cfg(feature = "local-host-settings")]
fn publication_can_promote(
    master_access: Option<bool>,
    cancelled: bool,
    same_source: bool,
) -> bool {
    master_access == Some(true) && !cancelled && same_source
}

#[cfg(all(feature = "local-host-settings", test))]
fn publication_retry_is_current(
    saved: &PendingProfilePublication,
    known: Option<&PendingProfilePublication>,
) -> bool {
    // No persisted field is proof that effects did not occur.
    known.is_some_and(|known| known == saved)
}

#[cfg(feature = "local-host-settings")]
fn preserve_publication_route(
    candidate: Profile,
    previous: Option<&Profile>,
    intent: PendingProfilePublication,
) -> Result<Profile, &'static str> {
    let candidate = if let Some(persistence) = previous
        .and_then(Profile::as_local)
        .and_then(|local| local.persistence())
    {
        candidate
            .with_persistence(persistence.provider(), persistence.session_name())
            .map_err(|_| "Invalid original persistence.")?
    } else {
        candidate
    };
    candidate
        .with_local_tunnel_hosting(previous.and_then(binding).cloned())
        .and_then(|p| p.with_pending_profile_publication(Some(intent)))
        .map_err(|_| "Invalid pending profile.")
}

#[cfg(feature = "local-host-settings")]
fn with_pending_no_effect<T>(
    profile: &Profile,
    target: &super::desktop_remote_access::ShareTarget,
    retire: impl FnOnce() -> T,
) -> Result<Option<T>, &'static str> {
    let intent = publication_intent(profile).ok_or("No pending publication.")?;
    if publication_recipe_digest(profile)? != intent.recipe_digest() {
        return Err("The pending recipe changed.");
    }
    let source = target
        .source
        .as_ref()
        .ok_or("The exact connected source is unavailable.")?;
    let root = super::desktop_remote_access::Controller::state_root()
        .ok_or("Remote-access storage is unavailable.")?;
    let store = festerm_host_setup::lifecycle::Store::open(
        &root,
        festerm_host_setup::lifecycle::Origin::Desktop,
    )
    .map_err(|_| "Protected host identity is unavailable.")?;
    let sharing = festerm_host_setup::private_session_sharing::Sharing::current(&store, &root)
        .map_err(|_| "Protected host authority is unavailable.")?;
    sharing
        .with_profile_publication_no_effect(
            &intent
                .candidate()
                .installation()
                .to_owned()
                .try_into()
                .map_err(|_| "Invalid pending identity.")?,
            source,
            intent.source_digest(),
            retire,
        )
        .map_err(|_| "The exact publication outcome remains unknown.")
}

#[cfg(feature = "local-host-settings")]
fn with_confirmed_pending_publication<T>(
    profile: &Profile,
    reduction: bool,
    settle: impl FnOnce() -> T,
) -> Result<Option<T>, &'static str> {
    let intent = publication_intent(profile).ok_or("No pending publication.")?;
    if publication_recipe_digest(profile)? != intent.recipe_digest() {
        return Err("The pending recipe changed.");
    }
    let root = super::desktop_remote_access::Controller::state_root()
        .ok_or("Remote-access storage is unavailable.")?;
    let logical = intent
        .candidate()
        .installation()
        .to_owned()
        .try_into()
        .map_err(|_| "Invalid pending identity.")?;
    if catalog_observer_at(&root.join("daemon"))?
        .profile_status(&logical, intent.candidate().consent())
        .map_err(|_| "The pending catalog is unavailable.")?
        .is_none()
    {
        return Ok(None);
    }
    let store = festerm_host_setup::lifecycle::Store::open(
        &root,
        festerm_host_setup::lifecycle::Origin::Desktop,
    )
    .map_err(|_| "Protected host identity is unavailable.")?;
    let sharing = festerm_host_setup::private_session_sharing::Sharing::current(&store, &root)
        .map_err(|_| "Protected host authority is unavailable.")?;
    sharing
        .with_confirmed_profile_publication(
            &intent
                .candidate()
                .installation()
                .to_owned()
                .try_into()
                .map_err(|_| "Invalid pending identity.")?,
            intent.candidate().consent(),
            profile.identifier(),
            &catalog_recipe(profile)?,
            intent.source_digest(),
            reduction,
            settle,
        )
        .map_err(|_| "The exact pending association could not be settled.")
}

#[cfg(feature = "local-host-settings")]
fn confirmed_publication(profile: &Profile) -> Result<bool, String> {
    let pending = publication_intent(profile).ok_or("No publication intent.")?;
    if publication_recipe_digest(profile)? != pending.recipe_digest() {
        return Err("The pending publication recipe changed; no operation was replayed.".into());
    }
    let root = super::desktop_remote_access::Controller::state_root()
        .ok_or("Remote-access storage is unavailable.")?;
    let store = festerm_host_setup::lifecycle::Store::open(
        &root,
        festerm_host_setup::lifecycle::Origin::Desktop,
    )
    .map_err(|_| "Protected host identity is unavailable.")?;
    let sharing = festerm_host_setup::private_session_sharing::Sharing::current(&store, &root)
        .map_err(|_| "Protected host authority is unavailable.")?;
    sharing.confirmed_profile_publication(&pending.candidate().installation().to_owned().try_into().map_err(|_| "Invalid publication identity.")?, pending.candidate().consent(), profile.identifier(), &catalog_recipe(profile)?, pending.source_digest())
        .map_err(|_| "The exact pending publication could not be confirmed. Its original local route was retained.".into())
}

#[cfg(feature = "local-host-settings")]
fn publication_intent_is_current(path: Option<&Path>, expected: &Profile) -> bool {
    path.and_then(|path| Configuration::load_from_path(path).ok())
        .is_some_and(|configuration| configuration.profile(expected.identifier()) == Some(expected))
}

#[cfg(feature = "local-host-settings")]
impl ProfileExport {
    fn catalog_reconcile(
        tab: TabId,
        request: egui::Id,
        failed: FailedCatalogAttempt,
        root: PathBuf,
        context: &egui::Context,
    ) -> Self {
        let editor = screens::local_profile_save_owner(context, tab, request);
        let (sender, receiver) = mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let attempt = failed.clone();
        let wake = context.clone();
        let _thread = std::thread::spawn(move || {
            let result = run_catalog_reconcile(&root, &attempt, &worker_cancel);
            let _ = sender.send(ProfileCompletion::CatalogReconcile(result));
            wake.request_repaint();
        });
        Self {
            tab: Some(tab),
            request,
            target: None,
            profile: failed.profile.clone(),
            configuration_path: None,
            receiver,
            recovery: None,
            catalog: Some(CatalogOnly {
                previous: Some(failed.profile),
                expected: failed.expected,
                explicit_enable: false,
                reconcile: true,
                editor,
            }),
            recovery_owner: None,
            #[cfg(test)]
            recovery_thread: Some(_thread),
            cancel,
            next: None,
            reconcile_stale: false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn catalog_save(
        tab: TabId,
        request: egui::Id,
        profile: Profile,
        previous: Option<Profile>,
        expected: festerm_host_setup::lifecycle::Snapshot,
        root: PathBuf,
        explicit_enable: bool,
        writer: crate::configuration_startup::ProfilePublicationSaveHandle,
        configuration_path: Option<PathBuf>,
        context: &egui::Context,
    ) -> Self {
        let editor = screens::local_profile_save_owner(context, tab, request);
        let (sender, receiver) = mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let alive = writer.owner_liveness();
        let worker_alive = alive.clone();
        let worker_writer = writer.clone();
        let worker_cancel = cancel.clone();
        let candidate = profile.clone();
        let old = previous.clone();
        let scope = expected.clone();
        let wake = context.clone();
        let _thread = std::thread::spawn(move || {
            let result = run_catalog_save(
                &root,
                &scope,
                &candidate,
                old.as_ref(),
                explicit_enable,
                &worker_writer,
                &worker_cancel,
            );
            if sender
                .send(ProfileCompletion::Catalog(Box::new(result)))
                .is_err()
                || !worker_alive.load(std::sync::atomic::Ordering::Acquire)
            {
                worker_writer.orphan_commit(true);
            }
            wake.request_repaint();
        });
        Self {
            tab: Some(tab),
            request,
            target: None,
            profile,
            configuration_path,
            receiver,
            recovery: None,
            catalog: Some(CatalogOnly {
                previous,
                expected,
                explicit_enable,
                reconcile: false,
                editor,
            }),
            recovery_owner: Some(RecoveryOwner { alive, writer }),
            #[cfg(test)]
            recovery_thread: Some(_thread),
            cancel,
            next: None,
            reconcile_stale: false,
        }
    }

    fn start(
        tab: TabId,
        request: egui::Id,
        profile: Profile,
        target: super::desktop_remote_access::ShareTarget,
        configuration_path: Option<PathBuf>,
        context: &egui::Context,
        explicit_enable: bool,
    ) -> Self {
        let (sender, receiver) = mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_profile = if let Some(intent) = publication_intent(&profile) {
            profile
                .clone()
                .with_local_tunnel_hosting(Some(intent.candidate().clone()))
                .expect("validated publication candidate")
        } else {
            profile.clone()
        };
        let worker_target = target.clone();
        let captured_profile = profile.clone();
        let worker_path = configuration_path.clone();
        let worker_cancel = cancel.clone();
        let wake = context.clone();
        std::thread::spawn(move || {
            let outcome = sync_live_profile(
                &worker_profile,
                &worker_target,
                &worker_cancel,
                explicit_enable,
                || {
                    // Ordinary configuration can only deny, never grant native authority.
                    publication_intent_is_current(worker_path.as_deref(), &captured_profile)
                },
            );
            let _ = sender.send(ProfileCompletion::Export(outcome));
            wake.request_repaint();
        });
        Self {
            tab: Some(tab),
            request,
            target: Some(target),
            profile,
            configuration_path,
            receiver,
            recovery: None,
            catalog: None,
            recovery_owner: None,
            #[cfg(test)]
            recovery_thread: None,
            cancel,
            next: None,
            reconcile_stale: false,
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn recovery(
        tab: Option<TabId>,
        request: egui::Id,
        profile: Profile,
        target: Option<super::desktop_remote_access::ShareTarget>,
        action: RecoveryAction,
        path: Option<PathBuf>,
        writer: crate::configuration_startup::ProfilePublicationSaveHandle,
        context: &egui::Context,
        run: impl FnOnce(std::sync::Arc<std::sync::atomic::AtomicBool>) -> RecoveryResult
            + Send
            + 'static,
    ) -> Self {
        let (sender, receiver) = mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let wake = context.clone();
        let alive = writer.owner_liveness();
        let worker_alive = alive.clone();
        let worker_writer = writer.clone();
        let _thread = std::thread::spawn(move || {
            let failed = sender
                .send(ProfileCompletion::Recovery(Box::new(run(worker_cancel))))
                .is_err();
            if failed || !worker_alive.load(std::sync::atomic::Ordering::Acquire) {
                worker_writer.orphan_commit(true);
            }
            wake.request_repaint();
        });
        Self {
            tab,
            request,
            target,
            profile,
            configuration_path: path,
            receiver,
            recovery: Some(action),
            catalog: None,
            recovery_owner: Some(RecoveryOwner { alive, writer }),
            #[cfg(test)]
            recovery_thread: Some(_thread),
            cancel,
            next: None,
            reconcile_stale: false,
        }
    }
}

#[cfg(feature = "local-host-settings")]
fn run_catalog_save(
    root: &Path,
    expected: &festerm_host_setup::lifecycle::Snapshot,
    profile: &Profile,
    previous: Option<&Profile>,
    explicit_enable: bool,
    writer: &crate::configuration_startup::ProfilePublicationSaveHandle,
    cancel: &std::sync::atomic::AtomicBool,
) -> festerm_host_setup::local_profiles::CatalogSaveOutcome<
    Configuration,
    crate::configuration_startup::PublicationSaveError,
> {
    use crate::configuration_startup::{ConfigurationLoadFailure, PublicationSaveError};
    use festerm_host_setup::local_profiles::{
        register_catalog_with_save, CatalogRegistration, CatalogSaveOutcome, CatalogSaveRefusal,
        ConfigurationCommit, Error,
    };
    let metadata = match binding(profile) {
        Some(binding) => binding,
        None => return CatalogSaveOutcome::NoEffect(CatalogSaveRefusal::Policy(Error::Stale)),
    };
    let logical = match metadata.installation().to_owned().try_into() {
        Ok(logical) => logical,
        Err(_) => return CatalogSaveOutcome::NoEffect(CatalogSaveRefusal::Policy(Error::Stale)),
    };
    let recipe = match catalog_recipe(profile) {
        Ok(recipe) => recipe,
        Err(_) => return CatalogSaveOutcome::NoEffect(CatalogSaveRefusal::Policy(Error::Stale)),
    };
    register_catalog_with_save(
        root,
        CatalogRegistration {
            expected,
            logical: &logical,
            consent: metadata.consent(),
            name: profile.identifier(),
            recipe: &recipe,
            enabled: metadata.enabled(),
            explicit_enable,
        },
        cancel,
        || match writer.save_transition(previous, profile, cancel) {
            Ok(saved) => ConfigurationCommit::KnownSaved(saved),
            Err(
                error @ PublicationSaveError::Configuration(
                    ConfigurationLoadFailure::OutcomeUnknown
                    | ConfigurationLoadFailure::ReconciliationRequired,
                ),
            ) => ConfigurationCommit::Unknown(error),
            Err(error) => ConfigurationCommit::NoEffect(error),
        },
    )
}

#[cfg(feature = "local-host-settings")]
fn run_catalog_reconcile(
    root: &Path,
    failed: &FailedCatalogAttempt,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<
    festerm_sessiond::host_control::CatalogReconciliation,
    festerm_host_setup::local_profiles::Error,
> {
    use festerm_host_setup::local_profiles::{
        reconcile_catalog_registration, CatalogRegistration, Error,
    };
    let metadata = binding(&failed.profile).ok_or(Error::Stale)?;
    let logical = metadata
        .installation()
        .to_owned()
        .try_into()
        .map_err(|_| Error::Stale)?;
    let recipe = catalog_recipe(&failed.profile).map_err(|_| Error::Stale)?;
    reconcile_catalog_registration(
        root,
        CatalogRegistration {
            expected: &failed.expected,
            logical: &logical,
            consent: metadata.consent(),
            name: failed.profile.identifier(),
            recipe: &recipe,
            enabled: metadata.enabled(),
            explicit_enable: false,
        },
        &failed.prior,
        failed.error == festerm_sessiond::host_control::ControlError::Stale,
        cancel,
    )
}

#[cfg(feature = "local-host-settings")]
impl Drop for ProfileExport {
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Release);
        if let Some(owner) = &self.recovery_owner {
            owner
                .alive
                .store(false, std::sync::atomic::Ordering::Release);
            owner.writer.orphan_commit(false);
        }
    }
}

struct Pending {
    work: Work,
    receiver: mpsc::Receiver<Completion>,
    cancel: CancellationToken,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[derive(Default)]
pub(super) struct Controller {
    #[cfg(feature = "local-host-settings")]
    profile_export: Option<ProfileExport>,
    #[cfg(feature = "local-host-settings")]
    retryable_publication: Option<PendingProfilePublication>,
    #[cfg(feature = "local-host-settings")]
    catalog_failures: BTreeMap<String, FailedCatalogAttempt>,
    #[cfg(feature = "local-host-settings")]
    catalog_retries: BTreeMap<String, Profile>,
    #[cfg(all(test, feature = "local-host-settings"))]
    catalog_root_for_test: Option<PathBuf>,
    enabled: bool,
    master_access: Option<bool>,
    queue: VecDeque<Work>,
    pending: Option<Pending>,
    helpers: Option<staging::Helpers>,
    rows: BTreeMap<String, ManagedHostStatus>,
    errors: BTreeMap<String, String>,
    refresh: Option<Instant>,
    published: Option<Instant>,
    confirmation: Option<(String, LocalTunnelHosting, LocalHostAction)>,
    cleanup_confirmation: Option<LocalTunnelHosting>,
    focus_confirmation: bool,
    inventory: LocalInventory,
    inventory_pending: Option<mpsc::Receiver<LocalInventory>>,
    inventory_refreshed: Option<Instant>,
    inventory_updated: Option<Instant>,
    cleanup_initialized: bool,
}

fn binding(profile: &Profile) -> Option<&LocalTunnelHosting> {
    profile.as_local()?.tunnel_hosting()
}

fn validate_hosted_names(
    configuration: &Configuration,
    original_id: Option<&str>,
    candidate: &Profile,
    expose: bool,
) -> Result<(), &'static str> {
    configuration
        .validate_hosted_session_name(original_id, candidate, expose)
        .map_err(|_| "Dev Tunnel hosting requires a unique native persistent session name. Rename the conflicting session before saving.")
}

fn store(binding: &LocalTunnelHosting) -> io::Result<Store> {
    Store::open(
        &profile_hosting::installation_path(binding.installation())?,
        binding.installation(),
        false,
    )
}

#[cfg(feature = "local-host-settings")]
fn catalog_observer() -> Result<festerm_sessiond::host_control::SessionControl, &'static str> {
    let root = super::desktop_remote_access::Controller::state_root()
        .ok_or("Remote-access storage is unavailable on this system.")?
        .join("daemon");
    catalog_observer_at(&root)
}

#[cfg(feature = "local-host-settings")]
fn catalog_observer_at(
    root: &Path,
) -> Result<festerm_sessiond::host_control::SessionControl, &'static str> {
    festerm_sessiond::host_control::SessionControl::retained_namespace(root)
        .map_err(|_| "The protected remote profile catalog is unavailable.")
}

#[cfg(not(feature = "local-host-settings"))]
fn catalog_observer() -> Result<festerm_sessiond::host_control::SessionControl, &'static str> {
    Err("Computer-level local hosting is unavailable in this build.")
}

#[cfg(any(test, feature = "local-host-settings"))]
fn catalog_recipe(profile: &Profile) -> Result<festerm_host_protocol::Recipe, &'static str> {
    let local = profile.as_local().ok_or("Select a local profile.")?;
    let cwd = local
        .working_directory()
        .map(|path| {
            path.to_str()
                .map(str::to_owned)
                .ok_or("The profile working directory is not valid UTF-8.")
        })
        .transpose()?;
    Ok(festerm_host_protocol::Recipe {
        shell: Some(local.executable().to_owned()),
        args: local.arguments().to_vec(),
        cwd,
    })
}

fn catalog_status(
    profile: &Profile,
) -> Result<Option<(festerm_host_protocol::Epoch, bool)>, &'static str> {
    catalog_status_using(profile, catalog_observer)
}

#[cfg(feature = "local-host-settings")]
fn catalog_status_at(
    profile: &Profile,
    root: &Path,
) -> Result<Option<(festerm_host_protocol::Epoch, bool)>, &'static str> {
    catalog_status_using(profile, || catalog_observer_at(&root.join("daemon")))
}

fn catalog_status_using(
    profile: &Profile,
    observer: impl FnOnce() -> Result<festerm_sessiond::host_control::SessionControl, &'static str>,
) -> Result<Option<(festerm_host_protocol::Epoch, bool)>, &'static str> {
    let Some(binding) = binding(profile) else {
        return Ok(None);
    };
    let logical = binding
        .installation()
        .to_owned()
        .try_into()
        .map_err(|_| "The local profile identity is invalid.")?;
    observer()?
        .profile_status(&logical, binding.consent())
        .map_err(|_| "The protected remote profile catalog could not be verified.")
}

fn sync_saved_catalog(
    profile: &Profile,
    sync: impl FnOnce(&Profile, bool) -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    if let Some(binding) = binding(profile).filter(|binding| binding.is_catalog()) {
        sync(profile, binding.enabled())
    } else {
        Ok(())
    }
}

#[cfg(feature = "local-host-settings")]
fn sync_profile_catalog(profile: &Profile, enabled: bool) -> Result<(), &'static str> {
    let root = super::desktop_remote_access::Controller::state_root()
        .ok_or("Remote-access storage is unavailable.")?;
    sync_profile_catalog_at(profile, enabled, &root)
}

#[cfg(not(feature = "local-host-settings"))]
fn sync_profile_catalog(_profile: &Profile, _enabled: bool) -> Result<(), &'static str> {
    Err("Computer-level local hosting is unavailable in this build.")
}

#[cfg(feature = "local-host-settings")]
fn sync_profile_catalog_at(
    profile: &Profile,
    enabled: bool,
    root: &Path,
) -> Result<(), &'static str> {
    sync_profile_catalog_with_consent_at(
        profile,
        enabled,
        root,
        false,
        &std::sync::atomic::AtomicBool::new(false),
        || true,
    )
}

#[cfg(feature = "local-host-settings")]
fn sync_profile_catalog_with_consent_at(
    profile: &Profile,
    enabled: bool,
    root: &Path,
    explicit_enable: bool,
    cancel: &std::sync::atomic::AtomicBool,
    mut intent_is_current: impl FnMut() -> bool,
) -> Result<(), &'static str> {
    use festerm_host_setup::{
        lifecycle::{Origin, Store as HostStore},
        local_profiles::{
            register_catalog_with_save, CatalogRegistration, CatalogSaveOutcome,
            ConfigurationCommit,
        },
    };
    let store = HostStore::open(root, Origin::Desktop)
        .map_err(|_| "The protected local host identity could not be verified.")?;
    let expected = store
        .snapshot()
        .map_err(|_| "The protected local host identity could not be verified.")?;
    let metadata = binding(profile).ok_or("The profile has no remote-access identity.")?;
    let logical = metadata
        .installation()
        .to_owned()
        .try_into()
        .map_err(|_| "Invalid profile identity.")?;
    let recipe = catalog_recipe(profile)?;
    match register_catalog_with_save(
        root,
        CatalogRegistration {
            expected: &expected,
            logical: &logical,
            consent: metadata.consent(),
            name: profile.identifier(),
            recipe: &recipe,
            enabled,
            explicit_enable,
        },
        cancel,
        || {
            if enabled
                && (cancel.load(std::sync::atomic::Ordering::Acquire) || !intent_is_current())
            {
                ConfigurationCommit::NoEffect(())
            } else {
                ConfigurationCommit::<(), ()>::KnownSaved(())
            }
        },
    ) {
        CatalogSaveOutcome::KnownConfigCommit { catalog: Ok(_), .. } => Ok(()),
        _ => Err("The protected remote profile catalog could not be updated."),
    }
}

#[cfg(all(test, feature = "local-host-settings"))]
fn sync_profile_catalog_using(
    profile: &Profile,
    enabled: bool,
    catalog: impl FnOnce() -> Result<festerm_sessiond::host_control::SessionControl, &'static str>,
) -> Result<(), &'static str> {
    let binding = binding(profile).ok_or("The profile has no remote-access identity.")?;
    let logical = binding
        .installation()
        .to_owned()
        .try_into()
        .map_err(|_| "The local profile identity is invalid.")?;
    let recipe = catalog_recipe(profile)?;
    catalog()?
        .set_profile(
            logical,
            binding.consent(),
            profile.identifier(),
            recipe,
            enabled,
        )
        .map_err(|_| "The protected remote profile catalog could not be updated.")?;
    Ok(())
}

#[cfg(feature = "local-host-settings")]
fn same_export_source(
    captured: &super::desktop_remote_access::ShareTarget,
    current: &super::desktop_remote_access::ShareTarget,
) -> bool {
    // A successful profile rename can update its label independently of the
    // live tab. Publication authority is the exact source, never that label.
    captured.tab == current.tab
        && captured.lifecycle_generation == current.lifecycle_generation
        && captured.identity == current.identity
        && captured.source == current.source
}

#[cfg(feature = "local-host-settings")]
fn sync_live_profile(
    profile: &Profile,
    target: &super::desktop_remote_access::ShareTarget,
    cancel: &std::sync::atomic::AtomicBool,
    explicit_enable: bool,
    mut intent_is_current: impl FnMut() -> bool,
) -> Result<(), ExportError> {
    let binding = binding(profile).ok_or("The profile has no remote-access identity.")?;
    if binding.enabled()
        && (cancel.load(std::sync::atomic::Ordering::Acquire) || !intent_is_current())
    {
        return Err("Profile export was cancelled.".into());
    }
    let root = super::desktop_remote_access::Controller::state_root()
        .ok_or("Remote-access storage is unavailable.")?;
    let source = target
        .source
        .as_ref()
        .ok_or("This running shell does not support sharing. No replacement shell was started.")?;
    if let Some(result) = sync_catalog_owned_profile_at(
        profile,
        &root,
        source.runtime_root(),
        explicit_enable,
        cancel,
        &mut intent_is_current,
    ) {
        return result;
    }
    let store = festerm_host_setup::lifecycle::Store::open(
        &root,
        festerm_host_setup::lifecycle::Origin::Desktop,
    )
    .map_err(|_| "The protected host identity is unavailable.")?;
    let sharing = festerm_host_setup::private_session_sharing::Sharing::current(&store, &root)
        .map_err(|_| "The protected host authority is unavailable.")?;
    sharing.export_profile_diagnosed(source, &binding.installation().to_owned().try_into().map_err(|_| "Invalid profile identity.")?,
        binding.consent(), profile.identifier(), catalog_recipe(profile)?, binding.enabled(),
        || !binding.enabled() || (!cancel.load(std::sync::atomic::Ordering::Acquire) && intent_is_current()))
        .map(|_| ())
        .map_err(|failure| {
            // These finite enums contain no source paths, identities or credentials.
            tracing::warn!(stage = ?failure.stage, error = ?failure.error, "live profile export refused");
            ExportError { may_have_effect: failure.may_have_effect, message: if failure.error == festerm_host_setup::private_session_sharing::Error::Unsupported {
                "This running shell uses an older helper that cannot safely toggle profile export. It was retained without starting a replacement shell.".to_owned()
            } else {
                "The exact running shell could not be exported. Its original local route was retained.".to_owned()
            } }
        })
}

#[cfg(feature = "local-host-settings")]
fn sync_catalog_owned_profile_at(
    profile: &Profile,
    root: &Path,
    source_root: &Path,
    explicit_enable: bool,
    cancel: &std::sync::atomic::AtomicBool,
    intent_is_current: impl FnMut() -> bool,
) -> Option<Result<(), ExportError>> {
    if source_root != root.join("daemon") {
        return None;
    }
    Some((|| {
        if catalog_status_at(profile, root)
            .map_err(str::to_owned)?
            .is_none()
        {
            return Err("The running shell has no matching protected profile entry. No replacement shell was registered.".into());
        }
        sync_profile_catalog_with_consent_at(
            profile,
            binding(profile)
                .ok_or("The profile has no remote-access identity.")?
                .enabled(),
            root,
            explicit_enable,
            cancel,
            intent_is_current,
        )
        .map_err(ExportError::from)
    })())
}

#[cfg(feature = "local-host-settings")]
fn preflight_live_profile(
    target: &super::desktop_remote_access::ShareTarget,
) -> Result<(), &'static str> {
    let source = target.source.as_ref().ok_or(
        "This running shell does not support profile export. No profile change was saved.",
    )?;
    let root = super::desktop_remote_access::Controller::state_root()
        .ok_or("Remote-access storage is unavailable. No profile change was saved.")?;
    if source.runtime_root() != root.join("daemon") {
        // Protected local capability/registry reads only. No native exchange,
        // host setup, account prompt, adoption, or launch happens during Save.
        festerm_sessiond::native_binding::profile_fingerprint(source).map_err(|error| {
            if error.kind() == io::ErrorKind::Unsupported {
                "This running shell uses an older helper that cannot safely toggle profile export. No profile change was saved and no replacement shell was started."
            } else {
                "The exact running shell capability could not be verified. No profile change was saved and no replacement shell was started."
            }
        })?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum GrantReadFailure {
    Missing,
    ForeignConsent,
    Unavailable,
}

enum LocalProfileRoute {
    Catalog(festerm_host_protocol::Epoch, bool),
    Legacy(Box<Consent>),
}

#[cfg(feature = "local-host-settings")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CatalogConnectionRoute {
    Protected,
    RecoveredLocalOnly,
}

#[cfg(feature = "local-host-settings")]
fn catalog_connection_route(root: &Path) -> Result<CatalogConnectionRoute, String> {
    festerm_host_setup::profile_metadata_recovery::completed_without_remote_access(root)
        .map(|recovered| {
            if recovered {
                CatalogConnectionRoute::RecoveredLocalOnly
            } else {
                CatalogConnectionRoute::Protected
            }
        })
        .map_err(|_| {
            "The protected local host state could not be verified; no session was started.".into()
        })
}

fn select_local_route(
    binding: &LocalTunnelHosting,
    catalog: Result<Option<(festerm_host_protocol::Epoch, bool)>, &'static str>,
    legacy: impl FnOnce() -> Result<Consent, GrantReadFailure>,
) -> Result<LocalProfileRoute, String> {
    match catalog {
        Ok(Some((revision, enabled))) => Ok(LocalProfileRoute::Catalog(revision, enabled)),
        Err(_) => Err("The protected profile catalog could not be verified; no fallback shell was started.".into()),
        Ok(None) if binding.is_catalog() => Err("The protected profile catalog entry is missing; no fallback shell was started.".into()),
        Ok(None) => legacy().map(|grant|LocalProfileRoute::Legacy(Box::new(grant)))
            .map_err(|_|"Neither a protected catalog entry nor a verified legacy grant is available; no fallback shell was started.".into()),
    }
}

#[derive(Debug)]
pub(crate) enum ProfileConnectError {
    StartRequired,
    Failed(String),
}

impl From<String> for ProfileConnectError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

impl From<&str> for ProfileConnectError {
    fn from(message: &str) -> Self {
        Self::Failed(message.to_owned())
    }
}

impl std::fmt::Display for ProfileConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StartRequired => {
                f.write_str("Session stopped. Connect to start this saved profile.")
            }
            Self::Failed(message) => f.write_str(message),
        }
    }
}

#[cfg(feature = "local-host-settings")]
fn connect_catalog_profile(
    profile: &Profile,
    revision: festerm_host_protocol::Epoch,
    enabled: bool,
    size: festerm_session::TerminalSize,
    scrollback: usize,
    notifier: std::sync::Arc<dyn festerm_session::SessionEventNotifier>,
    allow_start: bool,
) -> Result<festerm_sessiond::PersistentSession, ProfileConnectError> {
    let binding = binding(profile).ok_or("profile_host.binding")?;
    let logical = binding
        .installation()
        .to_owned()
        .try_into()
        .map_err(|_| "profile_host.binding")?;
    let recipe = catalog_recipe(profile)?;
    let root = super::desktop_remote_access::Controller::state_root()
        .ok_or("Remote-access storage is unavailable on this system.")?;
    if catalog_connection_route(&root)? == CatalogConnectionRoute::RecoveredLocalOnly {
        let local = profile.as_local().ok_or("Select a local profile.")?;
        let persistence = local
            .persistence()
            .ok_or("This profile has no durable local session.")?;
        let native = crate::environment::with_corrected_local_path(local.to_local_profile());
        return connect_unbound_profile(
            persistence.session_name(),
            &native,
            size,
            scrollback,
            notifier,
            allow_start,
            None,
        )
        .map_err(Into::into);
    }
    let store = festerm_host_setup::lifecycle::Store::open(
        &root,
        festerm_host_setup::lifecycle::Origin::Desktop,
    )
    .map_err(|_| "The protected local host identity could not be verified.")?;
    let target = festerm_host_setup::local_profiles::ensure(
        &store,
        &root,
        festerm_host_setup::local_profiles::Request {
            logical: &logical,
            consent: binding.consent(),
            expected_revision: revision,
            expected_recipe: &recipe,
            expected_enabled: enabled,
            allow_start,
            size,
            scrollback_limit_bytes: scrollback,
        },
        &std::sync::atomic::AtomicBool::new(false),
    )
    .map_err(|error| match error {
        festerm_host_setup::local_profiles::Error::StartRequired => {
            ProfileConnectError::StartRequired
        }
        error => ProfileConnectError::Failed(error.to_string()),
    })?;
    let target = Target {
        runtime_root: target.runtime_root,
        name: target.identity.name,
        pid: target.identity.pid,
        generation: target.identity.created_at_unix_ms,
        endpoint: target.identity.endpoint,
    };
    attach_target(&target, notifier).map_err(Into::into)
}

#[cfg(not(feature = "local-host-settings"))]
fn connect_catalog_profile(
    _profile: &Profile,
    _revision: festerm_host_protocol::Epoch,
    _enabled: bool,
    _size: festerm_session::TerminalSize,
    _scrollback: usize,
    _notifier: std::sync::Arc<dyn festerm_session::SessionEventNotifier>,
    _allow_start: bool,
) -> Result<festerm_sessiond::PersistentSession, ProfileConnectError> {
    Err(
        "Computer-level local hosting is unavailable in this build. No fallback shell was started."
            .into(),
    )
}

fn grant(binding: &LocalTunnelHosting) -> Result<Consent, GrantReadFailure> {
    read_grant(binding, true)
}

fn grant_view(binding: &LocalTunnelHosting) -> Result<Consent, GrantReadFailure> {
    read_grant(binding, false)
}

fn read_grant(binding: &LocalTunnelHosting, wait: bool) -> Result<Consent, GrantReadFailure> {
    let grant = store(binding)
        .and_then(|store| if wait { store.read() } else { store.try_read() })
        .map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                GrantReadFailure::Missing
            } else {
                GrantReadFailure::Unavailable
            }
        })?;
    if grant.consent != binding.consent() {
        return Err(GrantReadFailure::ForeignConsent);
    }
    Ok(grant)
}

fn revocation_grant(
    read: Result<Consent, GrantReadFailure>,
) -> Result<Option<Consent>, &'static str> {
    match read {
        Ok(grant) => Ok(Some(grant)),
        Err(GrantReadFailure::Missing | GrantReadFailure::ForeignConsent) => Ok(None),
        Err(GrantReadFailure::Unavailable) => Err("Private hosting state could not be verified. No profile change was saved; retry before disabling or deleting it."),
    }
}

fn fingerprint(profile: &Profile) -> Result<String, &'static str> {
    native_and_fingerprint(profile).map(|(_, fingerprint)| fingerprint)
}

fn native_and_fingerprint(
    profile: &Profile,
) -> Result<(festerm_pty::LocalProfile, String), &'static str> {
    let local = profile.as_local().ok_or("Select a local profile.")?;
    let local = crate::environment::with_corrected_local_path(local.to_local_profile());
    let fingerprint = festerm_sessiond::spawn_fingerprint(&local).map_err(|_| {
        "Check the executable, working directory and effective PATH before enabling hosting."
    })?;
    Ok((local, fingerprint))
}

async fn worker_native_and_fingerprint(
    profile: &Profile,
) -> Result<(festerm_pty::LocalProfile, String), String> {
    let profile = profile.clone();
    tokio::task::spawn_blocking(move || native_and_fingerprint(&profile))
        .await
        .map_err(|_| "profile_host.local_environment".to_owned())?
        .map_err(|_| "profile_host.command_mismatch".to_owned())
}

fn selected(target: &Target) -> festerm_sessiond::NativeSessionIdentity {
    festerm_sessiond::NativeSessionIdentity {
        name: target.name.clone(),
        pid: target.pid,
        created_at_unix_ms: target.generation,
        endpoint: target.endpoint.clone(),
    }
}

fn deferred_restart(grant: &Consent) -> Option<&Target> {
    grant.hosted_launch.as_ref()?.legacy.as_ref()
}

fn legacy_session(name: &str) -> Result<Option<Target>, String> {
    let root = festerm_sessiond::runtime_root().map_err(|_| "profile_host.runtime_namespace")?;
    legacy_session_in(&root, name)
}

fn legacy_session_in(root: &Path, name: &str) -> Result<Option<Target>, String> {
    let sessions = festerm_sessiond::list_running_sessions_strict_in(root)
        .map_err(|_| "profile_host.restart_identity")?;
    Ok(sessions
        .into_iter()
        .find(|running| running.session.name == name)
        .map(|running| {
            let session = running.session;
            Target {
                runtime_root: root.to_owned(),
                name: session.name,
                pid: session.pid,
                generation: session.created_at_unix_ms,
                endpoint: session.endpoint,
            }
        }))
}

#[cfg(all(test, unix))]
fn initial_hosted_launch(name: &str) -> Result<HostedLaunch, &'static str> {
    let legacy =
        festerm_sessiond::runtime_root().map_err(|_| "Private hosting storage is unavailable.")?;
    let hosted =
        profile_hosting::hosted_runtime().map_err(|_| "Private hosting storage is unavailable.")?;
    verify_hosted_endpoint_capacity(&hosted)?;
    initial_hosted_launch_in(&legacy, hosted, name)
}

#[cfg(test)]
fn initial_hosted_launch_in(
    legacy: &Path,
    hosted: PathBuf,
    name: &str,
) -> Result<HostedLaunch, &'static str> {
    let _legacy_start = festerm_sessiond::lock_legacy_start_in(legacy, name).map_err(|_| {
        "Existing session startup could not be safely serialized. No hosting consent was saved; retry."
    })?;
    Ok(HostedLaunch {
        runtime_root: hosted,
        legacy: legacy_session_in(legacy, name).map_err(|_| {
            "Existing sessions could not be verified. No hosting consent was saved; retry."
        })?,
    })
}

#[cfg(all(test, unix))]
fn verify_hosted_endpoint_capacity(root: &Path) -> Result<(), &'static str> {
    let generation = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| "The system clock cannot be verified. No session was stopped.")?
        .as_millis()
        .checked_add(360_000)
        .ok_or("The system clock cannot be verified. No session was stopped.")?;
    let generation_bound = "9".repeat(generation.to_string().len() + 1);
    let endpoint = root.join(format!("{}-{generation_bound}.sock", u32::MAX));
    std::os::unix::net::SocketAddr::from_pathname(endpoint)
        .map(|_| ())
        .map_err(|_| "Private hosting storage is too long for a session socket. Use a shorter XDG_STATE_HOME and retry; no session was stopped.")
}

pub(crate) fn connect_profile(
    profile: &Profile,
    size: festerm_session::TerminalSize,
    scrollback: usize,
    notifier: std::sync::Arc<dyn festerm_session::SessionEventNotifier>,
    allow_start: bool,
) -> (
    Result<festerm_sessiond::PersistentSession, ProfileConnectError>,
    bool,
) {
    let mut bound = false;
    let result =
        connect_profile_inner(profile, size, scrollback, notifier, allow_start, &mut bound);
    (result, bound)
}

fn connect_profile_inner(
    profile: &Profile,
    size: festerm_session::TerminalSize,
    scrollback: usize,
    notifier: std::sync::Arc<dyn festerm_session::SessionEventNotifier>,
    allow_start: bool,
    bound: &mut bool,
) -> Result<festerm_sessiond::PersistentSession, ProfileConnectError> {
    let binding = binding(profile).ok_or("profile_host.binding")?;
    let local = profile.as_local().ok_or("profile_host.profile")?;
    let persistence = local.persistence().ok_or("profile_host.profile")?;
    let native = crate::environment::with_corrected_local_path(local.to_local_profile());
    let mut grant = match select_local_route(binding, catalog_status(profile), || grant(binding))? {
        LocalProfileRoute::Catalog(revision, enabled) => {
            // Local attachment never grants remote access or starts the HOST.
            return connect_catalog_profile(
                profile,
                revision,
                enabled,
                size,
                scrollback,
                notifier,
                allow_start,
            );
        }
        LocalProfileRoute::Legacy(grant) => *grant,
    };
    if binding.enabled() && grant.phase.allows_hosting() {
        validate_loaded_session_name(persistence.session_name(), &grant)?;
        if grant.hosted_launch.is_none() {
            if fingerprint(profile)? != grant.spawn_fingerprint {
                return Err("The hosted profile command changed; no session was attached.".into());
            }
            let target = grant.target.as_ref().ok_or(
                "The hosting grant has no recorded shell. Retry hosting before opening this profile.",
            )?;
            if !profile_hosting::accepts_runtime(&target.runtime_root)
                .map_err(|_| "profile_host.runtime_namespace")?
            {
                return Err(
                    "The recorded session runtime is unavailable; no session was attached.".into(),
                );
            }
            *bound = allow_start;
            return attach_target(target, notifier).map_err(Into::into);
        }
    }
    let launch = match (
        &grant.hosted_launch,
        binding.enabled() && grant.phase.allows_hosting(),
    ) {
        (Some(launch), true) => launch,
        _ => {
            return connect_unbound_profile(
                persistence.session_name(),
                &native,
                size,
                scrollback,
                notifier,
                allow_start,
                grant.target.as_ref(),
            )
            .map_err(Into::into)
        }
    };
    let root = launch.runtime_root.clone();
    let restart = deferred_restart(&grant).cloned();
    if !profile_hosting::accepts_hosted_runtime(&root)
        .map_err(|_| "profile_host.runtime_namespace")?
        || fingerprint(profile)? != grant.spawn_fingerprint
    {
        return Err(
            "The hosted profile command or runtime changed; no fallback shell was started.".into(),
        );
    }
    let _legacy_start = if allow_start && grant.target.is_none() {
        let legacy =
            festerm_sessiond::runtime_root().map_err(|_| "profile_host.runtime_namespace")?;
        Some(
            festerm_sessiond::lock_legacy_start_in(&legacy, &grant.session_name).map_err(|_| {
                "Existing session startup could not be safely verified; no replacement was started."
            })?,
        )
    } else {
        None
    };
    if let Some(expected) = deferred_restart(&grant) {
        if let Some(current) = legacy_session(&grant.session_name)? {
            if &current != expected {
                return Err(
                    "The legacy session was replaced; no session was attached or restarted.".into(),
                );
            }
            return attach_target(&current, notifier).map_err(Into::into);
        }
        if !allow_start {
            return Err(
                "Hosting is pending a manual session restart; restoration cannot start it.".into(),
            );
        }
        grant = store(binding)
            .and_then(|store| store.authorize_hosted_start(binding.consent(), expected))
            .map_err(|_| {
                "The old session has not definitively ended; no replacement was started."
            })?;
    }
    if !grant.phase.allows_hosting() {
        return Err("Hosting consent is not active; no replacement was started.".into());
    }
    if let Some(target) = &grant.target {
        *bound = allow_start;
        return attach_target(target, notifier).map_err(Into::into);
    }
    if !allow_start {
        return Err(
            "No hosted generation is recorded. Open the profile explicitly to complete hosting."
                .into(),
        );
    }
    if grant.target.is_none() && restart.is_none() {
        if let Some(legacy) = legacy_session(&grant.session_name)? {
            store(binding)
                .and_then(|store| store.defer_hosted_start(binding.consent(), legacy))
                .map_err(|_| "profile_host.stale_consent")?;
            return Err(MANUAL_RESTART_MESSAGE.into());
        }
    }
    let identity = festerm_sessiond::ensure_owned_detached_in(
        &root,
        festerm_sessiond::DetachedSessionRequest {
            name: persistence.session_name(),
            profile: &native,
            size,
            scrollback_limit_bytes: scrollback,
            launch_request: binding.consent(),
        },
    )
    .map_err(|error| error.to_string())?;
    let target = Target {
        runtime_root: root,
        name: identity.name,
        pid: identity.pid,
        generation: identity.created_at_unix_ms,
        endpoint: identity.endpoint,
    };
    store(binding)
        .and_then(|store| match restart {
            Some(expected) => {
                store.bind_restarted_target(binding.consent(), &expected, target.clone())
            }
            None => store.bind_target(binding.consent(), target.clone()),
        })
        .map_err(|_| "The hosting consent changed. The shell was retained without exposure.")?;
    *bound = true;
    attach_target(&target, notifier).map_err(Into::into)
}

fn validate_loaded_session_name(name: &str, grant: &Consent) -> Result<(), String> {
    if name != grant.session_name {
        return Err(
            "The hosted profile's persistent session name changed; no session was attached or started."
                .into(),
        );
    }
    Ok(())
}

fn attach_target(
    target: &Target,
    notifier: std::sync::Arc<dyn festerm_session::SessionEventNotifier>,
) -> Result<festerm_sessiond::PersistentSession, String> {
    attach_selected_target(target, notifier, false, None)
}

fn attach_selected_target(
    target: &Target,
    notifier: std::sync::Arc<dyn festerm_session::SessionEventNotifier>,
    takeover: bool,
    configuration_valid: Option<&std::sync::atomic::AtomicBool>,
) -> Result<festerm_sessiond::PersistentSession, String> {
    let running = festerm_sessiond::list_running_sessions_in(&target.runtime_root)
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|running| {
            let session = &running.session;
            session.name == target.name
                && session.pid == target.pid
                && session.created_at_unix_ms == target.generation
                && session.endpoint == target.endpoint
        })
        .ok_or(
            "The selected hosted generation is unavailable. No replacement shell was started.",
        )?;
    let connect = if takeover {
        festerm_sessiond::session_correlation_in(&target.runtime_root, &selected(target)).map_err(
            |_| "The selected session's exact generation could not be verified; no client was disconnected.",
        )?;
        festerm_sessiond::PersistentSession::take_over_once_in
    } else {
        festerm_sessiond::PersistentSession::resume_unattached_in
    };
    // Claim once against in-process configuration invalidation before connecting.
    if configuration_valid
        .is_some_and(|valid| !valid.swap(false, std::sync::atomic::Ordering::AcqRel))
    {
        return Err("The profile changed while connecting. No client was disconnected.".into());
    }
    connect(
        &running.session,
        &target.runtime_root,
        notifier,
    )
    .map_err(|error| {
        if takeover {
            error.to_string()
        } else {
            format!("{error} To disconnect an existing client explicitly, use Take over session in the profile editor.")
        }
    })
}

fn takeover_target(profile: &Profile, grant: &Consent) -> Result<Target, &'static str> {
    let binding = binding(profile).ok_or("The hosting binding changed. Open the profile again.")?;
    let persistence = profile
        .as_local()
        .and_then(|local| local.persistence())
        .ok_or("The profile changed. Open it again.")?;
    if !binding.enabled()
        || !grant.phase.allows_hosting()
        || grant.consent != binding.consent()
        || grant.session_name != persistence.session_name()
    {
        return Err("The hosting consent or profile changed. No client was disconnected.");
    }
    let target = if let Some(launch) = &grant.hosted_launch {
        if !profile_hosting::accepts_hosted_runtime(&launch.runtime_root)
            .map_err(|_| "The hosting runtime is unavailable.")?
        {
            return Err("The hosting runtime changed. No client was disconnected.");
        }
        match (&grant.target, &launch.legacy) {
            (Some(target), _) if target.runtime_root == launch.runtime_root => target,
            (None, Some(legacy))
                if legacy.runtime_root
                    == festerm_sessiond::runtime_root()
                        .map_err(|_| "The native runtime is unavailable.")? =>
            {
                legacy
            }
            _ => return Err("The recorded session changed. No client was disconnected."),
        }
    } else {
        grant
            .target
            .as_ref()
            .ok_or("No hosted session is recorded. No client was disconnected.")?
    };
    if target.name != persistence.session_name()
        || !profile_hosting::accepts_runtime(&target.runtime_root)
            .map_err(|_| "The native runtime is unavailable.")?
    {
        return Err("The recorded session changed. No client was disconnected.");
    }
    Ok(target.clone())
}

pub(crate) fn take_over_profile(
    profile: &Profile,
    expected: &Target,
    notifier: std::sync::Arc<dyn festerm_session::SessionEventNotifier>,
    configuration_valid: &std::sync::atomic::AtomicBool,
) -> Result<festerm_sessiond::PersistentSession, String> {
    let binding = binding(profile).ok_or("The hosting binding changed.")?;
    let approved = grant(binding).map_err(|_| "The hosting consent is unavailable.")?;
    if takeover_target(profile, &approved)? != *expected
        || fingerprint(profile)? != approved.spawn_fingerprint
    {
        return Err("The profile or selected session changed. No client was disconnected.".into());
    }
    let current = grant(binding).map_err(|_| "The hosting consent changed.")?;
    if takeover_target(profile, &current)? != *expected
        || current.spawn_fingerprint != approved.spawn_fingerprint
    {
        return Err(
            "The hosting consent or selected session changed. No client was disconnected.".into(),
        );
    }
    attach_selected_target(expected, notifier, true, Some(configuration_valid))
}

fn connect_unbound_profile(
    name: &str,
    profile: &festerm_pty::LocalProfile,
    size: festerm_session::TerminalSize,
    scrollback: usize,
    notifier: std::sync::Arc<dyn festerm_session::SessionEventNotifier>,
    allow_start: bool,
    recorded: Option<&Target>,
) -> Result<festerm_sessiond::PersistentSession, String> {
    let hosted = [
        profile_hosting::hosted_runtime().map_err(|_| "profile_host.runtime_namespace")?,
        profile_hosting::previous_hosted_runtime().map_err(|_| "profile_host.runtime_namespace")?,
    ];
    let legacy = festerm_sessiond::runtime_root().map_err(|_| "profile_host.runtime_namespace")?;
    if let Some(target) = recorded.filter(|target| target.name == name) {
        if !profile_hosting::accepts_runtime(&target.runtime_root)
            .map_err(|_| "profile_host.runtime_namespace")?
        {
            return Err(
                "The recorded session runtime is unavailable; no session was attached.".into(),
            );
        }
        let sessions = festerm_sessiond::list_running_sessions_strict_in(&target.runtime_root)
            .map_err(|error| error.to_string())?;
        if sessions.iter().any(|running| {
            let session = &running.session;
            session.name == target.name
                && session.pid == target.pid
                && session.created_at_unix_ms == target.generation
                && session.endpoint == target.endpoint
        }) {
            return attach_target(target, notifier);
        }
        if sessions
            .iter()
            .any(|running| running.session.name == target.name)
            || festerm_sessiond::process_alive(target.pid)
        {
            return Err("The recorded session changed or its exit is uncertain; no different session was attached.".into());
        }
    }
    if !allow_start {
        return Err("No recorded session is available. Restoration never attaches an unverified generation.".into());
    }
    if let Some((root, session)) = unbound_existing_session_in(&hosted, &legacy, name)? {
        return festerm_sessiond::PersistentSession::resume_unattached_in(
            &session, &root, notifier,
        )
        .map_err(|error| error.to_string());
    }
    festerm_sessiond::PersistentSession::start_unattached_with_notifier(
        name, profile, size, scrollback, notifier,
    )
    .map_err(|error| error.to_string())
}

fn unbound_existing_session_in(
    hosted: &[PathBuf],
    legacy: &Path,
    name: &str,
) -> Result<Option<(PathBuf, festerm_sessiond::UnattachedSession)>, String> {
    let legacy_sessions = festerm_sessiond::list_running_sessions_strict_in(legacy)
        .map_err(|_| "Session inventory is unavailable; no replacement was started.")?;
    if let Some(running) = legacy_sessions
        .into_iter()
        .find(|running| running.session.name == name)
    {
        return Ok(Some((legacy.to_owned(), running.session)));
    }
    for root in hosted {
        let sessions = festerm_sessiond::list_running_sessions_strict_in(root)
            .map_err(|_| "Session inventory is unavailable; no replacement was started.")?;
        if sessions.iter().any(|running| running.session.name == name) {
            return Err("An unverified hosted session already uses this name; no session was attached or started.".into());
        }
    }
    Ok(None)
}

impl Controller {
    pub(super) fn native() -> Self {
        Self {
            enabled: !cfg!(test),
            ..Self::default()
        }
    }

    fn enqueue(&mut self, work: Work) {
        let Some(binding) = work.binding() else {
            return;
        };
        let id = binding.installation().to_owned();
        if !work.fences_activation()
            && self.queue.iter().any(|queued| {
                queued.fences_activation()
                    && queued
                        .binding()
                        .is_some_and(|binding| binding.installation() == id)
            })
        {
            return;
        }

        if matches!(work, Work::Status(_))
            && self.queue.iter().any(|queued| {
                queued
                    .binding()
                    .is_some_and(|binding| binding.installation() == id)
            })
        {
            return;
        }
        self.published = None;
        if work.fences_activation() {
            if let Some(pending) = &self.pending {
                if pending
                    .work
                    .binding()
                    .is_some_and(|binding| binding.installation() == id)
                {
                    pending.cancel.cancel();
                }
            }
        } else if self.pending.as_ref().is_some_and(|pending| {
            pending
                .work
                .binding()
                .is_some_and(|pending| pending == binding)
                && pending.work.same_operation(&work)
        }) {
            return;
        }
        self.queue.retain(|queued| {
            queued
                .binding()
                .is_none_or(|binding| binding.installation() != id)
        });
        if self.queue.len() < QUEUE_LIMIT {
            self.errors.remove(&id);
            self.queue.push_back(work);
        } else {
            self.errors.insert(id, "profile_host.queue_full".into());
        }
    }

    #[cfg(feature = "local-host-settings")]
    pub(super) fn set_master_access(&mut self, configuration: &Configuration, enabled: bool) {
        self.master_access = Some(enabled);
        self.reconcile_master_access(configuration, enabled);
    }

    fn catalog_status_for_changes(
        &self,
        profile: &Profile,
    ) -> Result<Option<(festerm_host_protocol::Epoch, bool)>, &'static str> {
        #[cfg(all(test, feature = "local-host-settings"))]
        if let Some(root) = &self.catalog_root_for_test {
            return catalog_status_at(profile, root);
        }
        catalog_status(profile)
    }

    fn reduce_catalog_for_changes(&self, profile: &Profile) -> Result<(), &'static str> {
        #[cfg(all(test, feature = "local-host-settings"))]
        if let Some(root) = &self.catalog_root_for_test {
            return sync_profile_catalog_at(profile, false, root);
        }
        sync_profile_catalog(profile, false)
    }

    /// Called before configuration mutation, including writes that later fail.
    pub(super) fn fence_changes(
        &mut self,
        before: &Configuration,
        after: &Configuration,
    ) -> Result<(), &'static str> {
        for previous in before.profiles() {
            let Some(old) = binding(previous) else {
                continue;
            };
            if after
                .profiles()
                .iter()
                .any(|new| preserves_binding(previous, new))
            {
                continue;
            }
            let catalog = self.catalog_status_for_changes(previous)?;
            if old.enabled() && catalog.is_some() {
                self.reduce_catalog_for_changes(previous)?;
            }
            if old.is_catalog() || catalog.is_some() {
                continue;
            }
            if let Some(grant) = revocation_grant(grant(old))? {
                store(old)
                    .and_then(|store| store.revoke(&grant.consent))
                    .map_err(|_| {
                        "Exposure could not be revoked. Retry before changing this profile."
                    })?;
                self.enqueue(Work::Remove(old.clone()));
            }
        }
        Ok(())
    }

    fn prepare_with_catalog(
        &mut self,
        profile: Profile,
        previous: Option<&Profile>,
        expose: bool,
        explicit_enable: bool,
        _selected_account: Option<&str>,
        mut catalog: impl FnMut(
            &Profile,
        )
            -> Result<Option<(festerm_host_protocol::Epoch, bool)>, &'static str>,
    ) -> Result<(Profile, bool), &'static str> {
        if !self.enabled {
            return Err("Hosting is unavailable in this application context.");
        }
        if !expose {
            let metadata = if let Some(previous) = previous.filter(|_| {
                profile
                    .as_local()
                    .and_then(|local| local.persistence())
                    .is_some_and(|p| p.provider() == PersistenceProviderKind::FestermSessiond)
            }) {
                match binding(previous) {
                    Some(old) => match catalog(previous)? {
                        Some(_) => Some(LocalTunnelHosting::for_catalog(old.installation(),old.consent(),false).map_err(|_|"Invalid hosting metadata.")?),
                        None if old.is_catalog() => return Err("The protected profile catalog entry is missing. No replacement identity was created."),
                        None => Some(old.with_enabled(false)),
                    },
                    None => None,
                }
            } else {
                None
            };
            return profile
                .with_local_tunnel_hosting(metadata)
                .map(|profile| (profile, false))
                .map_err(|_| "Invalid local profile.");
        }
        let local = profile.as_local().ok_or("Select a local profile.")?;
        local
            .persistence()
            .filter(|persistence| {
                persistence.provider() == PersistenceProviderKind::FestermSessiond
            })
            .ok_or("Remote profile sharing requires the fesTerm session daemon.")?;
        if let Some(previous_profile) = previous {
            if let Some(existing) = binding(previous_profile) {
                match catalog(previous_profile)? {
                    Some((_, true)) => {
                        let metadata = LocalTunnelHosting::for_catalog(
                            existing.installation(),
                            existing.consent(),
                            true,
                        )
                        .map_err(|_| "Invalid hosting metadata.")?;
                        return profile
                            .with_local_tunnel_hosting(Some(metadata))
                            .map(|profile| (profile, false))
                            .map_err(|_| "Invalid hosting metadata.");
                    }
                    Some((_, false)) if explicit_enable => {
                        return profile
                            .with_local_tunnel_hosting(Some(
                                LocalTunnelHosting::for_catalog(
                                    existing.installation(),
                                    existing.consent(),
                                    true,
                                )
                                .map_err(|_| "Invalid hosting metadata.")?,
                            ))
                            .map(|profile| (profile, false))
                            .map_err(|_| "Invalid hosting metadata.");
                    }
                    Some((_, false)) => {
                        return Err("This profile is not currently registered for remote access. Turn sharing off and on, then Save to renew its local permission.");
                    }
                    None if existing.is_catalog() => {
                        return Err("The protected profile catalog entry is missing. No replacement identity was created.");
                    }
                    None if existing.enabled() => {
                        return Err("This is a legacy per-profile tunnel, not the computer-level remote host. Disable and Save it before enabling shared remote access.");
                    }
                    None => {}
                }
            }
        }
        if !explicit_enable {
            return Err("This profile is not authorized for remote access. Turn sharing off and on, then Save.");
        }
        let installation = uuid::Uuid::new_v4().to_string();
        let consent = uuid::Uuid::new_v4().to_string();
        let metadata = LocalTunnelHosting::for_catalog(installation, consent, true)
            .map_err(|_| "Invalid hosting metadata.")?;
        profile
            .with_local_tunnel_hosting(Some(metadata))
            .map(|profile| (profile, true))
            .map_err(|_| "Invalid hosting metadata.")
    }

    fn start_pending(&mut self, configuration: &Configuration, context: &egui::Context) {
        if self.pending.is_some() {
            return;
        }
        if self
            .queue
            .front()
            .is_some_and(|work| work.requires_host_access() && self.master_access != Some(true))
        {
            return;
        }
        let Some(work) = self.queue.pop_front() else {
            return;
        };
        if let Some(profile) = work.profile() {
            if configuration.profile(profile.identifier()) != Some(profile)
                || configuration
                    .validate_hosted_session_name(Some(profile.identifier()), profile, false)
                    .is_err()
            {
                if let Some(binding) = work.binding() {
                    self.errors.insert(
                        binding.installation().to_owned(),
                        "profile_host.profile_conflict".into(),
                    );
                }
                return;
            }
            if binding(profile).is_some_and(LocalTunnelHosting::is_catalog)
                || !matches!(catalog_status(profile), Ok(None))
            {
                return;
            }
        }
        let cancel = CancellationToken::new();
        let worker_cancel = cancel.clone();
        let context = context.clone();
        let helpers = self.helpers.clone();
        let worker_work = work.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        let _ = std::thread::Builder::new().name("profile-tunnel-hosting".into()).spawn(move || {
            let helpers = helpers.map(Ok).unwrap_or_else(staging::stage);
            let completion = match helpers {
                Ok(helpers) => {
                    let result = tokio::runtime::Builder::new_current_thread()
                        .enable_all().build()
                        .map_err(|_| "profile_host.runtime".to_owned())
                        .and_then(|runtime| runtime.block_on(async {
                            tokio::select! {
                                _ = worker_cancel.cancelled() => Err("profile_host.cancelled".into()),
                                _ = tokio::time::sleep(Duration::from_secs(360)) => Err("profile_host.timeout".into()),
                                result = execute(&helpers, worker_work, &worker_cancel) => result,
                            }
                        }));
                    (result, Some(helpers))
                }
                Err(error) => (Err(festerm_tunnel_bridge::worker_log::code(&error.to_string()).to_owned()), None),
            };
            let _ = sender.try_send(completion);
            context.request_repaint();
        });
        self.pending = Some(Pending {
            work,
            receiver,
            cancel,
        });
    }

    fn poll(
        &mut self,
        configuration: &Configuration,
        master_access: Option<bool>,
        context: &egui::Context,
    ) {
        if !self.enabled {
            return;
        }
        if let Some(pending) = &self.pending {
            if pending.work.profile().is_some_and(|profile| {
                configuration.profile(profile.identifier()) != Some(profile)
                    || configuration
                        .validate_hosted_session_name(Some(profile.identifier()), profile, false)
                        .is_err()
            }) {
                pending.cancel.cancel();
            }
        }
        if let Some(master_access) = master_access {
            if self.master_access != Some(master_access) {
                self.master_access = Some(master_access);
                self.reconcile_master_access(configuration, master_access);
            }
        }
        if self.master_access == Some(false) {
            self.queue.retain(|work| !work.requires_host_access());
        }
        self.poll_inventory(context);
        if let Some(pending) = &self.pending {
            let outcome = match pending.receiver.try_recv() {
                Ok(completion) => Some(completion),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some((Err("profile_host.worker_unavailable".into()), None))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if let Some((result, helpers)) = outcome {
                self.published = None;
                let pending = self.pending.take().expect("pending completion");
                if let Some(helpers) = helpers {
                    self.helpers = Some(helpers);
                }
                if let Some(binding) = pending
                    .work
                    .binding()
                    .filter(|binding| !pending.cancel.is_cancelled() && grant_view(binding).is_ok())
                {
                    let id = binding.installation().to_owned();
                    match result {
                        Ok(mut reply) if reply.version == 1 && reply.hosts.len() == 1 => {
                            let row = reply.hosts.pop().expect("one host");
                            if row.origin == Origin::DesktopProfile
                                && row.installation == id
                                && row.consent.as_deref() == Some(binding.consent())
                                && grant_view(binding).is_ok()
                            {
                                if let Some(error) = reply.error {
                                    self.errors.insert(id.clone(), error);
                                }
                                self.rows.insert(id, row);
                            }
                        }
                        Err(error) => {
                            self.rows.remove(&id);
                            self.errors.insert(id, error);
                        }
                        _ => {
                            self.rows.remove(&id);
                            self.errors.insert(id, "profile_host.reply_unknown".into());
                        }
                    }
                }
            }
        }
        if self
            .refresh
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(30))
        {
            self.refresh = Some(Instant::now());
            for metadata in configuration.profiles().iter().filter_map(binding) {
                if grant_view(metadata).is_ok_and(|grant| deferred_restart(&grant).is_none()) {
                    if self.master_access == Some(true)
                        && metadata.enabled()
                        && grant_view(metadata).is_ok_and(|grant| grant.phase.allows_hosting())
                    {
                        if let Some(profile) = configuration
                            .profiles()
                            .iter()
                            .find(|profile| binding(profile) == Some(metadata))
                        {
                            self.enqueue(Work::Ensure(
                                Box::new(profile.clone()),
                                configuration
                                    .interface_settings()
                                    .scrollback_limit()
                                    .bytes(),
                            ));
                        }
                    } else {
                        self.enqueue(Work::Status(metadata.clone()));
                    }
                }
            }
        }
        self.start_pending(configuration, context);
        self.publish(configuration, context);
        if self.pending.is_some() {
            context.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn reconcile_master_access(&mut self, configuration: &Configuration, enabled: bool) {
        let scrollback = configuration
            .interface_settings()
            .scrollback_limit()
            .bytes();
        for profile in configuration.profiles() {
            let Some(metadata) = binding(profile).filter(|metadata| metadata.enabled()) else {
                continue;
            };
            if metadata.is_catalog() || !matches!(catalog_status(profile), Ok(None)) {
                continue;
            }
            let Ok(grant) = grant_view(metadata) else {
                continue;
            };
            if enabled {
                if grant.phase.allows_hosting() || grant.phase == Phase::Suspended {
                    self.enqueue(Work::Ensure(Box::new(profile.clone()), scrollback));
                }
            } else if grant.phase.allows_hosting()
                || (grant.phase == Phase::Suspended && !grant.worker_stopped)
            {
                if grant.phase.allows_hosting()
                    && store(metadata)
                        .and_then(|store| store.suspend(metadata.consent()))
                        .is_err()
                {
                    self.errors.insert(
                        metadata.installation().to_owned(),
                        "profile_host.suspend_failed".into(),
                    );
                }
                self.enqueue(Work::Suspend(metadata.clone()));
            }
        }
    }

    fn queue_cleanup(&mut self) {
        for (id, grant) in self.inventory.entries.clone() {
            let Some(grant) = grant else { continue };
            if matches!(grant.phase, Phase::Revoking | Phase::CleanupPending) {
                if self.pending.as_ref().is_some_and(|pending| {
                    pending.work.is_removal()
                        && pending
                            .work
                            .binding()
                            .is_some_and(|binding| binding.installation() == id)
                }) {
                    continue;
                }
                if let Ok(binding) = LocalTunnelHosting::new(id, grant.consent, false) {
                    self.enqueue(Work::Remove(binding));
                }
            }
        }
    }

    fn poll_inventory(&mut self, context: &egui::Context) {
        if let Some(receiver) = &self.inventory_pending {
            match receiver.try_recv() {
                Ok(inventory) => {
                    self.inventory = inventory;
                    self.inventory_updated = Some(Instant::now());
                    self.inventory_pending = None;
                    self.published = None;
                    if !self.cleanup_initialized {
                        self.cleanup_initialized = true;
                        self.queue_cleanup();
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => self.inventory_pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.inventory_pending.is_none()
            && self
                .inventory_refreshed
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(5))
        {
            self.inventory_refreshed = Some(Instant::now());
            let (sender, receiver) = mpsc::sync_channel(1);
            let context = context.clone();
            let _ = std::thread::Builder::new()
                .name("profile-tunnel-inventory".into())
                .spawn(move || {
                    let _ = sender.try_send(local_inventory());
                    context.request_repaint();
                });
            self.inventory_pending = Some(receiver);
        }
    }

    fn publish(&mut self, configuration: &Configuration, context: &egui::Context) {
        if self
            .published
            .is_some_and(|at| at.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        self.published = Some(Instant::now());
        let mut views = BTreeMap::new();
        for profile in configuration.profiles() {
            let Some(binding) = binding(profile) else {
                continue;
            };
            match catalog_status(profile) {
                Ok(Some((_, enabled))) => {
                    views.insert(
                        profile.identifier().to_owned(),
                        screens::LocalHostView {
                            enabled: binding.enabled() && enabled,
                            message: if enabled {
                                "Registered in the protected remote profile catalog. This does not start a shell; computer-level remote access is controlled in Settings."
                            } else {
                                "This profile is not exposed remotely. Save an explicit enable to restore its catalog entry."
                            }
                            .into(),
                            ..Default::default()
                        },
                    );
                    continue;
                }
                Err(_) => {
                    views.insert(
                        profile.identifier().to_owned(),
                        screens::LocalHostView {
                            message: "The protected remote profile catalog is unavailable. Exposure is unknown, not disabled."
                                .into(),
                            ..Default::default()
                        },
                    );
                    continue;
                }
                Ok(None) if binding.is_catalog() => {
                    views.insert(profile.identifier().to_owned(),screens::LocalHostView {
                        message:"The protected profile catalog entry is missing. No legacy tunnel or fallback shell will be started.".into(),
                        ..Default::default()
                    });
                    continue;
                }
                Ok(None) => {}
            }
            let grant = match grant_view(binding) {
                Ok(grant) => grant,
                Err(failure) => {
                    views.insert(
                    profile.identifier().to_owned(),
                    screens::LocalHostView {
                        message: if failure == GrantReadFailure::Unavailable {
                            "Private hosting state is unavailable. Exposure is unknown, not disabled; retry when it can be verified."
                        } else {
                            "Not registered for remote access. Enable sharing and Save to add this profile."
                        }.into(),
                        ..Default::default()
                    },
                );
                    continue;
                }
            };
            let row = self
                .rows
                .get(binding.installation())
                .filter(|row| row.consent.as_deref() == Some(binding.consent()));
            let busy = self.pending.as_ref().is_some_and(|pending| {
                pending
                    .work
                    .binding()
                    .is_some_and(|pending| pending.installation() == binding.installation())
            });
            let mut view = screens::LocalHostView {
                legacy: true,
                enabled: binding.enabled()
                    && (grant.phase.allows_hosting()
                        || matches!(grant.phase, Phase::Prepared | Phase::CloudMissing)),
                busy,
                login_busy: busy
                    && self
                        .pending
                        .as_ref()
                        .is_some_and(|pending| matches!(pending.work, Work::Login(_))),
                sign_in: grant.failure == Some(Failure::SignInRequired),
                recreate: grant.phase == Phase::CloudMissing,
                new_shell: grant.failure == Some(Failure::NewShellApprovalRequired),
                takeover: takeover_target(profile, &grant).is_ok(),
                message: phase_message(&grant).into(),
                ..Default::default()
            };
            if let Some(code) = self.errors.get(binding.installation()) {
                view.message = failure_message(code).into();
            }
            if grant.phase == Phase::Exposed {
                view.share = row
                    .filter(|row| row.phase == Phase::Exposed && row.failure.is_none())
                    .and_then(|row| row.destination.as_ref())
                    .and_then(|destination| serde_json::to_string_pretty(destination).ok());
                if view.share.is_none()
                    && grant.failure.is_none()
                    && !self.errors.contains_key(binding.installation())
                {
                    view.message =
                        "Checking service readiness. Connection details are not yet verified."
                            .into();
                }
            }
            if configuration
                .validate_hosted_session_name(Some(profile.identifier()), profile, false)
                .is_err()
            {
                view.message = failure_message("profile_host.profile_conflict").into();
                view.share = None;
                view.takeover = false;
            }
            views.insert(profile.identifier().to_owned(), view);
        }
        let mut cleanup = BTreeMap::new();
        for (installation, grant) in &self.inventory.entries {
            let Some(grant) = grant else {
                cleanup.insert(installation.clone(), screens::LocalHostView {
                    message: "Unknown local hosting state. Automatic deletion is refused; retain this record for diagnosis.".into(),
                    busy: true,
                    ..Default::default()
                });
                continue;
            };
            let unreferenced = unreferenced_active(configuration, installation, grant);
            if !unreferenced && !matches!(grant.phase, Phase::Revoking | Phase::CleanupPending) {
                continue;
            }
            let busy = self.pending.as_ref().is_some_and(|pending| {
                pending
                    .work
                    .binding()
                    .is_some_and(|binding| binding.installation() == installation)
            });
            cleanup.insert(
                installation.clone(),
                screens::LocalHostView {
                    message: if unreferenced {
                        format!("May belong to another fesTerm configuration. {} No adoption or teardown occurs without explicit confirmation.", phase_message(grant))
                    } else { self
                        .errors
                        .get(installation)
                        .map(|code| failure_message(code))
                        .unwrap_or_else(|| phase_message(grant))
                        .into() },
                    busy,
                    login_busy: busy
                        && self
                            .pending
                            .as_ref()
                            .is_some_and(|pending| matches!(pending.work, Work::Login(_))),
                    sign_in: !unreferenced && grant.failure == Some(Failure::SignInRequired),
                    unreferenced,
                    ..Default::default()
                },
            );
        }
        if self.inventory.truncated {
            cleanup.insert("Inventory truncated".into(), screens::LocalHostView {
                message: "Inventory incomplete: at most 1000 local records are displayed, and busy storage may shorten the scan. Other records were not inspected or modified.".into(),
                busy: true,
                ..Default::default()
            });
        }
        if self
            .inventory_updated
            .is_none_or(|at| at.elapsed() >= Duration::from_secs(30))
        {
            cleanup.insert("Inventory not refreshed".into(), screens::LocalHostView {
                message: "Local inventory has not been refreshed yet; cached rows may be stale. Destructive actions revalidate protected ownership rather than trusting this display.".into(),
                busy: true,
                ..Default::default()
            });
        }
        screens::set_local_host_views(context, views, cleanup);
    }
}

#[derive(Default)]
struct LocalInventory {
    entries: Vec<(String, Option<Consent>)>,
    truncated: bool,
}

impl LocalInventory {
    fn cloud_grant(&self, locator: &str) -> Result<Option<(&str, &Consent)>, &'static str> {
        for (installation, grant) in &self.entries {
            if let Some(grant) = grant
                .as_ref()
                .filter(|grant| cloud_candidate(grant, locator))
            {
                return Ok(Some((installation, grant)));
            }
        }
        if self.truncated || self.entries.iter().any(|(_, grant)| grant.is_none()) {
            return Err("Local tunnel ownership could not be fully verified; deletion was refused. Resolve the unknown local hosting records first.");
        }
        Ok(None)
    }
}

fn local_inventory() -> LocalInventory {
    let Ok(namespace) = profile_hosting::namespace() else {
        return LocalInventory {
            truncated: true,
            ..Default::default()
        };
    };
    let entries = match std::fs::read_dir(namespace.join("installations")) {
        Ok(entries) => entries,
        Err(error) => {
            return LocalInventory {
                truncated: error.kind() != io::ErrorKind::NotFound,
                ..Default::default()
            }
        }
    };
    let mut inventory = LocalInventory::default();
    let started = Instant::now();
    for (index, entry) in entries.enumerate() {
        if index == 1000 || started.elapsed() >= Duration::from_secs(5) {
            inventory.truncated = true;
            break;
        }
        let Ok(entry) = entry else {
            inventory.truncated = true;
            continue;
        };
        let Some(id) = entry.file_name().to_str().map(str::to_owned) else {
            inventory.truncated = true;
            continue;
        };
        let Ok(path) = profile_hosting::installation_path(&id) else {
            inventory.truncated = true;
            continue;
        };
        let grant = Store::open(&path, &id, false)
            .and_then(|store| store.read())
            .ok();
        inventory.entries.push((id, grant));
    }
    inventory
}

fn references_grant(configuration: &Configuration, installation: &str, consent: &str) -> bool {
    configuration
        .profiles()
        .iter()
        .filter_map(binding)
        .any(|binding| binding.installation() == installation && binding.consent() == consent)
}

fn unreferenced_active(configuration: &Configuration, installation: &str, grant: &Consent) -> bool {
    (grant.phase.allows_hosting() || grant.phase == Phase::Prepared)
        && !references_grant(configuration, installation, &grant.consent)
}

fn cloud_candidate(grant: &Consent, locator: &str) -> bool {
    let Some((name, cluster)) = locator.split_once('.') else {
        return false;
    };
    if cluster.is_empty() || cluster.contains('.') {
        return false;
    }
    match &grant.cloud {
        Some(cloud) => cloud.qualified_id == locator,
        None => grant
            .cloud_reservation
            .as_ref()
            .is_some_and(|reservation| name == reservation.name),
    }
}

fn preserves_binding(previous: &Profile, next: &Profile) -> bool {
    let (Some(previous), Some(next)) = (binding(previous), binding(next)) else {
        return false;
    };
    previous.installation() == next.installation()
        && previous.consent() == next.consent()
        && previous.enabled() == next.enabled()
}

fn phase_message(grant: &Consent) -> &'static str {
    if grant.creation_pending && grant.creation_submitted {
        return "Cloud creation was submitted but is unconfirmed. Retry only reconciles this reservation. Disable/Save and explicitly re-enable to request a separate tunnel; this old reservation stays tracked for cleanup.";
    }
    match grant.failure {
        Some(Failure::SignInRequired) => return "Sign-in required. Use the recorded GitHub account. Changing the shared CLI sign-in may interrupt older script hosts in custom state directories.",
        Some(Failure::NewShellApprovalRequired) => return "New shell approval required. Retry cannot replace the recorded persistent shell.",
        Some(Failure::CommandMismatch) => return "The persistent command could not be verified. No running shell was replaced.",
        Some(Failure::CreationUncertain) => return "Creation outcome uncertain. Cleanup remains tracked; Retry only looks for the reserved owned tunnel.",
        Some(Failure::HelperUnavailable) => return "Hosting helpers are unavailable. Install a complete signed fesTerm build, then Retry.",
        Some(Failure::RestartRequired) => return MANUAL_RESTART_MESSAGE,
        _ => {}
    }
    match grant.phase {
        Phase::Prepared => "Prepared, not exposed. Save again to authorize starting.",
        Phase::Requested | Phase::Provisioning => "Starting. Connection details appear only after verified readiness.",
        Phase::Exposed => "Exposed. Closing the tab or app does not disable this service.",
        Phase::Suspended => "Paused by computer-level remote access. The cloud tunnel and profile consent are retained.",
        Phase::Revoking => "Stopping exposure. The persistent shell is retained.",
        Phase::CleanupPending => "Local exposure stopped; cloud cleanup is pending. Sign in with the recorded account and Retry.",
        Phase::Revoked => "Exposure revoked. A new explicit enable is required.",
        Phase::CloudMissing => "The recorded cloud tunnel is missing. Recreate requires separate approval and never starts another shell.",
    }
}

fn failure_message(code: &str) -> &'static str {
    match code {
        "profile_host.restart_required" => MANUAL_RESTART_MESSAGE,
        "profile_host.cancelled" => "Sign-in or the pending operation was cancelled. Saved consent was not renewed.",
        "profile_host.new_shell_approval_required" => "New shell approval required. Retry cannot replace a dead or uncertain shell.",
        "profile_host.signature_required" | "profile_host.package_location" => "Install a complete signed fesTerm build with its tunnel helpers, then Retry.",
        "profile_host.archive_pin_mismatch" | "profile_host.cli_pin_mismatch" | "profile_host.cached_helper_mismatch" => "Hosting helper verification failed. Existing services were not replaced; reinstall the reviewed release.",
        "profile_host.download_failed" | "profile_host.download_unavailable" => "The pinned Dev Tunnel CLI could not be downloaded. Check connectivity, then Retry.",
        "profile_host.command_mismatch" => "The exact persistent command could not be verified. Disable exposure before changing its command or session name.",
        "profile_host.account_recovery" => "Sign-in could not be verified or conflicts with another known host. A completed browser login may have changed the shared account; restore the recorded account before retrying.",
        "profile_host.profile_conflict" => "This profile changed or shares a native session name with a hosted profile. Resolve the conflict before opening or starting hosting.",
        "profile_host.missing_installation" => "Cleanup is blocked: the protected installation receipt is missing, so fesTerm cannot verify that the recorded hosting service stopped. Keep the cleanup record; restore the matching installation receipt from a trusted backup or seek manual recovery. Browser sign-in cannot repair this local state. Persistent shells were not stopped.",
        "profile_host.installation_identity" | "profile_host.installation_mismatch" | "setup.managed_state_decode" | "profile_host.consent_decode" | "profile_host.consent_identity" => "Protected local hosting records are unreadable or do not match this installation. Keep the cleanup record and recover the exact original receipts from a trusted backup or seek manual recovery. Browser sign-in cannot repair local ownership evidence.",
        "profile_host.operation_busy" => "Another hosting operation is still running. Wait for it to finish, then Retry cleanup. The protected cleanup record is retained.",
        "profile_host.worker_still_running" => "The hosting worker has not stopped. Cleanup remains tracked; wait, then Retry. Do not stop the persistent shell or delete the protected cleanup record.",
        "profile_host.cloud_identity" => "The cloud resource could not be matched to the protected ownership record. No unverified resource was deleted. Keep the cleanup record and resolve the exact recorded tunnel identity before retrying.",
        _ => "Hosting could not complete. The protected operation is retained; check the saved profile and Retry. Cleanup may require browser sign-in.",
    }
}

async fn capture(
    mut command: tokio::process::Command,
    deadline: Duration,
) -> Result<Zeroizing<Vec<u8>>, String> {
    command
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let mut child = command
        .spawn()
        .map_err(|_| "profile_host.helper_unavailable".to_owned())?;
    capture_child(&mut child, deadline).await
}

async fn capture_child(
    child: &mut tokio::process::Child,
    deadline: Duration,
) -> Result<Zeroizing<Vec<u8>>, String> {
    let stdout = child.stdout.take().ok_or("profile_host.helper_output")?;
    let stderr = child.stderr.take().ok_or("profile_host.helper_output")?;
    async fn drain(reader: impl tokio::io::AsyncRead + Unpin) -> io::Result<Zeroizing<Vec<u8>>> {
        let mut bytes = Zeroizing::new(Vec::with_capacity(1024 * 1024 + 1));
        reader.take(1024 * 1024 + 1).read_to_end(&mut bytes).await?;
        if bytes.len() > 1024 * 1024 {
            return Err(io::Error::other("profile_host.helper_output"));
        }
        Ok(bytes)
    }
    let result = tokio::time::timeout(deadline, async {
        let (stdout, _stderr, status) =
            tokio::try_join!(drain(stdout), drain(stderr), child.wait())?;
        if !status.success() {
            return Err(io::Error::other("profile_host.helper_failed"));
        }
        Ok(stdout)
    })
    .await;
    result
        .map_err(|_| "profile_host.timeout".to_owned())?
        .map_err(|_| "profile_host.helper_failed".to_owned())
}

async fn execute(
    helpers: &staging::Helpers,
    work: Work,
    cancel: &CancellationToken,
) -> Result<ManagementReply, String> {
    execute_in(helpers, work, cancel, None).await
}

async fn execute_in(
    helpers: &staging::Helpers,
    work: Work,
    cancel: &CancellationToken,
    restart: Option<Target>,
) -> Result<ManagementReply, String> {
    let operation = match work {
        Work::FreshAfterExit(profile, scrollback, expected) => {
            return Box::pin(execute_in(
                helpers,
                Work::Ensure(profile, scrollback),
                cancel,
                Some(expected),
            ))
            .await;
        }
        Work::Login(next) => {
            let binding = next.binding().ok_or("profile_host.binding")?;
            let grant = grant(binding).map_err(|_| "profile_host.binding")?;
            if grant.failure != Some(Failure::SignInRequired) {
                return Err("profile_host.sign_in_not_required".into());
            }
            let expected = grant
                .selected_account
                .or_else(|| {
                    grant
                        .cloud_reservation
                        .map(|reservation| reservation.account)
                })
                .ok_or("profile_host.account_recovery")?;
            account::recover(helpers, expected)
                .await
                .map_err(|_| "profile_host.account_recovery")?;
            return Box::pin(execute(helpers, *next, cancel)).await;
        }
        Work::Ensure(profile, scrollback) => {
            let binding = binding(&profile).ok_or("profile_host.binding")?;
            let store = store(binding).map_err(|_| "profile_host.binding")?;
            let mut grant = grant(binding).map_err(|_| "profile_host.binding")?;
            if grant.phase == Phase::Suspended {
                grant = store
                    .resume(binding.consent())
                    .map_err(|_| "profile_host.resume_failed")?;
            }
            if !grant.phase.allows_hosting() {
                return Err("profile_host.consent_not_active".into());
            }
            if deferred_restart(&grant) != restart.as_ref() {
                return Err("profile_host.restart_required".into());
            }
            let local = profile.as_local().ok_or("profile_host.profile")?;
            let persistence = local.persistence().ok_or("profile_host.profile")?;
            let (native_profile, fingerprint) = worker_native_and_fingerprint(&profile).await?;
            if persistence.session_name() != grant.session_name
                || fingerprint != grant.spawn_fingerprint
            {
                let _ = store.report_failure(binding.consent(), Failure::CommandMismatch);
                return Err("profile_host.command_mismatch".into());
            }
            let _legacy_start = if grant.hosted_launch.is_some() && grant.target.is_none() {
                let legacy = festerm_sessiond::runtime_root()
                    .map_err(|_| "profile_host.runtime_namespace")?;
                Some(
                    festerm_sessiond::lock_legacy_start_in(&legacy, &grant.session_name)
                        .map_err(|_| "profile_host.restart_required")?,
                )
            } else {
                None
            };
            if let Some(expected) = &restart {
                store
                    .authorize_hosted_start(binding.consent(), expected)
                    .map_err(|_| "profile_host.restart_required")?;
            }
            let target = if let Some(target) = grant.target {
                if festerm_sessiond::session_correlation_in(
                    &target.runtime_root,
                    &selected(&target),
                )
                .is_err()
                {
                    let _ =
                        store.report_failure(binding.consent(), Failure::NewShellApprovalRequired);
                    return Err("profile_host.new_shell_approval_required".into());
                }
                target
            } else {
                let root = grant
                    .hosted_launch
                    .as_ref()
                    .map(|launch| Ok(launch.runtime_root.clone()))
                    .unwrap_or_else(festerm_sessiond::runtime_root)
                    .map_err(|_| "profile_host.runtime_namespace")?;
                if grant.hosted_launch.is_some() && restart.is_none() {
                    if let Some(legacy) = legacy_session(&grant.session_name)? {
                        store
                            .defer_hosted_start(binding.consent(), legacy)
                            .map_err(|_| "profile_host.stale_consent")?;
                        return Err("profile_host.restart_required".into());
                    }
                }
                let request = festerm_sessiond::DetachedSessionRequest {
                    name: persistence.session_name(),
                    profile: &native_profile,
                    size: festerm_session::TerminalSize::new(80, 24)
                        .expect("default terminal dimensions"),
                    scrollback_limit_bytes: scrollback,
                    launch_request: binding.consent(),
                };
                let identity = if grant.hosted_launch.is_some() {
                    festerm_sessiond::ensure_owned_detached_in(&root, request)
                } else {
                    festerm_sessiond::ensure_detached_in(&root, request)
                }
                .map_err(|_| {
                    let _ =
                        store.report_failure(binding.consent(), Failure::NewShellApprovalRequired);
                    "profile_host.new_shell_approval_required"
                })?;
                Target {
                    runtime_root: root,
                    name: identity.name,
                    pid: identity.pid,
                    generation: identity.created_at_unix_ms,
                    endpoint: identity.endpoint,
                }
            };
            match restart {
                Some(expected) => {
                    store.bind_restarted_target(binding.consent(), &expected, target.clone())
                }
                None => store.bind_target(binding.consent(), target.clone()),
            }
            .map_err(|_| "profile_host.stale_consent")?;
            ManagementOperation::BindExisting(Box::new(BindExistingRequest {
                installation: binding.installation().to_owned(),
                consent: binding.consent().to_owned(),
                cli: helpers.cli.clone(),
                target,
                spawn_fingerprint: grant.spawn_fingerprint,
                description: profile.identifier().chars().take(100).collect(),
                upgrade: true,
            }))
        }
        Work::Remove(binding) => ManagementOperation::Remove {
            installation: binding.installation().to_owned(),
            consent: Some(binding.consent().to_owned()),
        },
        Work::Suspend(binding) => ManagementOperation::Suspend {
            installation: binding.installation().to_owned(),
            consent: binding.consent().to_owned(),
        },
        Work::Status(binding) => ManagementOperation::Status {
            installation: binding.installation().to_owned(),
        },
    };
    request_management(helpers, operation, cancel).await
}

async fn request_management(
    helpers: &staging::Helpers,
    operation: ManagementOperation,
    cancel: &CancellationToken,
) -> Result<ManagementReply, String> {
    if cancel.is_cancelled() {
        return Err("profile_host.cancelled".into());
    }
    let root = profile_hosting::namespace()
        .map_err(|_| "profile_host.runtime_namespace")?
        .join("requests");
    let directory = setup_storage::private_directory(&root, false)
        .map_err(|_| "profile_host.request_storage")?;
    let name = format!("{}.json", uuid::Uuid::new_v4());
    let request = ManagementRequest {
        version: 2,
        operation,
    };
    let bytes = serde_json::to_vec(&request).map_err(|_| "profile_host.request_encode")?;
    if bytes.len() > 64 * 1024 {
        return Err("profile_host.request_size".into());
    }
    setup_storage::replace_private(&directory, Path::new(&name), &bytes)
        .map_err(|_| "profile_host.request_storage")?;
    struct RequestFile(PathBuf);
    impl Drop for RequestFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let path = RequestFile(root.join(name));
    let mut command = tokio::process::Command::new(&helpers.setup);
    command
        .arg("--profile-host")
        .arg("--request-json")
        .arg(&path.0);
    let output = capture(command, Duration::from_secs(180)).await;
    serde_json::from_slice(&output?).map_err(|_| "profile_host.reply_unknown".into())
}

pub(super) fn revoke_cloud_browser_host(
    account: u64,
    locator: &str,
    cancel: &CancellationToken,
) -> Result<Option<LocalTunnelHosting>, &'static str> {
    let inventory = local_inventory();
    if let Some((installation, grant)) = inventory.cloud_grant(locator)? {
        if grant
            .cloud_reservation
            .as_ref()
            .is_none_or(|reservation| reservation.account != account.to_string())
        {
            return Err("The local host's recorded account does not match this browser. Use its recorded account to clean it up.");
        }
        let binding = LocalTunnelHosting::new(installation, &grant.consent, false)
            .map_err(|_| "The local hosting record could not be verified.")?;
        if cancel.is_cancelled() {
            return Err("Deletion was cancelled before local revocation.");
        }
        store(&binding)
            .and_then(|store| store.revoke(binding.consent()))
            .map_err(|_| "Local exposure could not be revoked; deletion was refused.")?;
        return Ok(Some(binding));
    }
    Ok(None)
}

impl FesTermApp {
    #[cfg(feature = "local-host-settings")]
    fn start_profile_recovery(
        &mut self,
        tab: Option<TabId>,
        request: egui::Id,
        original: Profile,
        action: RecoveryAction,
        target: Option<super::desktop_remote_access::ShareTarget>,
        context: &egui::Context,
    ) {
        if let Some(pending) = &self.local_hosting.profile_export {
            pending
                .cancel
                .store(true, std::sync::atomic::Ordering::Release);
            if let Some(tab) = tab {
                screens::report_local_profile_save_outcome(
                    context,
                    tab,
                    request,
                    Err("A profile operation is still pending; cancellation was requested.".into()),
                );
            }
            return;
        }
        let writer = self
            .configuration_reloader
            .profile_publication_save_handle();
        let path = self.configuration_reloader.profile_publication_path();
        let worker_profile = original.clone();
        let worker_target = target.clone();
        let worker_action = action.clone();
        let worker_path = path.clone();
        let worker_writer = writer.clone();
        self.local_hosting.profile_export = Some(ProfileExport::recovery(
            tab,
            request,
            original,
            target,
            action,
            path,
            writer,
            context,
            move |cancel| {
                recover_publication(
                    &worker_profile,
                    &worker_action,
                    worker_target.as_ref(),
                    &worker_writer,
                    worker_path.as_deref(),
                    &cancel,
                )
            },
        ));
    }

    #[cfg(feature = "local-host-settings")]
    fn pending_recovery_source(
        &self,
        profile: &Profile,
    ) -> Option<super::desktop_remote_access::ShareTarget> {
        let intent = publication_intent(profile)?;
        self.state.local_share_targets().into_iter().find(|target| {
            target
                .source
                .as_ref()
                .and_then(|source| {
                    festerm_host_setup::private_session_sharing::Sharing::profile_source_digest(
                        source,
                    )
                    .ok()
                })
                .is_some_and(|digest| digest == intent.source_digest())
        })
    }

    pub(super) fn handle_pending_profile_deletion(
        &mut self,
        identifier: &str,
        context: &egui::Context,
    ) -> bool {
        let Some(profile) = self
            .state
            .configuration()
            .profile(identifier)
            .filter(|p| {
                p.as_local()
                    .and_then(|p| p.pending_profile_publication())
                    .is_some()
            })
            .cloned()
        else {
            return false;
        };
        #[cfg(feature = "local-host-settings")]
        {
            let source = self.pending_recovery_source(&profile);
            self.start_profile_recovery(
                None,
                egui::Id::new(("pending-profile-delete", identifier)),
                profile,
                RecoveryAction::Delete(identifier.into()),
                source,
                context,
            );
            true
        }
        #[cfg(not(feature = "local-host-settings"))]
        {
            let _ = (profile, context);
            self.secure_storage_feedback = Some("Deletion was refused because this build cannot reconcile the pending profile publication.");
            true
        }
    }

    #[cfg(feature = "local-host-settings")]
    fn adopt_worker_saved_profile(
        &mut self,
        handle: &crate::configuration_startup::ProfilePublicationSaveHandle,
        saved: &Configuration,
        identifier: &str,
        expected: Option<&Profile>,
    ) -> Result<bool, crate::configuration_startup::ConfigurationLoadFailure> {
        handle.adopt_commit(saved, identifier, |disk| {
            let Some(fact) = disk.profile(identifier) else {
                return false;
            };
            let old_identifier = expected.map_or(identifier, Profile::identifier);
            let current = self.state.configuration().profile(old_identifier);
            let at_destination = self.state.configuration().profile(identifier);
            if current != expected && at_destination != Some(fact) {
                return false;
            }
            if old_identifier != identifier && at_destination.is_some_and(|other| other != fact) {
                return false;
            }
            // Adopt the selected-profile fact even after Cancel, retaining
            // unrelated live state and applying current UI privacy denials.
            let Ok(mut merged) = self.state.configuration().with_edited_profile(
                if current == expected {
                    current.map(Profile::identifier)
                } else {
                    at_destination.map(Profile::identifier)
                },
                fact.clone(),
            ) else {
                return false;
            };
            for other in disk
                .profiles()
                .iter()
                .filter(|other| other.identifier() != identifier)
            {
                match merged.profile(other.identifier()) {
                    Some(live) if live != other => return false,
                    Some(_) => {}
                    None => {
                        let Ok(union) = merged.with_edited_profile(None, other.clone()) else {
                            return false;
                        };
                        merged = union;
                    }
                }
            }
            let effective = self
                .configuration_reloader
                .automation_preferences()
                .map(|preferences| preferences.effective());
            let settings = merged
                .interface_settings()
                .clone()
                .with_mcp_enabled(
                    merged.interface_settings().mcp_enabled()
                        && disk.interface_settings().mcp_enabled()
                        && effective.is_none_or(|values| values.mcp),
                )
                .with_javascript_enabled(
                    merged.interface_settings().javascript_enabled()
                        && disk.interface_settings().javascript_enabled()
                        && effective.is_none_or(|values| values.javascript),
                );
            let Ok(denied) = merged.with_interface_settings(settings) else {
                return false;
            };
            merged = denied;
            let recording = self
                .configuration_reloader
                .recording_configuration(&merged)
                .ok()
                .is_some_and(|current| current.session_recording_enabled());
            let Ok(denied) = merged.with_session_recording_enabled(
                merged.session_recording_enabled() && disk.session_recording_enabled() && recording,
            ) else {
                return false;
            };
            merged = denied;
            self.pending_configuration_broadcast = Some(merged.clone());
            self.state.replace_configuration(merged);
            true
        })
    }

    #[cfg(feature = "local-host-settings")]
    fn finish_profile_recovery(
        &mut self,
        mut pending: ProfileExport,
        mut result: RecoveryResult,
        context: &egui::Context,
    ) {
        let action = pending.recovery.take().expect("recovery action");
        if result
            .status
            .as_ref()
            .is_some_and(|status| status.save_outcome_unknown())
        {
            self.report_unknown_configuration_save(false);
        }
        let continuation_current = self
            .state
            .configuration()
            .profile(pending.profile.identifier())
            == Some(&pending.profile)
            && pending.tab.is_none_or(|tab| {
                screens::local_profile_save_request_is_current(context, tab, pending.request)
            })
            && !pending.cancel.load(std::sync::atomic::Ordering::Acquire);
        let mut committed = false;
        if let Some(saved) = result.saved.as_ref() {
            let Some(handle) = pending
                .recovery_owner
                .as_ref()
                .map(|owner| owner.writer.clone())
            else {
                self.secure_storage_feedback = Some("The saved profile recovery has no matching owner; reconcile configuration before retrying.");
                return;
            };
            let adopted = self.adopt_worker_saved_profile(
                &handle,
                saved,
                pending.profile.identifier(),
                Some(&pending.profile),
            );
            match adopted {
                Ok(adopted) => committed = adopted,
                Err(_) => {
                    self.secure_storage_feedback = Some("A saved profile recovery conflicts with current state. Configuration writes remain blocked; reconcile the selected source before retrying.");
                    return;
                }
            }
        }
        if let Some(status) = result.status {
            self.configuration_status = status;
        }
        if !continuation_current {
            if !committed
                && matches!(&action, RecoveryAction::Save(edit) if edit.expose)
                && pending.cancel.load(std::sync::atomic::Ordering::Acquire)
            {
                if let (Some(target), Some(intent), Some(tab)) = (
                    pending.target.clone(),
                    publication_intent(&pending.profile),
                    pending.tab,
                ) {
                    if let Ok(disabled) = pending
                        .profile
                        .clone()
                        .with_local_tunnel_hosting(Some(intent.candidate().with_enabled(false)))
                        .and_then(|p| p.with_pending_profile_publication(None))
                    {
                        let mut reduction = ProfileExport::start(
                            tab,
                            pending.request,
                            disabled,
                            target,
                            pending.configuration_path.clone(),
                            context,
                            false,
                        );
                        reduction.reconcile_stale = true;
                        self.local_hosting.profile_export = Some(reduction);
                    }
                }
            }
            return;
        }
        if result.outcome.is_ok() && !committed {
            result.outcome = Err(
                "Profile recovery has no confirmed saved result; no continuation was replayed."
                    .into(),
            );
        }
        match (action, result.outcome) {
            (RecoveryAction::Save(edit), Ok(())) if !edit.expose => self.save_local_hosted_profile(pending.tab.expect("save tab"), pending.request, *edit, context),
            (RecoveryAction::Delete(identifier), Ok(())) => self.delete_profile_now(&identifier),
            (RecoveryAction::Save(_), outcome) => screens::report_local_profile_save_outcome(context, pending.tab.expect("save tab"), pending.request, outcome),
            (RecoveryAction::Delete(_), Err(_)) => self.secure_storage_feedback = Some("Deletion was refused because the exact profile publication remains unconfirmed; its original route and pending intent were retained."),
        }
    }

    #[cfg(feature = "local-host-settings")]
    fn owns_catalog_editor_tab(&self, tab: Option<TabId>) -> bool {
        tab.is_some_and(|id| {
            self.state
                .tabs()
                .iter()
                .any(|tab| tab.id == id && matches!(tab.content, crate::tabs::TabContent::Profiles))
        })
    }

    #[cfg(feature = "local-host-settings")]
    fn finish_catalog_save(
        &mut self,
        mut pending: ProfileExport,
        outcome: festerm_host_setup::local_profiles::CatalogSaveOutcome<
            Configuration,
            crate::configuration_startup::PublicationSaveError,
        >,
        context: &egui::Context,
    ) {
        use crate::configuration_startup::PublicationSaveError;
        use festerm_host_setup::local_profiles::{CatalogSaveOutcome, CatalogSaveRefusal};
        let catalog_only = pending.catalog.take().expect("catalog operation");
        let mut feedback_current = self.owns_catalog_editor_tab(pending.tab)
            && catalog_only
                .editor
                .as_ref()
                .is_some_and(|owner| screens::local_profile_save_owner_is_current(context, owner));
        let result = match outcome {
            CatalogSaveOutcome::NoEffect(CatalogSaveRefusal::Policy(_)) => Err("The protected host or catalog changed; the original profile was retained. Review Settings before saving again.".to_owned()),
            CatalogSaveOutcome::NoEffect(CatalogSaveRefusal::Configuration(error)) => {
                if let PublicationSaveError::Configuration(error) = error {
                    self.configuration_status = super::ConfigurationStartupStatus::ProfileSaveFailure(error);
                }
                Err("The profile was not saved; no catalog permission was changed.".to_owned())
            }
            CatalogSaveOutcome::ConfigOutcomeUnknown(_) => {
                self.configuration_status = super::ConfigurationStartupStatus::ProfileSaveFailure(crate::configuration_startup::ConfigurationLoadFailure::OutcomeUnknown);
                self.report_unknown_configuration_save(false);
                Err("The configuration outcome is unknown. No catalog permission was increased; reconcile configuration before retrying.".to_owned())
            }
            CatalogSaveOutcome::KnownConfigCommit { saved, prior, catalog } => {
                let handle = pending.recovery_owner.as_ref().expect("catalog writer").writer.clone();
                let adopted = self.adopt_worker_saved_profile(&handle, &saved, pending.profile.identifier(), catalog_only.previous.as_ref());
                let already_current = self.state.configuration().profile(pending.profile.identifier()) == saved.profile(pending.profile.identifier());
                if !matches!(adopted, Ok(true)) && !(matches!(adopted, Ok(false)) && already_current) {
                    self.secure_storage_feedback = Some("A known saved profile conflicts with current state. Configuration writes remain blocked; reconcile the selected configuration before retrying.");
                    return;
                }
                self.configuration_status = super::ConfigurationStartupStatus::ProfileSaved;
                let acknowledged = catalog_only.editor.as_ref().filter(|_| feedback_current).and_then(|owner| {
                    screens::acknowledge_local_profile_catalog_fact(context, owner, &pending.profile, false)
                });
                feedback_current = acknowledged.is_some();
                match catalog {
                    Ok(_) => {
                        if let Some(metadata) = binding(&pending.profile) {
                            self.local_hosting.catalog_failures.remove(metadata.installation());
                            self.local_hosting.catalog_retries.remove(metadata.installation());
                        }
                        if acknowledged == Some(true) && !pending.cancel.load(std::sync::atomic::Ordering::Acquire) {
                            Ok(())
                        } else {
                            Err("The submitted profile was saved. Your current draft was retained; review it before saving again.".into())
                        }
                    },
                    Err(error) => {
                        self.local_hosting.catalog_failures.insert(binding(&pending.profile).expect("catalog binding").installation().into(), FailedCatalogAttempt {
                            profile: pending.profile.clone(), expected: catalog_only.expected, prior: *prior, error,
                        });
                        Err("The profile was saved, but its catalog commit is unconfirmed. Save again to check the exact catalog outcome without writing. No retry or replacement identity was created.".to_owned())
                    }
                }
            }
        };
        // Known configuration facts above are adopted even if the request was
        // cancelled or its screen closed. Only its current view gets feedback.
        if feedback_current {
            screens::report_local_profile_save_outcome(
                context,
                pending.tab.expect("catalog tab"),
                pending.request,
                result,
            );
        }
    }

    #[cfg(feature = "local-host-settings")]
    fn finish_catalog_reconcile(
        &mut self,
        pending: ProfileExport,
        result: Result<
            festerm_sessiond::host_control::CatalogReconciliation,
            festerm_host_setup::local_profiles::Error,
        >,
        context: &egui::Context,
    ) {
        use festerm_sessiond::host_control::CatalogReconciliation;
        let metadata = binding(&pending.profile).expect("catalog binding");
        let editor = pending
            .catalog
            .as_ref()
            .and_then(|catalog| catalog.editor.as_ref());
        let mut feedback_current = self.owns_catalog_editor_tab(pending.tab)
            && editor
                .is_some_and(|owner| screens::local_profile_save_owner_is_current(context, owner));
        let current = feedback_current
            && !pending.cancel.load(std::sync::atomic::Ordering::Acquire)
            && self
                .state
                .configuration()
                .profile(pending.profile.identifier())
                == Some(&pending.profile)
            && self
                .local_hosting
                .catalog_failures
                .get(metadata.installation())
                .is_some_and(|failed| failed.profile == pending.profile);
        let message = match (current, result) {
            (true, Ok(CatalogReconciliation::ConfirmedApplied)) => {
                self.local_hosting.catalog_failures.remove(metadata.installation());
                self.local_hosting.catalog_retries.remove(metadata.installation());
                "The previous catalog change is confirmed. This check did not save your latest edits; review them and Save again."
            }
            (true, Ok(CatalogReconciliation::ConfirmedNotApplied)) if self.local_hosting.catalog_retries.len() < festerm_host_protocol::MAX_SESSIONS
                || self.local_hosting.catalog_retries.contains_key(metadata.installation()) => {
                feedback_current = editor.and_then(|owner| screens::acknowledge_local_profile_catalog_fact(context, owner, &pending.profile, true)).is_some();
                self.local_hosting.catalog_failures.remove(metadata.installation());
                self.local_hosting.catalog_retries.insert(metadata.installation().into(), pending.profile.clone());
                "The previous catalog change was not applied. This check made no changes. Review sharing in Settings, then explicitly choose sharing and Save again; the same saved identity will be used."
            }
            _ => "The saved profile is retained, but the catalog changed or remains unconfirmed. No write was retried. You may turn sharing off and Save to review a fresh reduction, or reconcile the retained state in Recovery.",
        };
        if feedback_current {
            screens::report_local_profile_save_outcome(
                context,
                pending.tab.expect("catalog tab"),
                pending.request,
                Err(message.into()),
            );
        }
    }

    #[cfg(feature = "local-host-settings")]
    fn poll_profile_operation(&mut self, context: &egui::Context) -> bool {
        let Some(pending) = &self.local_hosting.profile_export else {
            return false;
        };
        let expected_profile = pending
            .catalog
            .as_ref()
            .map_or(Some(&pending.profile), |catalog| catalog.previous.as_ref());
        let expected_identifier =
            expected_profile.map_or(pending.profile.identifier(), Profile::identifier);
        let changed = self.state.configuration().profile(expected_identifier) != expected_profile
            || pending.catalog.is_some() && !self.owns_catalog_editor_tab(pending.tab)
            || pending
                .catalog
                .as_ref()
                .and_then(|catalog| catalog.editor.as_ref())
                .is_some_and(|owner| !screens::local_profile_save_owner_is_current(context, owner))
            || pending.target.as_ref().is_some_and(|source| {
                !self
                    .state
                    .local_share_targets()
                    .iter()
                    .any(|current| same_export_source(source, current))
            })
            || ((pending.recovery.is_some() || pending.catalog.is_some())
                && (pending.tab.is_some_and(|tab| {
                    !screens::local_profile_save_request_is_current(context, tab, pending.request)
                })));
        let master_off = (matches!(pending.recovery.as_ref(), Some(RecoveryAction::Save(edit)) if edit.expose)
            || pending.catalog.as_ref().is_some_and(|catalog| {
                catalog.explicit_enable
                    && binding(&pending.profile).is_some_and(LocalTunnelHosting::enabled)
            }))
            && self.master_host_access() == Some(false);
        if changed || master_off {
            pending
                .cancel
                .store(true, std::sync::atomic::Ordering::Release);
        }
        let outcome = match pending.receiver.try_recv() {
            Ok(outcome) => outcome,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) if pending.catalog.as_ref().is_some_and(|catalog| catalog.reconcile) => {
                ProfileCompletion::CatalogReconcile(Err(festerm_host_setup::local_profiles::Error::Unavailable))
            }
            Err(mpsc::TryRecvError::Disconnected) if pending.catalog.is_some() => {
                if let Some(owner) = &pending.recovery_owner { owner.writer.latch_unconfirmed_completion(); }
                ProfileCompletion::Catalog(Box::new(festerm_host_setup::local_profiles::CatalogSaveOutcome::ConfigOutcomeUnknown(
                    crate::configuration_startup::PublicationSaveError::Configuration(crate::configuration_startup::ConfigurationLoadFailure::ReconciliationRequired)
                )))
            }
            Err(mpsc::TryRecvError::Disconnected) if pending.recovery.is_some() => ProfileCompletion::Recovery(Box::new(RecoveryResult::refused("Profile recovery could not be confirmed; its exact operation was not replayed."))),
            Err(mpsc::TryRecvError::Disconnected) => ProfileCompletion::Export(Err(ExportError { message: "Profile export could not be confirmed. Its original local route was retained.".into(), may_have_effect: true })),
        };
        let pending = self
            .local_hosting
            .profile_export
            .take()
            .expect("profile operation");
        match outcome {
            ProfileCompletion::CatalogReconcile(result) => {
                self.finish_catalog_reconcile(pending, result, context);
                false
            }
            ProfileCompletion::Catalog(result) => {
                self.finish_catalog_save(pending, *result, context);
                false
            }
            ProfileCompletion::Recovery(result) => {
                self.finish_profile_recovery(pending, *result, context);
                false
            }
            ProfileCompletion::Export(outcome) => {
                self.finish_profile_export(pending, outcome, context)
            }
        }
    }

    fn master_host_access(&self) -> Option<bool> {
        #[cfg(feature = "local-host-settings")]
        {
            self.local_remote_access.view().access_status()
        }
        #[cfg(not(feature = "local-host-settings"))]
        {
            Some(true)
        }
    }
    #[cfg(test)]
    pub(crate) fn gallery_hosting_confirmation(scene: &str) -> Self {
        let mut app = Self::for_test_with_configuration(Configuration::empty());
        app.local_hosting.enabled = false;
        app.local_hosting.cleanup_initialized = true;
        app.local_hosting.focus_confirmation = true;
        let binding = LocalTunnelHosting::new(
            "11111111-1111-4111-8111-111111111111",
            "22222222-2222-4222-8222-222222222222",
            true,
        )
        .unwrap();
        if scene == "cleanup" {
            app.local_hosting.cleanup_confirmation = Some(binding);
        } else {
            app.local_hosting.confirmation = Some((
                "Synthetic hosted shell".into(),
                binding,
                if scene == "new-shell" {
                    LocalHostAction::NewShell
                } else {
                    LocalHostAction::RecreateMissing
                },
            ));
        }
        app
    }

    pub(super) fn queue_cloud_browser_host_removal(&mut self, binding: LocalTunnelHosting) {
        self.local_hosting.enqueue(Work::Remove(binding));
        self.secure_storage_feedback = Some("Local exposure revoked; owned teardown is queued. The persistent shell is retained. Pending cleanup is available in Profiles.");
    }

    pub(super) fn save_local_hosted_profile(
        &mut self,
        tab_id: TabId,
        request: egui::Id,
        edit: LocalProfileEdit,
        context: &egui::Context,
    ) {
        self.save_local_hosted_profile_using(
            tab_id,
            request,
            edit,
            context,
            sync_profile_catalog,
            legacy_session,
            #[cfg(feature = "local-host-settings")]
            super::desktop_remote_access::Controller::state_root(),
            #[cfg(feature = "local-host-settings")]
            match self.local_remote_access.view().scope {
                super::desktop_remote_access::Scope::Present(snapshot) => Some((*snapshot).clone()),
                _ => None,
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn save_local_hosted_profile_using(
        &mut self,
        tab_id: TabId,
        request: egui::Id,
        edit: LocalProfileEdit,
        context: &egui::Context,
        sync_catalog: impl FnOnce(&Profile, bool) -> Result<(), &'static str>,
        _inspect_legacy: impl FnMut(&str) -> Result<Option<Target>, String>,
        #[cfg(feature = "local-host-settings")] catalog_root: Option<PathBuf>,
        #[cfg(feature = "local-host-settings")] catalog_expected: Option<
            festerm_host_setup::lifecycle::Snapshot,
        >,
    ) {
        #[cfg(feature = "local-host-settings")]
        let mut inspect_legacy = _inspect_legacy;
        let LocalProfileEdit {
            original_id,
            profile,
            expose,
            explicit_enable,
        } = edit;
        #[cfg(feature = "local-host-settings")]
        if self.configuration_status.save_reconciliation_required() {
            screens::report_local_profile_save_outcome(context, tab_id, request, Err("Configuration reconciliation is required before another profile save. The exact candidate was not replayed.".into()));
            return;
        }
        let previous = original_id
            .as_deref()
            .and_then(|id| self.state.configuration().profile(id))
            .cloned();
        if original_id.is_some() && previous.is_none() {
            screens::report_local_profile_save_outcome(context, tab_id, request, Err("The saved profile changed or was removed. Reopen the current profile before saving; no replacement identity was created.".into()));
            return;
        }
        #[cfg(feature = "local-host-settings")]
        {
            let configuration = self.state.configuration();
            self.local_hosting.catalog_retries.retain(|_, retained| {
                configuration.profile(retained.identifier()) == Some(retained)
            });
        }
        #[cfg(feature = "local-host-settings")]
        if expose && self.local_hosting.profile_export.is_none() {
            if let Some(failed) = self
                .local_hosting
                .catalog_failures
                .values()
                .find(|failed| {
                    Some(failed.profile.identifier()) == original_id.as_deref()
                        || failed.profile.identifier() == profile.identifier()
                })
                .cloned()
            {
                if !self.owns_catalog_editor_tab(Some(tab_id))
                    || screens::local_profile_save_owner(context, tab_id, request).is_none()
                {
                    self.secure_storage_feedback =
                        Some("The profile editor changed. No catalog check or save was started.");
                    return;
                }
                if let Some(root) = catalog_root.clone() {
                    self.local_hosting.profile_export = Some(ProfileExport::catalog_reconcile(
                        tab_id, request, failed, root, context,
                    ));
                } else {
                    screens::report_local_profile_save_outcome(context, tab_id, request, Err("Remote-access storage is unavailable; the exact saved attempt was retained.".into()));
                }
                return;
            }
        }
        #[cfg(feature = "local-host-settings")]
        if let Some(original) = previous
            .as_ref()
            .filter(|profile| publication_intent(profile).is_some() && !expose)
        {
            let target = self.pending_recovery_source(original);
            self.start_profile_recovery(
                Some(tab_id),
                request,
                original.clone(),
                RecoveryAction::Save(Box::new(LocalProfileEdit {
                    original_id,
                    profile,
                    expose,
                    explicit_enable,
                })),
                target,
                context,
            );
            return;
        }
        #[cfg(feature = "local-host-settings")]
        if let Some(pending) = &self.local_hosting.profile_export {
            if pending.catalog.is_some() {
                pending
                    .cancel
                    .store(true, std::sync::atomic::Ordering::Release);
                screens::report_local_profile_save_outcome(context, tab_id, request, Err("A previous profile operation is still finishing. No new changes were saved. Review the result, then Save again.".into()));
                return;
            }
            if !expose && original_id.as_deref() == Some(pending.profile.identifier()) {
                pending
                    .cancel
                    .store(true, std::sync::atomic::Ordering::Release);
                let disabled = profile.clone().with_local_tunnel_hosting(
                    binding(&pending.profile).map(|binding| binding.with_enabled(false)),
                );
                let outcome = match disabled {
                    Ok(disabled) => {
                        let replacement = self
                            .state
                            .configuration()
                            .with_edited_profile(original_id.as_deref(), disabled.clone());
                        if self.apply_configuration_save(
                            replacement,
                            super::ConfigurationStartupStatus::ProfileSaveFailure,
                            super::ConfigurationReloader::save_profile,
                        ) {
                            self.local_hosting
                                .profile_export
                                .as_mut()
                                .expect("pending export")
                                .next = Some((tab_id, request, disabled));
                            return;
                        }
                        Err(self.configuration_status.settings_message().to_owned())
                    }
                    Err(_) => Err("Invalid local profile.".to_owned()),
                };
                screens::report_local_profile_save_outcome(context, tab_id, request, outcome);
                return;
            }
        }
        #[cfg(feature = "local-host-settings")]
        let live_target = {
            if self.local_hosting.profile_export.is_some() {
                screens::report_local_profile_save_outcome(
                    context,
                    tab_id,
                    request,
                    Err("A profile export is still pending. Retry Save after it completes.".into()),
                );
                return;
            }
            let matches_profile = |id: Option<&str>| {
                id.is_some_and(|id| {
                    Some(id) == original_id.as_deref() || id == profile.identifier()
                })
            };
            let targets: Vec<_> = self
                .state
                .local_share_targets()
                .into_iter()
                .filter(|target| matches_profile(target.profile.as_deref()))
                .collect();
            let running = self
                .state
                .tabs()
                .iter()
                .filter_map(|tab| self.state.session_tab(tab.id))
                .filter(|session| {
                    matches_profile(session.profile_identifier.as_deref())
                        && session.controller.session().is_some()
                })
                .count();
            if expose && targets.is_empty() {
                if let Some(persistence) = profile
                    .as_local()
                    .and_then(|local| local.persistence())
                    .filter(|persistence| {
                        persistence.provider() == PersistenceProviderKind::FestermSessiond
                    })
                {
                    match inspect_legacy(persistence.session_name()) {
                        Ok(None) => {}
                        Ok(Some(_)) => {
                            screens::report_local_profile_save_outcome(context, tab_id, request, Err("Connect to the existing persistent shell before exporting this profile. No replacement shell was registered.".into()));
                            return;
                        }
                        Err(_) => {
                            screens::report_local_profile_save_outcome(context, tab_id, request, Err("The existing persistent shell could not be verified. No replacement shell was registered.".into()));
                            return;
                        }
                    }
                }
            }
            if expose
                && (targets.len() > 1
                    || running > targets.len()
                    || targets.iter().any(|target| target.source.is_none()))
            {
                screens::report_local_profile_save_outcome(context, tab_id, request, Err("Select one supported persistent running shell before exporting this profile. No replacement shell was started.".into()));
                return;
            }
            if expose {
                if let Some(target) = targets.first() {
                    if let Err(message) = preflight_live_profile(target) {
                        screens::report_local_profile_save_outcome(
                            context,
                            tab_id,
                            request,
                            Err(message.to_owned()),
                        );
                        return;
                    }
                }
            }
            targets.into_iter().next()
        };
        #[cfg(feature = "local-host-settings")]
        let retained_intent = previous.as_ref().and_then(publication_intent).cloned();
        #[cfg(feature = "local-host-settings")]
        if retained_intent.is_some() {
            self.start_profile_recovery(
                Some(tab_id),
                request,
                previous.as_ref().expect("pending profile").clone(),
                RecoveryAction::Save(Box::new(LocalProfileEdit {
                    original_id,
                    profile,
                    expose,
                    explicit_enable,
                })),
                live_target,
                context,
            );
            return;
        }
        let observe_catalog = |prior: &Profile| {
            #[cfg(feature = "local-host-settings")]
            if let Some(root) = catalog_root.as_ref() {
                return catalog_status_at(prior, root);
            }
            catalog_status(prior)
        };
        let plan = validate_hosted_names(
            self.state.configuration(),
            original_id.as_deref(),
            &profile,
            expose,
        )
        .and_then(|_| {
            #[cfg(feature = "local-host-settings")]
            if live_target.is_some() {
                if let Some(intent) = &retained_intent {
                    return profile
                        .with_local_tunnel_hosting(Some(intent.candidate().clone()))
                        .map(|p| (p, false))
                        .map_err(|_| "Invalid pending profile.");
                }
                return self.local_hosting.prepare_with_catalog(
                    profile,
                    previous.as_ref(),
                    expose,
                    explicit_enable,
                    None,
                    |previous| {
                        let status = observe_catalog(previous)?;
                        // Retain intent for retrying an interrupted exact-source
                        // publication. This never grants catalog or launch authority.
                        Ok(status.or_else(|| {
                            binding(previous)
                                .filter(|binding| binding.is_catalog())
                                .map(|binding| {
                                    (
                                        festerm_host_protocol::Epoch::new(1)
                                            .expect("nonzero revision"),
                                        binding.enabled(),
                                    )
                                })
                        }))
                    },
                );
            }
            #[cfg(feature = "local-host-settings")]
            if self
                .local_hosting
                .catalog_retries
                .values()
                .any(|retry| previous.as_ref() == Some(retry))
            {
                return self.local_hosting.prepare_with_catalog(
                    profile,
                    previous.as_ref(),
                    expose,
                    explicit_enable,
                    None,
                    |prior| {
                        Ok(observe_catalog(prior)?.or(Some((
                            festerm_host_protocol::Epoch::new(1).expect("nonzero revision"),
                            false,
                        ))))
                    },
                );
            }
            self.local_hosting.prepare_with_catalog(
                profile,
                previous.as_ref(),
                expose,
                explicit_enable,
                None,
                observe_catalog,
            )
        });
        let outcome = match plan {
            Err(message) => Err(message.to_owned()),
            Ok((profile, _prepared)) => {
                #[cfg(feature = "local-host-settings")]
                let profile = if let Some(target) = live_target.as_ref().filter(|_| {
                    binding(&profile).is_some_and(LocalTunnelHosting::is_catalog)
                        && (retained_intent.is_some()
                            || previous.as_ref().and_then(binding).is_none_or(|old| {
                                old.installation()
                                    != binding(&profile).expect("catalog binding").installation()
                                    || old.consent()
                                        != binding(&profile).expect("catalog binding").consent()
                                    || !old.is_catalog()
                            }))
                }) {
                    let intent = match retained_intent.clone() {
                        Some(intent) => Ok(intent.clone()),
                        None => target.source.as_ref().ok_or("The authenticated source is unavailable.")
                            .and_then(|source| festerm_host_setup::private_session_sharing::Sharing::profile_source_digest(source).map_err(|_| "The exact source could not be verified."))
                            .and_then(|digest| PendingProfilePublication::new(binding(&profile).expect("catalog binding").clone(), digest, publication_recipe_digest(&profile)?).map_err(|_| "Invalid publication intent.")),
                    };
                    match intent.and_then(|intent| {
                        preserve_publication_route(profile.clone(), previous.as_ref(), intent)
                    }) {
                        Ok(profile) => profile,
                        Err(message) => {
                            screens::report_local_profile_save_outcome(
                                context,
                                tab_id,
                                request,
                                Err(message.into()),
                            );
                            return;
                        }
                    }
                } else {
                    profile
                };
                #[cfg(feature = "local-host-settings")]
                if live_target.is_none()
                    && binding(&profile).is_some_and(LocalTunnelHosting::is_catalog)
                {
                    if !self.owns_catalog_editor_tab(Some(tab_id))
                        || screens::local_profile_save_owner(context, tab_id, request).is_none()
                    {
                        self.secure_storage_feedback =
                            Some("The profile editor changed. The original profile was retained.");
                        return;
                    }
                    if self.local_hosting.catalog_failures.len()
                        >= festerm_host_protocol::MAX_SESSIONS
                        && !self.local_hosting.catalog_failures.contains_key(
                            binding(&profile).expect("catalog binding").installation(),
                        )
                    {
                        screens::report_local_profile_save_outcome(context, tab_id, request, Err("Reconcile the retained catalog attempts before saving another sharing entry.".into()));
                        return;
                    }
                    let expected = match catalog_expected {
                        Some(snapshot) => snapshot,
                        _ => {
                            screens::report_local_profile_save_outcome(context, tab_id, request, Err("Protected host identity is unavailable. Review Remote access in Settings before saving this sharing change; the original profile was retained.".into()));
                            return;
                        }
                    };
                    let Some(root) = catalog_root.clone() else {
                        screens::report_local_profile_save_outcome(context, tab_id, request, Err("Remote-access storage is unavailable; the original profile was retained.".into()));
                        return;
                    };
                    self.local_hosting.profile_export = Some(ProfileExport::catalog_save(
                        tab_id,
                        request,
                        profile,
                        previous,
                        expected,
                        root,
                        explicit_enable,
                        self.configuration_reloader
                            .profile_publication_save_handle(),
                        self.configuration_reloader.profile_publication_path(),
                        context,
                    ));
                    return;
                }
                let replacement = self
                    .state
                    .configuration()
                    .with_edited_profile(original_id.as_deref(), profile.clone());
                if self.apply_configuration_save(
                    replacement,
                    super::ConfigurationStartupStatus::ProfileSaveFailure,
                    |reloader, replacement| {
                        #[cfg(feature = "local-host-settings")]
                        if publication_intent(&profile).is_some() {
                            if let Some(expected) = previous.as_ref() {
                                return reloader.save_profile_if_current(expected, replacement);
                            }
                        }
                        reloader.save_profile(replacement)
                    },
                ) {
                    #[cfg(feature = "local-host-settings")]
                    if let Some(mut target) = live_target.filter(|_| {
                        publication_intent(&profile).is_some()
                            || binding(&profile).is_some_and(LocalTunnelHosting::is_catalog)
                    }) {
                        target.profile = Some(profile.identifier().to_owned());
                        self.local_hosting.retryable_publication = None;
                        self.local_hosting.profile_export = Some(ProfileExport::start(
                            tab_id,
                            request,
                            profile,
                            target,
                            self.configuration_reloader.profile_publication_path(),
                            context,
                            explicit_enable,
                        ));
                        return;
                    }
                    sync_saved_catalog(&profile, sync_catalog).map_err(str::to_owned)
                } else {
                    Err(self.configuration_status.settings_message().to_owned())
                }
            }
        };
        screens::report_local_profile_save_outcome(context, tab_id, request, outcome);
    }

    #[cfg(feature = "local-host-settings")]
    fn finish_profile_export(
        &mut self,
        pending: ProfileExport,
        outcome: Result<(), ExportError>,
        context: &egui::Context,
    ) -> bool {
        let eligible = publication_can_promote(
            self.master_host_access(),
            pending.cancel.load(std::sync::atomic::Ordering::Acquire),
            self.state.local_share_targets().iter().any(|target| {
                pending
                    .target
                    .as_ref()
                    .is_some_and(|source| same_export_source(source, target))
            }),
        );
        self.finish_profile_export_using(pending, outcome, context, eligible, confirmed_publication)
    }

    #[cfg(feature = "local-host-settings")]
    fn finish_profile_export_using(
        &mut self,
        mut pending: ProfileExport,
        outcome: Result<(), ExportError>,
        context: &egui::Context,
        eligible: bool,
        confirm: impl FnOnce(&Profile) -> Result<bool, String>,
    ) -> bool {
        if let Some((tab, request, profile)) = pending.next.take() {
            let mut target = pending.target.clone().expect("export source");
            target.profile = Some(profile.identifier().to_owned());
            self.local_hosting.profile_export = Some(ProfileExport::start(
                tab,
                request,
                profile,
                target,
                pending.configuration_path.clone(),
                context,
                false,
            ));
            return true;
        }
        if pending.cancel.load(std::sync::atomic::Ordering::Acquire)
            && publication_intent(&pending.profile)
                .map(PendingProfilePublication::candidate)
                .or_else(|| binding(&pending.profile))
                .is_some_and(LocalTunnelHosting::enabled)
        {
            if let Ok(disabled) = pending
                .profile
                .clone()
                .with_local_tunnel_hosting(
                    publication_intent(&pending.profile)
                        .map(PendingProfilePublication::candidate)
                        .or_else(|| binding(&pending.profile))
                        .map(|binding| binding.with_enabled(false)),
                )
                .and_then(|p| p.with_pending_profile_publication(None))
            {
                let mut reduction = ProfileExport::start(
                    pending.tab.expect("export tab"),
                    pending.request,
                    disabled,
                    pending.target.clone().expect("export source"),
                    pending.configuration_path.clone(),
                    context,
                    false,
                );
                reduction.reconcile_stale = true;
                self.local_hosting.profile_export = Some(reduction);
                return true;
            }
        }
        let outcome = if let Some(intent) = publication_intent(&pending.profile) {
            // Promotion is fenced by the saved intent and the exact still-attached source.
            let current = self
                .state
                .configuration()
                .profile(pending.profile.identifier())
                .cloned();
            match outcome {
                Ok(()) if current.as_ref() == Some(&pending.profile) && eligible => {
                    match confirm(&pending.profile) {
                        Ok(true) => {
                            let promoted = pending.profile.clone().with_local_tunnel_hosting(Some(intent.candidate().clone()))
                                .and_then(|p| p.with_pending_profile_publication(None));
                            match promoted {
                                Ok(profile) if self.apply_configuration_save(self.state.configuration().with_edited_profile(Some(profile.identifier()), profile.clone()), super::ConfigurationStartupStatus::ProfileSaveFailure, |reloader, replacement| reloader.save_profile_if_current(&pending.profile, replacement)) => Ok(()),
                                _ => Err("Publication succeeded, but saving its local route was not confirmed. The original route and pending intent were retained.".into()),
                            }
                        }
                        _ => Err("The exact publication could not be confirmed. The original local route and pending intent were retained.".into()),
                    }
                }
                Ok(()) => Err(
                    "The profile or source changed; its pending publication was not promoted."
                        .into(),
                ),
                Err(error) => {
                    if !error.may_have_effect && current.as_ref() == Some(&pending.profile) {
                        self.local_hosting.retryable_publication = Some(intent.clone());
                    }
                    Err(error.message)
                }
            }
        } else {
            outcome.map_err(|error| error.message)
        };
        let outcome = if pending.reconcile_stale && outcome.is_ok() {
            Err("The profile or running shell changed. Its captured export was withdrawn; retry Save for the current shell.".into())
        } else {
            outcome
        };
        screens::report_local_profile_save_outcome(
            context,
            pending.tab.expect("export tab"),
            pending.request,
            outcome,
        );

        false
    }

    pub(super) fn poll_local_hosts(&mut self, context: &egui::Context) {
        #[cfg(feature = "local-host-settings")]
        if self.poll_profile_operation(context) {
            return;
        }
        let master_access = self.master_host_access();
        if let Some(profile) = self.state.take_completed_hosted_profile() {
            if master_access == Some(true)
                && self.state.configuration().profile(profile.identifier()) == Some(&profile)
                && binding(&profile).is_some_and(LocalTunnelHosting::enabled)
                && !binding(&profile).is_some_and(LocalTunnelHosting::is_catalog)
                && matches!(catalog_status(&profile), Ok(None))
            {
                self.local_hosting.enqueue(Work::Ensure(
                    Box::new(profile),
                    self.state.scrollback_limit().bytes(),
                ));
            }
        }
        self.local_hosting
            .poll(self.state.configuration(), master_access, context);
        if self
            .local_hosting
            .errors
            .values()
            .any(|error| error == "profile_host.restart_required")
        {
            self.secure_storage_feedback = Some(MANUAL_RESTART_MESSAGE);
        }
        let focus_cancel = std::mem::take(&mut self.local_hosting.focus_confirmation);
        if let Some(binding) = self.local_hosting.cleanup_confirmation.clone() {
            let mut confirmed = false;
            let mut cancelled = context.input(|input| input.key_pressed(egui::Key::Escape));
            egui::Modal::new(egui::Id::new("local_host_cleanup_confirmation"))
                .show(context, |ui| {
                    super::confirmations::prepare_confirmation(ui, context, 480.0);
                    ui.heading("Revoke unreferenced local exposure?");
                    ui.label("May belong to another fesTerm configuration. This stops local exposure and removes only its verified owned cloud tunnel. The persistent shell is kept.");
                    ui.label(binding.installation());
                    ui.horizontal(|ui| {
                        confirmed = action_button(ui, ActionButtonRole::DangerOutline, "Revoke and remove").clicked();
                        let cancel = action_button(ui, ActionButtonRole::Secondary, "Cancel");
                        if focus_cancel { cancel.request_focus(); }
                        cancelled |= cancel.clicked();
                    });
                });
            if cancelled || confirmed {
                self.local_hosting.cleanup_confirmation = None;
            }
            if confirmed {
                let result = if references_grant(
                    self.state.configuration(),
                    binding.installation(),
                    binding.consent(),
                ) {
                    Err("A profile now references this grant. Disable and Save that profile instead.")
                } else {
                    grant(&binding).map_err(|_| "The hosting grant changed or is unavailable; nothing was removed.")
                        .and_then(|_| store(&binding).and_then(|store| store.revoke(binding.consent())).map_err(|_| "The hosting grant changed or could not be revoked; nothing was removed."))
                        .map(|_| self.local_hosting.enqueue(Work::Remove(binding)))
                };
                if let Err(message) = result {
                    self.secure_storage_feedback = Some(message);
                }
            }

            return;
        }
        let Some((profile_id, binding, action)) = self.local_hosting.confirmation.clone() else {
            return;
        };
        let mut confirmed = false;
        let mut cancelled = context.input(|input| input.key_pressed(egui::Key::Escape));
        let new_shell = action == LocalHostAction::NewShell;
        egui::Modal::new(egui::Id::new("local_host_confirmation"))
            .show(context, |ui| {
                super::confirmations::prepare_confirmation(ui, context, 480.0);
                ui.heading(if new_shell { "Start a new persistent shell?" } else { "Recreate the missing tunnel?" });
                ui.label(if new_shell {
                    "This starts a new configured persistent shell and exposes it. Old programs and terminal state are not recovered. No live daemon is terminated."
                } else {
                    "This creates a new cloud tunnel and connection details for the exact recorded persistent shell. It cannot start or replace that shell."
                });
                ui.horizontal(|ui| {
                    confirmed = action_button(ui, ActionButtonRole::Accent, if new_shell { "Start new shell and expose" } else { "Recreate tunnel" }).clicked();
                    let cancel = action_button(ui, ActionButtonRole::Secondary, "Cancel");
                    if focus_cancel { cancel.request_focus(); }
                    cancelled |= cancel.clicked();
                });
            });
        if cancelled || confirmed {
            self.local_hosting.confirmation = None;
        }
        if confirmed {
            if let Err(message) = self.confirm_local_host_action(&profile_id, &binding, action) {
                self.secure_storage_feedback = Some(message);
            }
        }
    }

    #[cfg(feature = "local-host-settings")]
    pub(super) fn suspend_profile_hosting(&mut self) {
        self.local_hosting
            .set_master_access(self.state.configuration(), false);
    }

    pub(super) fn confirm_hosted_takeover(
        &mut self,
        profile: &Profile,
        expected: &Target,
        context: &egui::Context,
    ) -> Result<(), &'static str> {
        let configuration = self.state.configuration();
        if configuration.profile(profile.identifier()) != Some(profile)
            || configuration
                .validate_hosted_session_name(Some(profile.identifier()), profile, false)
                .is_err()
        {
            return Err(
                "The profile changed or its session name is ambiguous. No client was disconnected.",
            );
        }
        let binding = binding(profile).ok_or("The hosting binding changed.")?;
        let grant =
            grant_view(binding).map_err(|_| "The hosting consent changed or is unavailable.")?;
        if takeover_target(profile, &grant)? != *expected {
            return Err("The selected session changed. No client was disconnected.");
        }
        self.state
            .start_hosted_takeover(profile.clone(), expected.clone(), context)
    }

    fn confirm_local_host_action(
        &mut self,
        profile_id: &str,
        expected: &LocalTunnelHosting,
        action: LocalHostAction,
    ) -> Result<(), &'static str> {
        let profile = self
            .state
            .configuration()
            .profile(profile_id)
            .cloned()
            .ok_or("The profile changed. Open it again.")?;
        let binding = binding(&profile)
            .ok_or("The hosting binding changed. Open the profile again.")?
            .clone();
        if &binding != expected {
            return Err(
                "The hosting binding changed. Review the current profile before confirming.",
            );
        }
        self.state
            .configuration()
            .validate_hosted_session_name(Some(profile_id), &profile, false)
            .map_err(|_| "This profile shares a native session name with a hosted profile. Resolve the conflict before confirming.")?;
        let grant =
            grant(&binding).map_err(|_| "The hosting consent changed. Open the profile again.")?;
        let store = store(&binding).map_err(|_| "Private hosting storage is unavailable.")?;
        match action {
            LocalHostAction::RecreateMissing => {
                store.request_recreation(binding.consent()).map_err(|_| {
                    "The tunnel is not definitively missing, or its consent was revoked."
                })?;
                self.local_hosting.enqueue(Work::Ensure(
                    Box::new(profile),
                    self.state.scrollback_limit().bytes(),
                ));
            }
            LocalHostAction::NewShell => {
                if grant.target.as_ref().is_some_and(|target| {
                    festerm_sessiond::session_correlation_in(
                        &target.runtime_root,
                        &selected(target),
                    )
                    .is_ok()
                }) {
                    return Err("The recorded shell is still live. It was not replaced.");
                }
                let deferred = deferred_restart(&grant).cloned();
                if let Some(expected) = &deferred {
                    store
                        .authorize_hosted_start(binding.consent(), expected)
                        .map_err(|_| "The old session is still running or its exit cannot be verified. No shell was stopped or started.")?;
                }
                let fresh = uuid::Uuid::new_v4().to_string();
                store.prepare_new_shell(binding.consent(), &fresh)
                    .map_err(|_| "A fresh shell requires the old session to have definitely ended and no creation or cleanup to be pending. No shell was stopped.")?;
                let metadata = LocalTunnelHosting::new(binding.installation(), fresh, true)
                    .map_err(|_| "Invalid hosting consent.")?;
                let profile = profile
                    .with_local_tunnel_hosting(Some(metadata.clone()))
                    .map_err(|_| "Invalid hosting profile.")?;
                if !self.apply_configuration_save(
                    self.state.configuration().with_profile(profile.clone()),
                    super::ConfigurationStartupStatus::ProfileSaveFailure,
                    super::ConfigurationReloader::save_profile,
                ) {
                    let _ = store.revoke(metadata.consent());
                    self.local_hosting.enqueue(Work::Remove(metadata));
                    return Err("The profile could not be saved. Exposure remains revoked; the old shell was not terminated.");
                }
                store.commit_requested(metadata.consent()).map_err(|_| {
                    "The profile was saved, but another explicit Save is required before exposure."
                })?;
                let scrollback = self.state.scrollback_limit().bytes();
                self.local_hosting.enqueue(match deferred {
                    Some(expected) => Work::FreshAfterExit(Box::new(profile), scrollback, expected),
                    None => Work::Ensure(Box::new(profile), scrollback),
                });
            }
            _ => return Err("This hosting action requires a different confirmation."),
        }
        Ok(())
    }

    pub(super) fn local_host_cleanup_action(
        &mut self,
        installation: &str,
        action: LocalHostAction,
    ) {
        let Ok(path) = profile_hosting::installation_path(installation) else {
            return;
        };
        let Ok(grant) = Store::open(&path, installation, false).and_then(|store| store.read())
        else {
            return;
        };
        if action == LocalHostAction::RevokeUnreferenced {
            if unreferenced_active(self.state.configuration(), installation, &grant) {
                self.local_hosting.cleanup_confirmation =
                    LocalTunnelHosting::new(installation, grant.consent, false).ok();
                self.local_hosting.focus_confirmation = true;
            }
            return;
        }
        if !matches!(grant.phase, Phase::Revoking | Phase::CleanupPending) {
            return;
        }
        let Ok(binding) = LocalTunnelHosting::new(installation, grant.consent, false) else {
            return;
        };
        match action {
            LocalHostAction::Retry => self.local_hosting.enqueue(Work::Remove(binding)),
            LocalHostAction::SignIn => self
                .local_hosting
                .enqueue(Work::Login(Box::new(Work::Remove(binding)))),
            LocalHostAction::CancelSignIn => {
                if let Some(pending) = &self.local_hosting.pending {
                    if matches!(pending.work, Work::Login(_))
                        && pending
                            .work
                            .binding()
                            .is_some_and(|pending| pending.installation() == installation)
                    {
                        pending.cancel.cancel();
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn local_host_action(&mut self, profile_id: &str, action: LocalHostAction) {
        if action == LocalHostAction::CancelSignIn {
            if let Some(pending) = &self.local_hosting.pending {
                if matches!(pending.work, Work::Login(..)) {
                    pending.cancel.cancel();
                }
            }
            return;
        }
        let Some(profile) = self.state.configuration().profile(profile_id).cloned() else {
            return;
        };
        let Some(binding) = binding(&profile) else {
            return;
        };
        let Ok(grant) = grant(binding) else { return };
        match action {
            LocalHostAction::Retry => {
                if matches!(
                    grant.phase,
                    Phase::Revoking | Phase::CleanupPending | Phase::Revoked
                ) {
                    self.local_hosting.enqueue(Work::Remove(binding.clone()));
                } else if grant.phase.allows_hosting() && deferred_restart(&grant).is_none() {
                    self.local_hosting.enqueue(Work::Ensure(
                        Box::new(profile),
                        self.state.scrollback_limit().bytes(),
                    ));
                }
            }
            LocalHostAction::SignIn => {
                let next = if matches!(
                    grant.phase,
                    Phase::Revoking | Phase::CleanupPending | Phase::Revoked
                ) {
                    Work::Remove(binding.clone())
                } else {
                    Work::Ensure(Box::new(profile), self.state.scrollback_limit().bytes())
                };
                self.local_hosting.enqueue(Work::Login(Box::new(next)));
            }
            LocalHostAction::RecreateMissing | LocalHostAction::NewShell => {
                self.local_hosting.confirmation =
                    Some((profile_id.to_owned(), binding.clone(), action));
                self.local_hosting.focus_confirmation = true;
            }
            LocalHostAction::TakeOver => {
                if self
                    .state
                    .configuration()
                    .validate_hosted_session_name(Some(profile_id), &profile, false)
                    .is_err()
                {
                    self.secure_storage_feedback = Some("This profile shares a native session name with a hosted profile. Resolve the conflict before taking over a session.");
                } else {
                    match takeover_target(&profile, &grant) {
                        Ok(target) => {
                            self.overlays.pending_native_takeover =
                                Some(crate::overlay_state::PendingNativeTakeoverConfirmation {
                                    selection: crate::overlay_state::NativeTakeoverSelection::HostedProfile {
                                        profile,
                                        target,
                                    },
                                    cancel_focus_requested: false,
                                });
                        }
                        Err(message) => self.secure_storage_feedback = Some(message),
                    }
                }
            }
            LocalHostAction::CancelSignIn | LocalHostAction::RevokeUnreferenced => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_host_cleanup_failures_explain_local_recovery_and_preserve_shells() {
        let missing = failure_message("profile_host.missing_installation");
        assert!(missing.contains("installation receipt is missing"));
        assert!(missing.contains("restore the matching installation receipt"));
        assert!(missing.contains("Browser sign-in cannot repair"));
        assert!(missing.contains("Persistent shells were not stopped"));
        assert!(!missing.contains("Cleanup may require browser sign-in"));
        for code in [
            "profile_host.installation_identity",
            "profile_host.installation_mismatch",
            "setup.managed_state_decode",
            "profile_host.consent_decode",
            "profile_host.consent_identity",
        ] {
            let message = failure_message(code);
            assert!(
                message.contains("exact original receipts"),
                "{code}: {message}"
            );
            assert!(
                message.contains("Browser sign-in cannot repair"),
                "{code}: {message}"
            );
        }
        for (code, guidance) in [
            ("profile_host.operation_busy", "Wait for it to finish"),
            (
                "profile_host.worker_still_running",
                "Do not stop the persistent shell",
            ),
            (
                "profile_host.cloud_identity",
                "No unverified resource was deleted",
            ),
        ] {
            let message = failure_message(code);
            assert!(message.contains(guidance), "{code}: {message}");
            assert!(message.contains("cleanup record"), "{code}: {message}");
        }
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn recovered_catalog_without_remote_access_routes_local_profiles_unbound() {
        use festerm_host_setup::profile_metadata_recovery::{confirm_or_resume, inspect};
        use festerm_sessiond::private_storage as storage;
        let fixture = storage::private_test_directory();
        let root = fixture.path().join("host");
        storage::private_directory(&root, true).unwrap();
        let sessions =
            festerm_sessiond::host_control::SessionControl::existing_only(&root.join("daemon"))
                .unwrap();
        sessions
            .set_profile(
                festerm_host_protocol::LogicalSessionId::new(),
                &festerm_host_protocol::OperationId::new().to_string(),
                "Recovered local profile",
                festerm_host_protocol::Recipe::default(),
                true,
            )
            .unwrap();

        assert_eq!(
            catalog_connection_route(&root).unwrap(),
            CatalogConnectionRoute::Protected
        );
        let review = match inspect(&root, "Recovered profile host").unwrap() {
            festerm_host_setup::profile_metadata_recovery::RecoveryInspection::Eligible(review) => {
                review
            }
            _ => panic!("recordless profile catalog must be eligible for recovery"),
        };
        confirm_or_resume(review, &std::sync::atomic::AtomicBool::new(false)).unwrap();
        assert_eq!(
            catalog_connection_route(&root).unwrap(),
            CatalogConnectionRoute::RecoveredLocalOnly
        );

        let store = festerm_host_setup::lifecycle::Store::open(
            &root,
            festerm_host_setup::lifecycle::Origin::Desktop,
        )
        .unwrap();
        store
            .request_enable(&store.snapshot().unwrap().settings)
            .unwrap();
        assert_eq!(
            catalog_connection_route(&root).unwrap(),
            CatalogConnectionRoute::Protected
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn live_profile_export_rename_preserves_source_but_replaced_generation_refuses() {
        let captured = super::super::desktop_remote_access::ShareTarget {
            tab: TabId::next_for_test(),
            profile: Some("Original".into()),
            lifecycle_generation: 7,
            identity: festerm_sessiond::NativeSessionIdentity {
                name: "existing-shell".into(),
                pid: 42,
                created_at_unix_ms: 123,
                endpoint: "fixture.sock".into(),
            },
            source: None,
        };
        let mut renamed = captured.clone();
        renamed.profile = Some("Renamed".into());
        assert!(same_export_source(&captured, &renamed));
        let mut changed = renamed.clone();
        changed.lifecycle_generation += 1;
        assert!(!same_export_source(&captured, &changed));
        changed = renamed.clone();
        changed.identity.created_at_unix_ms += 1;
        assert!(!same_export_source(&captured, &changed));
        changed = renamed;
        changed.tab = TabId::next_for_test();
        assert!(!same_export_source(&captured, &changed));
    }

    fn trusted_hosting_fixture() -> tempfile::TempDir {
        #[cfg(unix)]
        let fixture = tempfile::Builder::new()
            .prefix("festerm-hosting-test-")
            .tempdir_in(std::env::current_dir().unwrap());
        #[cfg(windows)]
        let fixture = tempfile::tempdir();
        fixture.unwrap()
    }

    fn trusted_hosting_root(fixture: &tempfile::TempDir) -> PathBuf {
        #[cfg(unix)]
        let root = std::fs::canonicalize(fixture.path()).unwrap();
        #[cfg(windows)]
        let root = fixture.path().to_path_buf();
        root
    }

    #[test]
    fn unbound_profile_uses_legacy_and_refuses_unverified_hosted_sessions() {
        let fixture = tempfile::tempdir().unwrap();
        let hosted = fixture.path().join("hosted");
        let legacy = fixture.path().join("legacy");
        assert!(
            unbound_existing_session_in(std::slice::from_ref(&hosted), &legacy, "shell")
                .unwrap()
                .is_none()
        );
        std::fs::create_dir(&hosted).unwrap();
        std::fs::create_dir(&legacy).unwrap();
        let endpoint = fixture.path().join("legacy.sock");
        std::fs::write(&endpoint, b"").unwrap();
        let document = serde_json::json!({ "sessions": { "shell": {
            "name": "shell", "pid": std::process::id(), "socket": endpoint,
            "created_at_unix_ms": 42
        } } });
        std::fs::write(
            legacy.join("registry.json"),
            serde_json::to_vec(&document).unwrap(),
        )
        .unwrap();
        assert_eq!(
            unbound_existing_session_in(std::slice::from_ref(&hosted), &legacy, "shell")
                .unwrap()
                .unwrap()
                .0,
            legacy
        );
        std::fs::write(
            hosted.join("registry.json"),
            serde_json::to_vec(&document).unwrap(),
        )
        .unwrap();
        assert_eq!(
            unbound_existing_session_in(std::slice::from_ref(&hosted), &legacy, "shell")
                .unwrap()
                .unwrap()
                .0,
            legacy
        );
        std::fs::remove_file(legacy.join("registry.json")).unwrap();
        let current_hosted = fixture.path().join("current-hosted");
        assert!(
            unbound_existing_session_in(&[current_hosted, hosted.clone()], &legacy, "shell")
                .unwrap_err()
                .contains("unverified hosted")
        );
        std::fs::write(
            hosted.join("registry.json"),
            br#"{"sessions":{"shell":{"socket":42,"protocol_version":9}}}"#,
        )
        .unwrap();
        assert!(
            unbound_existing_session_in(std::slice::from_ref(&hosted), &legacy, "shell").is_err()
        );
    }

    #[cfg(feature = "local-host-settings")]
    fn catalog_edit_from_screen(
        context: &egui::Context,
        tab: TabId,
        request: egui::Id,
        fresh_opt_in: bool,
    ) -> LocalProfileEdit {
        let (original_id, profile, expose, explicit_enable) =
            screens::request_local_profile_catalog_save_for_test(
                context,
                tab,
                request,
                fresh_opt_in.then_some(true),
            );
        LocalProfileEdit {
            original_id,
            profile,
            expose,
            explicit_enable,
        }
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn live_catalog_explicit_renewal_metadata_and_reduction_keep_scope_rules() {
        use festerm_host_setup::lifecycle::{
            Binding as HostBinding, OrdinaryAccess, Origin, Settings, Startup, Store as HostStore,
        };
        for provisioned in [false, true] {
            let fixture = festerm_sessiond::private_storage::private_test_directory();
            let root = fixture.path().join("host");
            let settings = Settings {
                friendly_name: "controlled".into(),
                allow_creation: false,
                allow_session_termination: false,
                startup: Startup::Manual,
                ordinary_access: OrdinaryAccess::OwnerOnly,
                filesystem: None,
            };
            let store = HostStore::create(&root, Origin::Desktop, settings.clone()).unwrap();
            if provisioned {
                let ticket = store.request_enable(&settings).unwrap();
                store
                    .record_provisioned(
                        &ticket,
                        HostBinding {
                            host_id: uuid::Uuid::new_v4().to_string(),
                            account: "controlled".into(),
                            qualified_tunnel: "controlled".into(),
                            cloud_incarnation: "controlled".into(),
                            host_key_fingerprint: "controlled".into(),
                        },
                    )
                    .unwrap();
            }
            let logical = festerm_host_protocol::LogicalSessionId::new();
            let consent = festerm_host_protocol::OperationId::new().to_string();
            let profile = Profile::local("controlled", "controlled", vec![], None)
                .unwrap()
                .with_persistence(
                    PersistenceProviderKind::FestermSessiond,
                    "controlled-native",
                )
                .unwrap()
                .with_local_tunnel_hosting(Some(
                    LocalTunnelHosting::for_catalog(logical.to_string(), &consent, true).unwrap(),
                ))
                .unwrap();
            let sessions =
                festerm_sessiond::host_control::SessionControl::existing_only(&root.join("daemon"))
                    .unwrap();
            sessions
                .set_profile(
                    logical.clone(),
                    &consent,
                    profile.identifier(),
                    catalog_recipe(&profile).unwrap(),
                    true,
                )
                .unwrap();
            let renamed = Profile::local("renamed", "controlled", vec![], None)
                .unwrap()
                .with_persistence(
                    PersistenceProviderKind::FestermSessiond,
                    "controlled-native",
                )
                .unwrap()
                .with_local_tunnel_hosting(binding(&profile).cloned())
                .unwrap();
            assert!(
                sync_catalog_owned_profile_at(
                    &renamed,
                    &root,
                    &root.join("daemon"),
                    false,
                    &std::sync::atomic::AtomicBool::new(false),
                    || true
                )
                .unwrap()
                .is_ok(),
                "enabled metadata edit stays permitted even when globally Off"
            );
            let disabled = renamed
                .clone()
                .with_local_tunnel_hosting(
                    binding(&renamed).map(|metadata| metadata.with_enabled(false)),
                )
                .unwrap();
            assert!(sync_catalog_owned_profile_at(
                &disabled,
                &root,
                &root.join("daemon"),
                false,
                &std::sync::atomic::AtomicBool::new(false),
                || true
            )
            .unwrap()
            .is_ok());
            let before = std::fs::read(root.join("daemon/host-sessions.json")).unwrap();
            assert!(
                sync_profile_catalog_at(&renamed, true, &root).is_err(),
                "generic sync never supplies fresh opt-in"
            );
            assert_eq!(
                std::fs::read(root.join("daemon/host-sessions.json")).unwrap(),
                before
            );
            for cancelled in [false, true] {
                assert!(
                    sync_catalog_owned_profile_at(
                        &renamed,
                        &root,
                        &root.join("daemon"),
                        true,
                        &std::sync::atomic::AtomicBool::new(cancelled),
                        || cancelled,
                    )
                    .unwrap()
                    .is_err(),
                    "cancelled or stale caller cannot renew"
                );
                assert_eq!(
                    std::fs::read(root.join("daemon/host-sessions.json")).unwrap(),
                    before
                );
            }
            let explicit = sync_catalog_owned_profile_at(
                &renamed,
                &root,
                &root.join("daemon"),
                true,
                &std::sync::atomic::AtomicBool::new(false),
                || true,
            )
            .unwrap();
            assert_eq!(
                explicit.is_ok(),
                provisioned,
                "only a fresh explicit caller under Provisioned can renew"
            );
            assert_eq!(
                sessions
                    .profile_status(&logical, &consent)
                    .unwrap()
                    .unwrap()
                    .1,
                provisioned
            );
        }
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn catalog_pending_reopened_editor_reduction_does_not_write_or_queue() {
        use crate::configuration_startup::ConfigurationReloader;
        use festerm_host_setup::lifecycle::{
            OrdinaryAccess, Origin, Settings, Startup, Store as HostStore,
        };
        let fixture = festerm_sessiond::private_storage::private_test_directory();
        let root = fixture.path().join("host");
        let path = fixture.path().join("config.toml");
        let store = HostStore::create(
            &root,
            Origin::Desktop,
            Settings {
                friendly_name: "controlled".into(),
                allow_creation: false,
                allow_session_termination: false,
                startup: Startup::Manual,
                ordinary_access: OrdinaryAccess::OwnerOnly,
                filesystem: None,
            },
        )
        .unwrap();
        let expected = store.snapshot().unwrap();
        let logical = festerm_host_protocol::LogicalSessionId::new();
        let consent = festerm_host_protocol::OperationId::new().to_string();
        let profile = Profile::local("controlled", "controlled", vec![], None)
            .unwrap()
            .with_persistence(
                PersistenceProviderKind::FestermSessiond,
                "controlled-native",
            )
            .unwrap()
            .with_local_tunnel_hosting(Some(
                LocalTunnelHosting::for_catalog(logical.to_string(), &consent, true).unwrap(),
            ))
            .unwrap();
        let sessions =
            festerm_sessiond::host_control::SessionControl::existing_only(&root.join("daemon"))
                .unwrap();
        sessions
            .set_profile(
                logical.clone(),
                &consent,
                profile.identifier(),
                catalog_recipe(&profile).unwrap(),
                true,
            )
            .unwrap();
        let failed = FailedCatalogAttempt {
            profile: profile.clone(),
            expected: expected.clone(),
            prior: sessions
                .catalog_profile_snapshot(&logical, &consent)
                .unwrap(),
            error: festerm_sessiond::host_control::ControlError::Storage,
        };
        let configuration = Configuration::new(vec![profile.clone()]).unwrap();
        configuration.save_to_path(&path).unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());
        app.local_hosting.enabled = true;
        app.local_hosting.catalog_root_for_test = Some(root.clone());
        app.local_hosting
            .catalog_failures
            .insert(logical.to_string(), failed.clone());
        let context = egui::Context::default();
        app.state
            .dispatch(crate::tabs::AppCommand::OpenProfiles, &context);
        let tab = app.state.active();
        let old_request = egui::Id::new("blocked-catalog-reader");
        screens::install_local_profile_catalog_request_for_test(
            &context,
            tab,
            old_request,
            Some(profile.identifier()),
            &profile,
            None,
        );
        let editor = screens::local_profile_save_owner(&context, tab, old_request);
        let (release, blocked) = mpsc::channel();
        let (sender, receiver) = mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        let worker_root = root.clone();
        let thread = std::thread::spawn(move || {
            blocked.recv_timeout(Duration::from_secs(10)).unwrap();
            let _ = sender.send(ProfileCompletion::CatalogReconcile(run_catalog_reconcile(
                &worker_root,
                &failed,
                &worker_cancel,
            )));
        });
        app.local_hosting.profile_export = Some(ProfileExport {
            tab: Some(tab),
            request: old_request,
            target: None,
            profile: profile.clone(),
            configuration_path: Some(path.clone()),
            receiver,
            recovery: None,
            catalog: Some(CatalogOnly {
                previous: Some(profile.clone()),
                expected: expected.clone(),
                explicit_enable: false,
                reconcile: true,
                editor,
            }),
            recovery_owner: None,
            recovery_thread: Some(thread),
            cancel,
            next: None,
            reconcile_stale: false,
        });
        // Reopen the editor (new generation) and make a separate explicit Off
        // request while the previous read-only worker is held before its read.
        let new_request = egui::Id::new("reopened-editor-off");
        screens::install_local_profile_catalog_request_for_test(
            &context,
            tab,
            new_request,
            Some(profile.identifier()),
            &profile,
            None,
        );
        let (original_id, candidate, expose, explicit_enable) =
            screens::request_local_profile_catalog_save_for_test(
                &context,
                tab,
                new_request,
                Some(false),
            );
        let before_config = std::fs::read(&path).unwrap();
        let before_catalog = std::fs::read(root.join("daemon/host-sessions.json")).unwrap();
        app.save_local_hosted_profile_using(
            tab,
            new_request,
            LocalProfileEdit {
                original_id,
                profile: candidate,
                expose,
                explicit_enable,
            },
            &context,
            |_, _| panic!("pending catalog operation cannot write"),
            |_| Ok(None),
            Some(root.clone()),
            Some(expected),
        );
        let mut old = app.local_hosting.profile_export.take().unwrap();
        let queued_next = old.next.is_some();
        release.send(()).unwrap();
        old.recovery_thread.take().unwrap().join().unwrap();
        let ProfileCompletion::CatalogReconcile(result) = old.receiver.try_recv().unwrap() else {
            panic!("catalog reader result");
        };
        app.finish_catalog_reconcile(old, result, &context);
        let config_changed = std::fs::read(&path).unwrap() != before_config;
        let request_pending =
            screens::local_profile_save_owner(&context, tab, new_request).is_some();
        assert!(!config_changed && !queued_next && !request_pending,
            "pending catalog must refuse fresh edit before writes/queue; configuration_changed={config_changed}, queued_next={queued_next}, new_request_pending={request_pending}");
        assert_eq!(
            std::fs::read(root.join("daemon/host-sessions.json")).unwrap(),
            before_catalog
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn live_catalog_metadata_save_cannot_renew_a_raced_off_permission() {
        use festerm_host_setup::lifecycle::{
            Binding as HostBinding, OrdinaryAccess, Origin, Settings, Startup, Store as HostStore,
        };
        let fixture = festerm_sessiond::private_storage::private_test_directory();
        let root = fixture.path().join("host");
        let settings = Settings {
            friendly_name: "controlled".into(),
            allow_creation: false,
            allow_session_termination: false,
            startup: Startup::Manual,
            ordinary_access: OrdinaryAccess::OwnerOnly,
            filesystem: None,
        };
        let store = HostStore::create(&root, Origin::Desktop, settings.clone()).unwrap();
        let ticket = store.request_enable(&settings).unwrap();
        store
            .record_provisioned(
                &ticket,
                HostBinding {
                    host_id: uuid::Uuid::new_v4().to_string(),
                    account: "controlled".into(),
                    qualified_tunnel: "controlled".into(),
                    cloud_incarnation: "controlled".into(),
                    host_key_fingerprint: "controlled".into(),
                },
            )
            .unwrap();
        let logical = festerm_host_protocol::LogicalSessionId::new();
        let consent = festerm_host_protocol::OperationId::new().to_string();
        let profile = Profile::local("controlled", "controlled", vec![], None)
            .unwrap()
            .with_persistence(
                PersistenceProviderKind::FestermSessiond,
                "controlled-native",
            )
            .unwrap()
            .with_local_tunnel_hosting(Some(
                LocalTunnelHosting::for_catalog(logical.to_string(), &consent, true).unwrap(),
            ))
            .unwrap();
        let sessions =
            festerm_sessiond::host_control::SessionControl::existing_only(&root.join("daemon"))
                .unwrap();
        sessions
            .set_profile(
                logical.clone(),
                &consent,
                profile.identifier(),
                catalog_recipe(&profile).unwrap(),
                true,
            )
            .unwrap();
        let mut controller = Controller {
            enabled: true,
            ..Default::default()
        };
        let (candidate, _) = controller
            .prepare_with_catalog(
                profile.clone(),
                Some(&profile),
                true,
                false,
                None,
                |prior| catalog_status_at(prior, &root),
            )
            .unwrap();
        // The ordinary metadata edit observed On. A separate protected reduction
        // wins before the catalog-owned live worker begins its own preflight.
        sessions
            .set_profile(
                logical.clone(),
                &consent,
                profile.identifier(),
                catalog_recipe(&profile).unwrap(),
                false,
            )
            .unwrap();
        let before = std::fs::read(root.join("daemon/host-sessions.json")).unwrap();
        let result = sync_catalog_owned_profile_at(
            &candidate,
            &root,
            &root.join("daemon"),
            false,
            &std::sync::atomic::AtomicBool::new(false),
            || true,
        )
        .expect("catalog-owned production branch");
        let enabled = sessions
            .profile_status(&logical, &consent)
            .unwrap()
            .unwrap()
            .1;
        assert!(
            result.is_err(),
            "ordinary metadata must not renew sharing after reduction; protected_enabled={enabled}"
        );
        assert!(!enabled);
        assert_eq!(
            std::fs::read(root.join("daemon/host-sessions.json")).unwrap(),
            before
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn catalog_save_partial_insert_acknowledges_edits_and_reconciles_before_same_binding_save() {
        use crate::configuration_startup::ConfigurationReloader;
        use festerm_host_setup::{
            lifecycle::{
                Binding as HostBinding, OrdinaryAccess, Origin, Settings, Startup,
                Store as HostStore,
            },
            local_profiles::{
                register_catalog_with_save, CatalogRegistration, ConfigurationCommit,
            },
        };
        let fixture = festerm_sessiond::private_storage::private_test_directory();
        let root = fixture.path().join("host");
        let path = fixture.path().join("config.toml");
        let settings = Settings {
            friendly_name: "controlled".into(),
            allow_creation: false,
            allow_session_termination: false,
            startup: Startup::Manual,
            ordinary_access: OrdinaryAccess::OwnerOnly,
            filesystem: None,
        };
        let store = HostStore::create(&root, Origin::Desktop, settings.clone()).unwrap();
        let ticket = store.request_enable(&settings).unwrap();
        store
            .record_provisioned(
                &ticket,
                HostBinding {
                    host_id: uuid::Uuid::new_v4().to_string(),
                    account: "controlled".into(),
                    qualified_tunnel: "controlled".into(),
                    cloud_incarnation: "controlled".into(),
                    host_key_fingerprint: "controlled".into(),
                },
            )
            .unwrap();
        let expected = store.snapshot().unwrap();
        let logical = festerm_host_protocol::LogicalSessionId::new();
        let consent = festerm_host_protocol::OperationId::new().to_string();
        let candidate = Profile::local("saved-profile", "controlled", vec![], None)
            .unwrap()
            .with_persistence(
                PersistenceProviderKind::FestermSessiond,
                "controlled-native",
            )
            .unwrap()
            .with_local_tunnel_hosting(Some(
                LocalTunnelHosting::for_catalog(logical.to_string(), &consent, true).unwrap(),
            ))
            .unwrap();
        let configuration = Configuration::empty();
        configuration.save_to_path(&path).unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());
        app.local_hosting.enabled = true;
        let context = egui::Context::default();
        app.state
            .dispatch(crate::tabs::AppCommand::OpenProfiles, &context);
        let tab = app.state.active();
        let request = egui::Id::new("partial-insert");
        screens::install_local_profile_catalog_request_for_test(
            &context,
            tab,
            request,
            None,
            &candidate,
            Some("typed-later-name"),
        );
        let editor = screens::local_profile_save_owner(&context, tab, request).unwrap();
        let writer = app.configuration_reloader.profile_publication_save_handle();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let recipe = catalog_recipe(&candidate).unwrap();
        let result = register_catalog_with_save(
            &root,
            CatalogRegistration {
                expected: &expected,
                logical: &logical,
                consent: &consent,
                name: candidate.identifier(),
                recipe: &recipe,
                enabled: true,
                explicit_enable: true,
            },
            &cancel,
            || {
                let saved = writer.save_transition(None, &candidate, &cancel).unwrap();
                // Another selected namespace was created after our absent-namespace
                // proof. The first attempt must not substitute or overwrite it.
                festerm_sessiond::host_control::SessionControl::existing_only(&root.join("daemon"))
                    .unwrap()
                    .set_profile(
                        festerm_host_protocol::LogicalSessionId::new(),
                        &festerm_host_protocol::OperationId::new().to_string(),
                        "unrelated",
                        festerm_host_protocol::Recipe::default(),
                        false,
                    )
                    .unwrap();
                cancel.store(true, std::sync::atomic::Ordering::Release);
                ConfigurationCommit::<_, crate::configuration_startup::PublicationSaveError>::KnownSaved(saved)
            },
        );
        let (_sender, receiver) = mpsc::channel();
        let pending = ProfileExport {
            tab: Some(tab),
            request,
            target: None,
            profile: candidate.clone(),
            configuration_path: Some(path.clone()),
            receiver,
            recovery: None,
            catalog: Some(CatalogOnly {
                previous: None,
                expected: expected.clone(),
                explicit_enable: true,
                reconcile: false,
                editor: Some(editor),
            }),
            recovery_owner: Some(RecoveryOwner {
                alive: writer.owner_liveness(),
                writer,
            }),
            recovery_thread: None,
            cancel,
            next: None,
            reconcile_stale: false,
        };
        app.finish_catalog_save(pending, result, &context);
        assert_eq!(
            app.state.configuration().profile("saved-profile"),
            Some(&candidate)
        );
        assert!(app
            .local_hosting
            .catalog_failures
            .contains_key(&logical.to_string()));
        let read_request = egui::Id::new("read-retained-attempt");
        let edit = catalog_edit_from_screen(&context, tab, read_request, false);
        assert_eq!(edit.original_id.as_deref(), Some("saved-profile"));
        assert_eq!(edit.profile.identifier(), "typed-later-name");
        let before_config = std::fs::read(&path).unwrap();
        let before_catalog = std::fs::read(root.join("daemon/host-sessions.json")).unwrap();
        app.save_local_hosted_profile_using(
            tab,
            read_request,
            edit,
            &context,
            |_, _| panic!("read check cannot write"),
            |_| Ok(None),
            Some(root.clone()),
            Some(expected.clone()),
        );
        let mut read = app.local_hosting.profile_export.take().unwrap();
        assert!(read.catalog.as_ref().unwrap().reconcile);
        read.recovery_thread.take().unwrap().join().unwrap();
        let ProfileCompletion::CatalogReconcile(result) = read.receiver.try_recv().unwrap() else {
            panic!("read result");
        };
        assert_eq!(
            result.as_ref().unwrap(),
            &festerm_sessiond::host_control::CatalogReconciliation::ConfirmedNotApplied
        );
        app.finish_catalog_reconcile(read, result, &context);
        assert_eq!(std::fs::read(&path).unwrap(), before_config);
        assert_eq!(
            std::fs::read(root.join("daemon/host-sessions.json")).unwrap(),
            before_catalog
        );
        let next_request = egui::Id::new("fresh-user-save");
        let not_opted_in = catalog_edit_from_screen(&context, tab, next_request, false);
        assert!(!not_opted_in.expose && !not_opted_in.explicit_enable);
        assert_eq!(not_opted_in.profile.identifier(), "typed-later-name");
        let next = catalog_edit_from_screen(&context, tab, next_request, true);
        app.save_local_hosted_profile_using(
            tab,
            next_request,
            next,
            &context,
            |_, _| panic!("guarded worker owns commit"),
            |_| Ok(None),
            Some(root.clone()),
            Some(store.snapshot().unwrap()),
        );
        let mut save = app
            .local_hosting
            .profile_export
            .take()
            .expect("fresh explicit save");
        assert!(!save.catalog.as_ref().unwrap().reconcile);
        save.recovery_thread.take().unwrap().join().unwrap();
        let ProfileCompletion::Catalog(result) = save.receiver.try_recv().unwrap() else {
            panic!("save result");
        };
        app.finish_catalog_save(save, *result, &context);
        let saved = Configuration::load_from_path(&path).unwrap();
        let profile = saved.profile("typed-later-name").unwrap();
        assert_eq!(
            binding(profile).unwrap().installation(),
            logical.to_string()
        );
        assert_eq!(binding(profile).unwrap().consent(), consent);
        assert!(saved.profile("saved-profile").is_none());
        assert_eq!(
            app.state.configuration().profile("typed-later-name"),
            Some(profile)
        );
        assert!(
            app.local_hosting.catalog_failures.is_empty()
                && app.local_hosting.catalog_retries.is_empty()
        );
        let journal: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("daemon/host-sessions.json")).unwrap())
                .unwrap();
        assert!(
            journal["sessions"].as_object().unwrap().is_empty(),
            "catalog saves never start shells"
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn catalog_save_adopts_known_insert_after_cancel_without_replaying_or_new_identity() {
        catalog_save_adoption_fixture(false);
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn catalog_save_adopts_known_fact_and_retains_exact_failed_cas_after_cancel() {
        catalog_save_adoption_fixture(true);
    }

    #[cfg(feature = "local-host-settings")]
    fn catalog_save_adoption_fixture(churn: bool) {
        use crate::configuration_startup::ConfigurationReloader;
        use festerm_host_setup::{
            lifecycle::{
                OrdinaryAccess, Origin as HostOrigin, Settings, Startup, Store as HostStore,
            },
            local_profiles::{
                register_catalog_with_save, CatalogRegistration, ConfigurationCommit,
            },
        };
        let fixture = festerm_sessiond::private_storage::private_test_directory();
        let root = fixture.path().join("host");
        let store = HostStore::create(
            &root,
            HostOrigin::Desktop,
            Settings {
                friendly_name: "controlled".into(),
                allow_creation: false,
                allow_session_termination: false,
                startup: Startup::Manual,
                ordinary_access: OrdinaryAccess::OwnerOnly,
                filesystem: None,
            },
        )
        .unwrap();
        let expected = store.snapshot().unwrap();
        let logical = festerm_host_protocol::LogicalSessionId::new();
        let consent = festerm_host_protocol::OperationId::new().to_string();
        let profile = Profile::local("controlled", "controlled-shell", vec![], None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "controlled-shell")
            .unwrap()
            .with_local_tunnel_hosting(Some(
                LocalTunnelHosting::for_catalog(logical.to_string(), &consent, churn).unwrap(),
            ))
            .unwrap();
        let candidate = Profile::local("saved-name", "changed-controlled-shell", vec![], None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "controlled-shell")
            .unwrap()
            .with_local_tunnel_hosting(binding(&profile).cloned())
            .unwrap();
        let old = churn.then_some(profile);
        let configuration = Configuration::new(old.iter().cloned().collect()).unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration.clone());
        let path = fixture.path().join("config.toml");
        configuration.save_to_path(&path).unwrap();
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());
        let writer = app.configuration_reloader.profile_publication_save_handle();
        let sessions =
            festerm_sessiond::host_control::SessionControl::existing_only(&root.join("daemon"))
                .unwrap();
        let registered = old.as_ref().unwrap_or(&candidate);
        sessions
            .set_profile(
                logical.clone(),
                &consent,
                registered.identifier(),
                catalog_recipe(registered).unwrap(),
                churn,
            )
            .unwrap();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let recipe = catalog_recipe(&candidate).unwrap();
        let result = register_catalog_with_save(
            &root,
            CatalogRegistration {
                expected: &expected,
                logical: &logical,
                consent: &consent,
                name: candidate.identifier(),
                recipe: &recipe,
                enabled: churn,
                explicit_enable: false,
            },
            &cancel,
            || {
                let saved = writer
                    .save_transition(old.as_ref(), &candidate, &cancel)
                    .unwrap();
                if churn {
                    sessions
                        .set_profile(
                            logical.clone(),
                            &consent,
                            "changed-target",
                            festerm_host_protocol::Recipe::default(),
                            false,
                        )
                        .unwrap();
                }
                cancel.store(true, std::sync::atomic::Ordering::Release);
                ConfigurationCommit::<_, crate::configuration_startup::PublicationSaveError>::KnownSaved(saved)
            },
        );
        let (_sender, receiver) = mpsc::channel();
        let context = egui::Context::default();
        app.state
            .dispatch(crate::tabs::AppCommand::OpenProfiles, &context);
        let tab = app.state.active();
        let request = egui::Id::new("catalog-save-adoption");
        screens::install_local_profile_catalog_request_for_test(
            &context,
            tab,
            request,
            old.as_ref().map(Profile::identifier),
            &candidate,
            Some("typed-after-submit"),
        );
        let editor = screens::local_profile_save_owner(&context, tab, request);
        let pending = ProfileExport {
            tab: Some(tab),
            request,
            target: None,
            profile: candidate.clone(),
            configuration_path: Some(path.clone()),
            receiver,
            recovery: None,
            catalog: Some(CatalogOnly {
                previous: old,
                expected: expected.clone(),
                explicit_enable: false,
                reconcile: false,
                editor,
            }),
            recovery_owner: Some(RecoveryOwner {
                alive: writer.owner_liveness(),
                writer: writer.clone(),
            }),
            recovery_thread: None,
            cancel,
            next: None,
            reconcile_stale: false,
        };
        app.finish_catalog_save(pending, result, &context);
        let retained_edit =
            catalog_edit_from_screen(&context, tab, egui::Id::new("next-draft"), false);
        assert_eq!(
            retained_edit.original_id.as_deref(),
            Some(candidate.identifier())
        );
        assert_eq!(retained_edit.profile.identifier(), "typed-after-submit");
        assert_eq!(
            app.state.configuration().profile(candidate.identifier()),
            Some(&candidate)
        );
        assert_eq!(
            Configuration::load_from_path(&path)
                .unwrap()
                .profile(candidate.identifier()),
            Some(&candidate)
        );
        assert!(writer
            .adopt_commit(
                &Configuration::load_from_path(&path).unwrap(),
                candidate.identifier(),
                |_| panic!("already adopted")
            )
            .is_ok_and(|adopted| !adopted));
        if churn {
            let failed = app
                .local_hosting
                .catalog_failures
                .get(&logical.to_string())
                .unwrap();
            assert_eq!(failed.profile, candidate);
            assert_eq!(failed.expected, expected);
            assert_eq!(failed.prior.enabled(), Some(true));
            assert_eq!(
                failed.error,
                festerm_sessiond::host_control::ControlError::Stale
            );
            assert_eq!(binding(&failed.profile).unwrap().consent(), consent);
            assert_eq!(
                binding(&failed.profile).unwrap().installation(),
                logical.to_string()
            );
            assert!(
                app.state.configuration().profile("controlled").is_none(),
                "known rename must remove the old display identifier"
            );
            let before_config = std::fs::read(&path).unwrap();
            let before_catalog = std::fs::read(root.join("daemon/host-sessions.json")).unwrap();
            let context = egui::Context::default();
            let read_tab = app.state.active();
            let read_request = egui::Id::new("readonly-catalog-check");
            screens::install_local_profile_catalog_request_for_test(
                &context,
                read_tab,
                read_request,
                Some(candidate.identifier()),
                &candidate,
                None,
            );
            app.save_local_hosted_profile_using(
                read_tab,
                read_request,
                LocalProfileEdit {
                    original_id: Some(candidate.identifier().into()),
                    profile: candidate.clone(),
                    expose: true,
                    explicit_enable: false,
                },
                &context,
                |_, _| panic!("retained attempt must not replay catalog write"),
                |_| Ok(None),
                Some(root.clone()),
                None,
            );
            let mut check = app
                .local_hosting
                .profile_export
                .take()
                .expect("Save reaches read-only reconciliation");
            assert!(check.catalog.as_ref().unwrap().reconcile);
            check.recovery_thread.take().unwrap().join().unwrap();
            let ProfileCompletion::CatalogReconcile(result) = check.receiver.try_recv().unwrap()
            else {
                panic!("read-only result");
            };
            assert_eq!(
                result.unwrap(),
                festerm_sessiond::host_control::CatalogReconciliation::Changed
            );
            app.finish_catalog_reconcile(
                check,
                Ok(festerm_sessiond::host_control::CatalogReconciliation::Changed),
                &context,
            );
            assert_eq!(std::fs::read(&path).unwrap(), before_config);
            assert_eq!(
                std::fs::read(root.join("daemon/host-sessions.json")).unwrap(),
                before_catalog
            );
            assert!(app
                .local_hosting
                .catalog_failures
                .contains_key(&logical.to_string()));
        } else {
            assert!(app.local_hosting.catalog_failures.is_empty());
        }
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn absent_lifecycle_catalog_save_preserves_profile_and_host_root() {
        use crate::configuration_startup::ConfigurationReloader;
        let fixture = festerm_sessiond::private_storage::private_test_directory();
        let host = fixture.path().join("desktop-host");
        let path = fixture.path().join("config.toml");
        let configuration = Configuration::empty();
        configuration.save_to_path(&path).unwrap();
        let before = std::fs::read(&path).unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());
        app.local_hosting.enabled = true;
        let candidate = Profile::local("controlled", "controlled-shell", Vec::new(), None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "controlled-shell")
            .unwrap();
        let id = candidate.identifier().to_owned();
        let context = egui::Context::default();
        app.state
            .dispatch(crate::tabs::AppCommand::OpenProfiles, &context);
        let tab = app.state.active();
        let request = egui::Id::new("absent-lifecycle-save");
        screens::install_local_profile_catalog_request_for_test(
            &context, tab, request, None, &candidate, None,
        );
        let edit = catalog_edit_from_screen(&context, tab, request, true);
        app.save_local_hosted_profile_using(
            tab,
            request,
            edit,
            &context,
            |profile, enabled| {
                sync_profile_catalog_using(profile, enabled, || {
                    festerm_sessiond::host_control::SessionControl::existing_only(
                        &host.join("daemon"),
                    )
                    .map_err(|_| "The protected remote profile catalog is unavailable.")
                })
            },
            |_| Ok(None),
            Some(host.clone()),
            None,
        );
        let saved = Configuration::load_from_path(&path).unwrap();
        let saved_binding = saved.profile(&id).and_then(binding).is_some();
        assert!(
            !host.exists(),
            "Save must refuse absent lifecycle before catalog initialization; saved_binding={saved_binding}, catalog_written={}",
            host.join("daemon/host-sessions.json").exists()
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert!(app.state.configuration().profile(&id).is_none());
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn startup_catalog_observation_leaves_fresh_desktop_host_initializable() {
        use festerm_host_setup::lifecycle::{
            OrdinaryAccess, Origin as HostOrigin, Phase as HostPhase, Settings, Startup,
            Store as HostStore,
        };
        let fixture = festerm_sessiond::private_storage::private_test_directory();
        let host = fixture.path().join("desktop-host");
        let catalog = catalog_observer_at(&host.join("daemon")).unwrap();
        assert_eq!(
            catalog.profile_status(
                &festerm_host_protocol::LogicalSessionId::new(),
                &festerm_host_protocol::OperationId::new().to_string()
            ),
            Ok(None)
        );
        assert!(
            !host.exists(),
            "startup inspection must not strand a recordless host root"
        );
        let store = HostStore::create(
            &host,
            HostOrigin::Desktop,
            Settings {
                friendly_name: "Local host".into(),
                allow_creation: false,
                allow_session_termination: false,
                startup: Startup::Manual,
                ordinary_access: OrdinaryAccess::ProviderOwner,
                filesystem: None,
            },
        )
        .unwrap();
        assert_eq!(store.snapshot().unwrap().phase, HostPhase::Disabled);
        assert!(!host.join("daemon").exists());
    }

    #[test]
    fn local_catalog_route_precedes_legacy_and_refuses_missing_or_unknown_authority() {
        let (old, grant, _) = fixture();
        let catalog =
            LocalTunnelHosting::for_catalog(old.installation(), old.consent(), true).unwrap();
        let revision = festerm_host_protocol::Epoch::new(3).unwrap();
        for binding in [&old, &catalog] {
            assert!(
                matches!(select_local_route(binding,Ok(Some((revision,false))),||panic!("catalog must not read legacy")),Ok(LocalProfileRoute::Catalog(r,false)) if r==revision)
            );
            assert!(
                select_local_route(binding, Err("corrupt or foreign catalog"), || panic!(
                    "unknown catalog cannot fall through"
                ))
                .is_err()
            );
        }
        assert!(select_local_route(&catalog, Ok(None), || panic!(
            "catalog marker must not select a sibling"
        ))
        .is_err());
        let LocalProfileRoute::Legacy(selected) =
            select_local_route(&old, Ok(None), || Ok(grant.clone())).unwrap()
        else {
            panic!("verified legacy route")
        };
        assert_eq!(*selected, grant);
        for failure in [
            GrantReadFailure::Missing,
            GrantReadFailure::ForeignConsent,
            GrantReadFailure::Unavailable,
        ] {
            assert!(select_local_route(&old, Ok(None), || Err(failure)).is_err());
        }
    }

    #[test]
    fn catalog_save_keeps_logical_identity_when_unshared_and_updates_disabled_recipe() {
        let (old, _, previous) = fixture();
        let revision = festerm_host_protocol::Epoch::new(4).unwrap();
        let edited = Profile::local("fixture", "changed-shell", vec!["--new-arg".into()], None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "fixture")
            .unwrap();
        let mut controller = Controller {
            enabled: true,
            ..Default::default()
        };
        let (saved, _) = controller
            .prepare_with_catalog(edited, Some(&previous), false, false, None, |_| {
                Ok(Some((revision, true)))
            })
            .unwrap();
        let saved_binding = binding(&saved).unwrap();
        assert!(saved_binding.is_catalog() && !saved_binding.enabled());
        assert_eq!(saved_binding.installation(), old.installation());
        assert_eq!(saved_binding.consent(), old.consent());
        let called = std::cell::Cell::new(false);
        sync_saved_catalog(&saved, |profile, enabled| {
            called.set(true);
            assert!(!enabled, "Save must never re-expose this profile");
            let recipe = catalog_recipe(profile).unwrap();
            assert_eq!(recipe.shell.as_deref(), Some("changed-shell"));
            assert_eq!(recipe.args, ["--new-arg"]);
            Ok(())
        })
        .unwrap();
        assert!(called.get());
        assert!(controller.queue.is_empty() && controller.pending.is_none());
        let (saved_again, _) = controller
            .prepare_with_catalog(saved.clone(), Some(&saved), false, false, None, |_| {
                Ok(Some((revision, false)))
            })
            .unwrap();
        assert_eq!(binding(&saved_again), binding(&saved));
        assert!(controller
            .prepare_with_catalog(saved.clone(), Some(&saved), false, false, None, |_| Ok(
                None
            ))
            .is_err());
        assert!(controller
            .prepare_with_catalog(saved.clone(), Some(&saved), true, true, None, |_| Ok(None))
            .is_err());
        assert!(controller
            .prepare_with_catalog(saved.clone(), Some(&saved), false, false, None, |_| Err(
                "corrupt"
            ))
            .is_err());
    }

    #[cfg(feature = "local-host-settings")]
    fn publication_fixture() -> (FesTermApp, tempfile::TempDir, Profile, ProfileExport) {
        use crate::configuration_startup::ConfigurationReloader;
        let original = Profile::local("Original", "existing-shell", Vec::new(), None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "original-live")
            .unwrap();
        let configuration = Configuration::new(vec![original.clone()]).unwrap();
        let mut app = FesTermApp::for_test_with_configuration(configuration);
        let fixture = tempfile::tempdir().unwrap();
        let path = fixture.path().join("config.toml");
        app.configuration_reloader = ConfigurationReloader::from_path_for_test(path.clone());
        app.local_hosting.enabled = true;

        // Arrange the existing post-preflight boundary: the exact live target was
        // selected, but the later worker refuses before any native binding/effect.
        // No helper, vault, global state or sibling shell is used by this fixture.
        let (candidate, _) = app
            .local_hosting
            .prepare_with_catalog(original.clone(), Some(&original), true, true, None, |_| {
                Ok(None)
            })
            .unwrap();
        let intent = PendingProfilePublication::new(
            binding(&candidate).unwrap().clone(),
            "1".repeat(64),
            publication_recipe_digest(&candidate).unwrap(),
        )
        .unwrap();
        let durable =
            preserve_publication_route(candidate.clone(), Some(&original), intent).unwrap();
        let replacement = app
            .state
            .configuration()
            .with_edited_profile(Some(original.identifier()), durable.clone());
        assert!(app.apply_configuration_save(
            replacement,
            super::super::ConfigurationStartupStatus::ProfileSaveFailure,
            ConfigurationReloader::save_profile,
        ));
        let (sender, receiver) = mpsc::channel();
        drop(sender);
        let tab = TabId::next_for_test();
        let pending = ProfileExport {
            tab: Some(tab),
            request: egui::Id::new("publication fixture"),
            target: Some(super::super::desktop_remote_access::ShareTarget {
                tab,
                profile: Some(original.identifier().into()),
                lifecycle_generation: 7,
                identity: festerm_sessiond::NativeSessionIdentity {
                    name: "original-live".into(),
                    pid: std::process::id(),
                    created_at_unix_ms: 42,
                    endpoint: "fixture-only".into(),
                },
                source: None,
            }),
            profile: durable,
            configuration_path: Some(path.clone()),
            receiver,
            recovery: None,
            catalog: None,
            recovery_owner: None,
            #[cfg(test)]
            recovery_thread: None,
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            next: None,
            reconcile_stale: false,
        };
        (app, fixture, original, pending)
    }

    #[cfg(feature = "local-host-settings")]
    fn failed_first_live_profile_publication_keeps_local_route(failure: &str) {
        let (mut app, fixture, original, pending) = publication_fixture();
        let path = fixture.path().join("config.toml");
        let context = egui::Context::default();
        assert!(!app.finish_profile_export(pending, Err(failure.into()), &context));
        let saved = Configuration::load_from_path(&path).unwrap();
        let saved = saved.profile(original.identifier()).unwrap();
        assert_eq!(
            saved.as_local().unwrap().persistence(),
            original.as_local().unwrap().persistence()
        );
        assert_eq!(
            binding(saved), binding(&original),
            "a failed first live publication must not promote pending intent into the local routing binding"
        );
        let current = app
            .state
            .configuration()
            .profile(original.identifier())
            .unwrap();
        assert_eq!(binding(current), binding(&original));
        assert_eq!(
            current.as_local().unwrap().persistence(),
            original.as_local().unwrap().persistence()
        );
        assert!(app.local_hosting.profile_export.is_none());
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn failed_first_live_profile_publication_busy_preserves_original_local_route() {
        failed_first_live_profile_publication_keeps_local_route(
            "CurrentAdmission/Busy before effect",
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn failed_first_live_profile_publication_master_off_preserves_original_local_route() {
        failed_first_live_profile_publication_keeps_local_route(
            "CurrentAdmission/Revoked while master Off",
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn pending_publication_unknown_restart_never_authorizes_replay_or_deletion() {
        let (mut app, fixture, original, pending) = publication_fixture();
        let intent = publication_intent(&pending.profile).unwrap().clone();
        app.finish_profile_export_using(
            pending,
            Err(ExportError {
                message: "Busy after possible effect".into(),
                may_have_effect: true,
            }),
            &egui::Context::default(),
            true,
            |_| panic!("failed publication cannot promote"),
        );
        let reloaded = Configuration::load_from_path(fixture.path().join("config.toml")).unwrap();
        let saved = reloaded.profile(original.identifier()).unwrap();
        assert_eq!(publication_intent(saved), Some(&intent));
        assert_eq!(binding(saved), binding(&original));
        assert!(!publication_retry_is_current(
            &intent,
            app.local_hosting.retryable_publication.as_ref()
        ));
        let restarted = Controller::default();
        assert!(!publication_retry_is_current(
            &intent,
            restarted.retryable_publication.as_ref()
        ));
        let context = egui::Context::default();
        app.delete_profile(original.identifier(), &context);
        let deadline = Instant::now() + Duration::from_secs(2);
        while app.local_hosting.profile_export.is_some() {
            app.poll_profile_operation(&context);
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app
            .state
            .configuration()
            .profile(original.identifier())
            .is_some());
        assert!(app
            .secure_storage_feedback
            .unwrap()
            .contains("Deletion was refused"));
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn retired_or_unreadable_config_intent_only_denies_late_publication() {
        let (_app, fixture, original, pending) = publication_fixture();
        let path = fixture.path().join("config.toml");
        assert!(publication_intent_is_current(Some(&path), &pending.profile));
        Configuration::new(vec![original])
            .unwrap()
            .save_to_path(&path)
            .unwrap();
        assert!(!publication_intent_is_current(
            Some(&path),
            &pending.profile
        ));
        std::fs::write(&path, "not valid configuration").unwrap();
        assert!(!publication_intent_is_current(
            Some(&path),
            &pending.profile
        ));
        std::fs::remove_file(&path).unwrap();
        assert!(!publication_intent_is_current(
            Some(&path),
            &pending.profile
        ));
        assert!(!publication_intent_is_current(None, &pending.profile));
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn pending_publication_before_effect_retry_is_exact_and_memory_only() {
        let (mut app, fixture, original, pending) = publication_fixture();
        let intent = publication_intent(&pending.profile).unwrap().clone();
        app.finish_profile_export_using(
            pending,
            Err(ExportError {
                message: "Busy before effect".into(),
                may_have_effect: false,
            }),
            &egui::Context::default(),
            true,
            |_| panic!("refusal cannot promote"),
        );
        assert!(publication_retry_is_current(
            &intent,
            app.local_hosting.retryable_publication.as_ref()
        ));
        let changed = PendingProfilePublication::new(
            intent.candidate().clone(),
            "2".repeat(64),
            intent.recipe_digest().into(),
        )
        .unwrap();
        assert!(!publication_retry_is_current(
            &changed,
            app.local_hosting.retryable_publication.as_ref()
        ));
        let reloaded = Configuration::load_from_path(fixture.path().join("config.toml")).unwrap();
        let saved = reloaded.profile(original.identifier()).unwrap();
        assert_eq!(publication_intent(saved), Some(&intent));
        assert!(!publication_retry_is_current(
            publication_intent(saved).unwrap(),
            Controller::default().retryable_publication.as_ref()
        ));
        assert_eq!(binding(saved), None); // helper repair cannot select/create a catalog sibling.
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn pending_publication_promotes_only_exact_confirmed_success() {
        let (mut app, fixture, original, pending) = publication_fixture();
        let candidate = publication_intent(&pending.profile)
            .unwrap()
            .candidate()
            .clone();
        app.finish_profile_export_using(pending, Ok(()), &egui::Context::default(), true, |_| {
            Ok(true)
        });
        let saved = Configuration::load_from_path(fixture.path().join("config.toml")).unwrap();
        let saved = saved.profile(original.identifier()).unwrap();
        assert_eq!(binding(saved), Some(&candidate));
        assert!(publication_intent(saved).is_none());
        assert_eq!(
            saved.as_local().unwrap().persistence(),
            original.as_local().unwrap().persistence()
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn blocked_recovery_worker_keeps_ui_poll_and_cancel_live_without_saving() {
        let (mut app, fixture, original, pending) = publication_fixture();
        let profile = pending.profile.clone();
        let tab = pending.tab.unwrap();
        let request = pending.request;
        let context = egui::Context::default();
        screens::install_local_profile_request_for_test(&context, tab, request, &profile);
        let writer = app.configuration_reloader.profile_publication_save_handle();
        let worker_profile = profile.clone();
        let (ready, waiting) = mpsc::channel();
        let (resume, blocked) = mpsc::channel();
        let action = RecoveryAction::Save(Box::new(LocalProfileEdit {
            original_id: Some(original.identifier().into()),
            profile: original.clone(),
            expose: false,
            explicit_enable: true,
        }));
        let operation = ProfileExport::recovery(
            Some(tab),
            request,
            profile.clone(),
            None,
            action,
            app.configuration_reloader.profile_publication_path(),
            writer.clone(),
            &context,
            move |cancel| {
                ready.send(()).unwrap();
                blocked.recv_timeout(Duration::from_secs(5)).unwrap();
                RecoveryResult::saved(writer.save(&worker_profile, &worker_profile, &cancel))
            },
        );
        let cancel = operation.cancel.clone();
        app.local_hosting.profile_export = Some(operation);
        waiting.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(!app.poll_profile_operation(&context));
        assert!(
            app.local_hosting.profile_export.is_some(),
            "poll must not wait for the blocked probe"
        );
        assert!(
            !cancel.load(std::sync::atomic::Ordering::Acquire),
            "only the real Cancel should fence this request"
        );
        screens::clear_profiles_screen_state(&context, tab);
        app.poll_profile_operation(&context);
        assert!(cancel.load(std::sync::atomic::Ordering::Acquire));
        assert!(
            app.local_hosting.profile_export.is_some(),
            "Cancel must not wait for the blocked probe"
        );
        resume.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.local_hosting.profile_export.is_some() {
            app.poll_profile_operation(&context);
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        let disk = Configuration::load_from_path(fixture.path().join("config.toml")).unwrap();
        assert_eq!(disk.profile(original.identifier()), Some(&profile));
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn committed_recovery_blocks_stale_autosave_and_adopts_fact_after_cancel() {
        let (mut app, fixture, original, pending) = publication_fixture();
        let profile = pending.profile.clone();
        let tab = pending.tab.unwrap();
        let request = pending.request;
        let context = egui::Context::default();
        screens::install_local_profile_request_for_test(&context, tab, request, &profile);
        let writer = app.configuration_reloader.profile_publication_save_handle();
        let worker_profile = profile.clone();
        let replacement = original.clone();
        let (ready, waiting) = mpsc::channel();
        let (resume, blocked) = mpsc::channel();
        let action = RecoveryAction::Save(Box::new(LocalProfileEdit {
            original_id: Some(original.identifier().into()),
            profile: original.clone(),
            expose: false,
            explicit_enable: true,
        }));
        app.local_hosting.profile_export = Some(ProfileExport::recovery(
            Some(tab),
            request,
            profile.clone(),
            None,
            action,
            app.configuration_reloader.profile_publication_path(),
            writer.clone(),
            &context,
            move |cancel| {
                let result =
                    RecoveryResult::saved(writer.save(&worker_profile, &replacement, &cancel));
                ready.send(()).unwrap();
                blocked.recv_timeout(Duration::from_secs(5)).unwrap();
                result
            },
        ));
        waiting.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(
            !app.apply_configuration_save(
                Ok(app.state.configuration().clone()),
                super::super::ConfigurationStartupStatus::WorkspaceSaveFailure,
                super::super::ConfigurationReloader::save_workspace
            ),
            "ordinary autosave must not restore old pending intent after worker commit"
        );
        screens::clear_profiles_screen_state(&context, tab);
        let live_other = Profile::local("OtherLive", "other-live", vec![], None).unwrap();
        app.state.replace_configuration(
            app.state
                .configuration()
                .with_edited_profile(None, live_other.clone())
                .unwrap(),
        );
        resume.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.local_hosting.profile_export.is_some() {
            app.poll_profile_operation(&context);
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(
            app.state.configuration().profile(original.identifier()),
            Some(&original)
        );
        assert_eq!(
            app.state.configuration().profile("OtherLive"),
            Some(&live_other)
        );
        assert!(app.apply_configuration_save(
            Ok(app.state.configuration().clone()),
            super::super::ConfigurationStartupStatus::WorkspaceSaveFailure,
            super::super::ConfigurationReloader::save_workspace
        ));
        let disk = Configuration::load_from_path(fixture.path().join("config.toml")).unwrap();
        assert_eq!(disk.profile(original.identifier()), Some(&original));
        assert!(publication_intent(disk.profile(original.identifier()).unwrap()).is_none());
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn dropped_recovery_owner_latches_known_commit_for_surviving_source_clones() {
        let (mut app, fixture, original, pending) = publication_fixture();
        let expected = pending.profile.clone();
        let old_configuration = app.state.configuration().clone();
        let writer = app.configuration_reloader.profile_publication_save_handle();
        let worker_expected = expected.clone();
        let replacement = original.clone();
        let (ready, waiting) = mpsc::channel();
        let (resume, blocked) = mpsc::channel();
        app.local_hosting.profile_export = Some(ProfileExport::recovery(
            None,
            egui::Id::new("drop-after-commit"),
            expected,
            None,
            RecoveryAction::Delete(original.identifier().into()),
            app.configuration_reloader.profile_publication_path(),
            writer.clone(),
            &egui::Context::default(),
            move |cancel| {
                let result =
                    RecoveryResult::saved(writer.save(&worker_expected, &replacement, &cancel));
                ready.send(()).unwrap();
                blocked.recv_timeout(Duration::from_secs(5)).unwrap();
                result
            },
        ));
        waiting.recv_timeout(Duration::from_secs(5)).unwrap();
        let surviving = app.configuration_reloader.clone();
        drop(app); // actual owner Drop, not merely editor Cancel.
        assert_eq!(
            surviving.save_gate_state(),
            crate::configuration_startup::SaveGateState::ReconciliationRequired
        );
        assert!(surviving
            .save_workspace(&old_configuration)
            .0
            .save_reconciliation_required());
        resume.send(()).unwrap();
        let disk = Configuration::load_from_path(fixture.path().join("config.toml")).unwrap();
        assert_eq!(disk.profile(original.identifier()), Some(&original));
        let fresh = crate::configuration_startup::ConfigurationReloader::from_path_for_test(
            fixture.path().join("config.toml"),
        );
        assert!(
            fresh.save_workspace(&disk).0.was_saved(),
            "restart/reload of the selected fact is the explicit recovery path"
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn completed_recovery_owner_drop_with_contended_gate_still_requires_reconciliation() {
        let (mut app, fixture, original, pending) = publication_fixture();
        let expected = pending.profile.clone();
        let stale = app.state.configuration().clone();
        let writer = app.configuration_reloader.profile_publication_save_handle();
        let replacement = original.clone();
        app.local_hosting.profile_export = Some(ProfileExport::recovery(
            None,
            egui::Id::new("completed-drop"),
            expected.clone(),
            None,
            RecoveryAction::Delete(original.identifier().into()),
            app.configuration_reloader.profile_publication_path(),
            writer.clone(),
            &egui::Context::default(),
            move |cancel| RecoveryResult::saved(writer.save(&expected, &replacement, &cancel)),
        ));
        app.local_hosting
            .profile_export
            .as_mut()
            .unwrap()
            .recovery_thread
            .take()
            .unwrap()
            .join()
            .unwrap();
        let surviving = app.configuration_reloader.clone();
        let gate = surviving.hold_save_gate_for_test();
        drop(app); // sender already exited; this Drop must not wait for the gate.
        assert!(!*gate);
        drop(gate);
        assert_eq!(
            surviving.save_gate_state(),
            crate::configuration_startup::SaveGateState::ReconciliationRequired
        );
        assert!(surviving
            .save_workspace(&stale)
            .0
            .save_reconciliation_required());
        assert_eq!(
            Configuration::load_from_path(fixture.path().join("config.toml"))
                .unwrap()
                .profile(original.identifier()),
            Some(&original)
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn conflicting_late_recovery_keeps_new_profile_and_blocks_stale_writes() {
        let (mut app, fixture, original, mut operation) = publication_fixture();
        let expected = operation.profile.clone();
        let writer = app.configuration_reloader.profile_publication_save_handle();
        let saved = writer
            .save(
                &expected,
                &original,
                &std::sync::atomic::AtomicBool::new(false),
            )
            .unwrap();
        operation.recovery_owner = Some(RecoveryOwner {
            alive: writer.owner_liveness(),
            writer,
        });
        operation.recovery = Some(RecoveryAction::Delete(original.identifier().into()));
        operation.tab = None;
        operation.target = None;
        let changed = Profile::local(original.identifier(), "newer-shell", vec![], None).unwrap();
        app.state.replace_configuration(
            app.state
                .configuration()
                .with_edited_profile(Some(original.identifier()), changed.clone())
                .unwrap(),
        );
        app.finish_profile_recovery(
            operation,
            RecoveryResult {
                saved: Some(saved),
                status: Some(super::super::ConfigurationStartupStatus::ProfileSaved),
                outcome: Ok(()),
            },
            &egui::Context::default(),
        );
        assert_eq!(
            app.state.configuration().profile(original.identifier()),
            Some(&changed)
        );
        assert!(app
            .configuration_reloader
            .save_workspace(app.state.configuration())
            .0
            .save_reconciliation_required());
        assert_eq!(
            Configuration::load_from_path(fixture.path().join("config.toml"))
                .unwrap()
                .profile(original.identifier()),
            Some(&original)
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn recovery_adoption_never_reenables_current_ui_privacy_denials() {
        use crate::automation::preferences::{Shared, Values};
        let (mut app, fixture, original, mut operation) = publication_fixture();
        let expected = operation.profile.clone();
        let tab = operation.tab.unwrap();
        let configured = app
            .state
            .configuration()
            .with_interface_settings(
                app.state
                    .configuration()
                    .interface_settings()
                    .clone()
                    .with_mcp_enabled(true)
                    .with_javascript_enabled(true),
            )
            .unwrap()
            .with_session_recording_enabled(true)
            .unwrap();
        configured
            .save_to_path(fixture.path().join("config.toml"))
            .unwrap();
        app.state.replace_configuration(configured);
        let preferences = Shared::new(Values {
            mcp: true,
            javascript: true,
        });
        app.configuration_reloader
            .set_automation_preferences(preferences.clone());
        app.configuration_reloader
            .initialize_recording_preference(true);
        let writer = app.configuration_reloader.profile_publication_save_handle();
        let saved = writer
            .save(
                &expected,
                &original,
                &std::sync::atomic::AtomicBool::new(false),
            )
            .unwrap();
        operation.recovery_owner = Some(RecoveryOwner {
            alive: writer.owner_liveness(),
            writer,
        });
        assert!(saved.interface_settings().mcp_enabled() && saved.session_recording_enabled());
        preferences.save_failed(Values {
            mcp: false,
            javascript: false,
        });
        app.configuration_reloader.disable_recording_preference();
        operation.recovery = Some(RecoveryAction::Save(Box::new(LocalProfileEdit {
            original_id: Some(original.identifier().into()),
            profile: original,
            expose: true,
            explicit_enable: true,
        })));
        operation.target = None;
        let context = egui::Context::default();
        screens::install_local_profile_request_for_test(
            &context,
            tab,
            operation.request,
            &expected,
        );
        app.finish_profile_recovery(
            operation,
            RecoveryResult {
                saved: Some(saved),
                status: Some(super::super::ConfigurationStartupStatus::ProfileSaved),
                outcome: Ok(()),
            },
            &context,
        );
        assert!(!app.state.configuration().interface_settings().mcp_enabled());
        assert!(!app
            .state
            .configuration()
            .interface_settings()
            .javascript_enabled());
        assert!(!app.state.configuration().session_recording_enabled());
        assert_eq!(
            preferences.effective(),
            Values {
                mcp: false,
                javascript: false
            }
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn recovery_writer_preserves_fresh_disk_denials_and_ui_keeps_live_denials() {
        use crate::automation::preferences::{Shared, Values};
        let (mut app, fixture, original, pending) = publication_fixture();
        let profile = pending.profile.clone();
        let path = fixture.path().join("config.toml");
        let preferences = Shared::new(Values {
            mcp: true,
            javascript: true,
        });
        app.configuration_reloader
            .set_automation_preferences(preferences.clone());
        app.configuration_reloader
            .initialize_recording_preference(true);
        let writer = app.configuration_reloader.profile_publication_save_handle();
        preferences.reset();
        app.configuration_reloader.disable_recording_preference();
        let unrelated = Profile::local("Other", "other", vec![], None).unwrap();
        let disk = Configuration::load_from_path(&path)
            .unwrap()
            .with_edited_profile(None, unrelated.clone())
            .unwrap();
        disk.save_to_path(&path).unwrap();
        let saved = writer
            .save(
                &profile,
                &original,
                &std::sync::atomic::AtomicBool::new(false),
            )
            .unwrap();
        assert!(
            !saved.interface_settings().mcp_enabled()
                && !saved.interface_settings().javascript_enabled()
                && !saved.session_recording_enabled()
        );
        assert_eq!(saved.profile("Other"), Some(&unrelated));
        let tab = pending.tab.unwrap();
        let context = egui::Context::default();
        screens::install_local_profile_request_for_test(&context, tab, pending.request, &profile);
        let on = saved;
        let operation = ProfileExport::recovery(
            Some(tab),
            pending.request,
            profile,
            None,
            RecoveryAction::Save(Box::new(LocalProfileEdit {
                original_id: Some(original.identifier().into()),
                profile: original,
                expose: true,
                explicit_enable: true,
            })),
            Some(path),
            writer.clone(),
            &context,
            |_| RecoveryResult::refused("unused"),
        );
        app.finish_profile_recovery(
            operation,
            RecoveryResult {
                saved: Some(on),
                status: Some(super::super::ConfigurationStartupStatus::ProfileSaved),
                outcome: Ok(()),
            },
            &context,
        );
        assert!(!app.state.configuration().interface_settings().mcp_enabled());
        assert!(!app
            .state
            .configuration()
            .interface_settings()
            .javascript_enabled());
        assert_eq!(
            preferences.effective(),
            Values {
                mcp: false,
                javascript: false
            }
        );
        assert_eq!(app.state.configuration().profile("Other"), Some(&unrelated));
        assert!(app
            .configuration_reloader
            .save_workspace(app.state.configuration())
            .0
            .was_saved());
        assert_eq!(
            Configuration::load_from_path(fixture.path().join("config.toml"))
                .unwrap()
                .profile("Other"),
            Some(&unrelated)
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn pending_profile_compare_save_merges_unrelated_disk_profiles_and_denies_changed_intent() {
        for changed in [false, true] {
            let (mut app, fixture, original, pending) = publication_fixture();
            let path = fixture.path().join("config.toml");
            let disk = Configuration::load_from_path(&path).unwrap();
            let unrelated = Profile::local("Other", "other-shell", vec![], None).unwrap();
            let mut disk = disk.with_edited_profile(None, unrelated.clone()).unwrap();
            if changed {
                disk = disk
                    .with_edited_profile(Some(original.identifier()), original.clone())
                    .unwrap();
            }
            disk.save_to_path(&path).unwrap();
            app.finish_profile_export_using(
                pending,
                Ok(()),
                &egui::Context::default(),
                true,
                |_| Ok(true),
            );
            let saved = Configuration::load_from_path(&path).unwrap();
            assert_eq!(saved.profile("Other"), Some(&unrelated));
            if changed {
                assert_eq!(saved.profile(original.identifier()), Some(&original));
                assert!(publication_intent(
                    app.state
                        .configuration()
                        .profile(original.identifier())
                        .unwrap()
                )
                .is_some());
            } else {
                assert!(binding(saved.profile(original.identifier()).unwrap()).is_some());
                assert!(
                    publication_intent(saved.profile(original.identifier()).unwrap()).is_none()
                );
            }
        }
    }

    #[test]
    fn pending_retirement_preserves_enabled_route_until_ordinary_off_reduces_it() {
        let old = LocalTunnelHosting::for_catalog(
            "550e8400-e29b-41d4-a716-446655440000",
            "550e8400-e29b-41d4-a716-446655440001",
            true,
        )
        .unwrap();
        let original = Profile::local("original", "shell", vec![], None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "original-live")
            .unwrap()
            .with_local_tunnel_hosting(Some(old))
            .unwrap();
        let retired = original.clone(); // retirement clears intent and keeps the active route.
        let mut controller = Controller {
            enabled: true,
            ..Default::default()
        };
        let (disabled, _) = controller
            .prepare_with_catalog(original, Some(&retired), false, false, None, |_| {
                Ok(Some((festerm_host_protocol::Epoch::new(1).unwrap(), true)))
            })
            .unwrap();
        assert!(binding(&retired).unwrap().enabled());
        assert!(
            !binding(&disabled).unwrap().enabled(),
            "Off must continue through the ordinary reduction after retirement"
        );
        assert_eq!(
            binding(&disabled).unwrap().installation(),
            binding(&retired).unwrap().installation()
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn pending_publication_completion_cannot_overwrite_a_later_profile_edit() {
        let (mut app, fixture, original, pending) = publication_fixture();
        let changed = Profile::local(original.identifier(), "later-shell", Vec::new(), None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "original-live")
            .unwrap()
            .with_pending_profile_publication(publication_intent(&pending.profile).cloned())
            .unwrap();
        assert!(app.apply_configuration_save(
            app.state
                .configuration()
                .with_edited_profile(Some(original.identifier()), changed.clone()),
            super::super::ConfigurationStartupStatus::ProfileSaveFailure,
            super::super::ConfigurationReloader::save_profile
        ));
        app.finish_profile_export_using(pending, Ok(()), &egui::Context::default(), true, |_| {
            panic!("stale config cannot promote")
        });
        let saved = Configuration::load_from_path(fixture.path().join("config.toml")).unwrap();
        assert_eq!(saved.profile(original.identifier()), Some(&changed));
        assert_eq!(
            app.state.configuration().profile(original.identifier()),
            Some(&changed)
        );
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn pending_publication_save_failure_and_absent_catalog_retain_original_route() {
        for confirmed in [false, true] {
            let (mut app, fixture, original, pending) = publication_fixture();
            let intent = publication_intent(&pending.profile).unwrap().clone();
            if confirmed {
                let path = fixture.path().join("config.toml");
                std::fs::remove_file(&path).unwrap();
                std::fs::create_dir(&path).unwrap(); // fail the actual configuration publication.
            }
            app.finish_profile_export_using(
                pending,
                Ok(()),
                &egui::Context::default(),
                true,
                |_| Ok(confirmed),
            );
            let current = app
                .state
                .configuration()
                .profile(original.identifier())
                .unwrap();
            assert_eq!(binding(current), binding(&original));
            assert_eq!(publication_intent(current), Some(&intent));
            assert!(!publication_retry_is_current(
                &intent,
                app.local_hosting.retryable_publication.as_ref()
            ));
        }
    }

    #[cfg(feature = "local-host-settings")]
    #[test]
    fn pending_publication_cancel_source_change_and_master_off_never_promote() {
        for (master, cancelled, same_source) in [
            (Some(false), false, true),
            (None, false, true),
            (Some(true), true, true),
            (Some(true), false, false),
        ] {
            let eligible = publication_can_promote(master, cancelled, same_source);
            assert!(!eligible);
            let (mut app, _fixture, original, pending) = publication_fixture();
            app.finish_profile_export_using(
                pending,
                Ok(()),
                &egui::Context::default(),
                eligible,
                |_| panic!("ineligible publication cannot be confirmed/promoted"),
            );
            let current = app
                .state
                .configuration()
                .profile(original.identifier())
                .unwrap();
            assert_eq!(binding(current), binding(&original));
            assert!(publication_intent(current).is_some());
        }
        assert!(publication_can_promote(Some(true), false, true));
    }

    #[test]
    fn new_catalog_save_marks_only_routing_and_retains_legacy_save_behavior() {
        let mut controller = Controller {
            enabled: true,
            ..Default::default()
        };
        let profile = Profile::local("new", "shell", Vec::new(), None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "new")
            .unwrap();
        let (saved, new) = controller
            .prepare_with_catalog(profile, None, true, true, None, |_| {
                panic!("no prior catalog to read")
            })
            .unwrap();
        assert!(new && binding(&saved).unwrap().is_catalog());
        assert!(controller.queue.is_empty() && controller.pending.is_none());
        let (_, _, legacy) = fixture();
        let (disabled, _) = controller
            .prepare_with_catalog(legacy.clone(), Some(&legacy), false, false, None, |_| {
                Ok(None)
            })
            .unwrap();
        assert!(!binding(&disabled).unwrap().is_catalog());
        sync_saved_catalog(&disabled, |_, _| {
            panic!("legacy save must not invent a catalog grant")
        })
        .unwrap();
    }

    #[test]
    fn catalog_profile_never_queues_legacy_cloud_host_start() {
        let (old, _, profile) = fixture();
        let profile = profile
            .with_local_tunnel_hosting(Some(
                LocalTunnelHosting::for_catalog(old.installation(), old.consent(), true).unwrap(),
            ))
            .unwrap();
        let configuration = Configuration::new(vec![profile.clone()]).unwrap();
        let mut controller = Controller {
            enabled: true,
            master_access: Some(true),
            ..Default::default()
        };
        controller.reconcile_master_access(&configuration, true);
        controller.reconcile_master_access(&configuration, false);
        assert!(controller.queue.is_empty());
        controller.enqueue(Work::Ensure(Box::new(profile), 1024));
        controller.start_pending(&configuration, &egui::Context::default());
        assert!(
            controller.pending.is_none()
                && controller.helpers.is_none()
                && controller.queue.is_empty()
        );
    }

    fn fixture() -> (LocalTunnelHosting, Consent, Profile) {
        let binding = LocalTunnelHosting::new(
            "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
            "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
            true,
        )
        .unwrap();
        let grant = serde_json::from_value(serde_json::json!({
            "version": 1,
            "installation": binding.installation(),
            "consent": binding.consent(),
            "spawn_fingerprint": "spawn-v1:fixture",
            "phase": "exposed",
            "session_name": "fixture",
            "target": null,
            "cloud_reservation": {
                "account": "42",
                "name": "festerm-aaaaaaaaaaaa4aaa8aaaaaaaaaaaaaaa",
                "ownership_label": "festerm-owned-bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb"
            },
            "cloud": null,
            "creation_pending": false,
            "creation_submitted": false,
            "worker_stopped": false,
            "failure": null
        }))
        .unwrap();
        let profile = Profile::local("fixture", "shell", Vec::new(), None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "fixture")
            .unwrap()
            .with_local_tunnel_hosting(Some(binding.clone()))
            .unwrap();
        (binding, grant, profile)
    }

    #[test]
    fn hosted_takeover_pins_active_consent_and_the_recorded_generation() {
        let (_, mut grant, profile) = fixture();
        let root = profile_hosting::hosted_runtime().unwrap();
        let target = Target {
            runtime_root: root.clone(),
            name: "fixture".into(),
            pid: 123,
            generation: 456,
            endpoint: "fixture-endpoint".into(),
        };
        grant.hosted_launch = Some(HostedLaunch {
            runtime_root: root,
            legacy: None,
        });
        grant.target = Some(target.clone());
        assert_eq!(takeover_target(&profile, &grant).unwrap(), target);

        grant.phase = Phase::Revoked;
        assert!(takeover_target(&profile, &grant).is_err());
        grant.phase = Phase::Exposed;
        grant.target.as_mut().unwrap().runtime_root = PathBuf::from("/other/sessiond");
        assert!(takeover_target(&profile, &grant).is_err());
        grant.target = None;
        assert!(takeover_target(&profile, &grant).is_err());
        grant.consent = uuid::Uuid::new_v4().to_string();
        assert!(takeover_target(&profile, &grant).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn hosted_takeover_rejects_stale_identity_and_invalidated_configuration() {
        use fs2::FileExt;
        let fixture = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(fixture.path()).unwrap();
        let pid = std::process::id();
        let generation = 456;
        let endpoint = root.join(format!("{pid}-{generation}.sock"));
        std::fs::write(&endpoint, b"").unwrap();
        let lease = std::fs::File::create(root.join(format!("lease-{pid}-{generation}"))).unwrap();
        lease.lock_exclusive().unwrap();
        std::fs::write(
            root.join("registry.json"),
            serde_json::to_vec(&serde_json::json!({"sessions": {"fixture": {
                "name": "fixture", "pid": pid, "socket": endpoint,
                "created_at_unix_ms": generation
            }}}))
            .unwrap(),
        )
        .unwrap();
        let target = Target {
            runtime_root: root,
            name: "fixture".into(),
            pid,
            generation,
            endpoint: endpoint.to_string_lossy().into_owned(),
        };
        let invalid = std::sync::atomic::AtomicBool::new(false);
        assert!(attach_selected_target(
            &target,
            festerm_session::noop_session_event_notifier(),
            true,
            Some(&invalid)
        )
        .err()
        .unwrap()
        .contains("profile changed"));
        let valid = std::sync::atomic::AtomicBool::new(true);
        assert!(attach_selected_target(
            &target,
            festerm_session::noop_session_event_notifier(),
            true,
            Some(&valid)
        )
        .is_err());
        assert!(!valid.load(std::sync::atomic::Ordering::Acquire));
        assert!(attach_selected_target(
            &target,
            festerm_session::noop_session_event_notifier(),
            true,
            Some(&valid)
        )
        .err()
        .unwrap()
        .contains("profile changed"));
        let mut stale = target;
        stale.generation += 1;
        assert!(attach_selected_target(
            &stale,
            festerm_session::noop_session_event_notifier(),
            true,
            None
        )
        .is_err());
    }

    #[test]
    fn loaded_hosting_grant_rejects_a_changed_session_name() {
        let (_, grant, _) = fixture();
        assert!(validate_loaded_session_name("fixture", &grant).is_ok());
        let error = validate_loaded_session_name("different", &grant).unwrap_err();
        assert!(error.contains("no session was attached or started"));
    }

    #[test]
    fn prepared_hosting_remembers_a_legacy_session_that_exits_before_commit() {
        let fixture = trusted_hosting_fixture();
        let root = trusted_hosting_root(&fixture);
        let legacy = root.join("legacy").join("sessiond");
        std::fs::create_dir_all(&legacy).unwrap();
        let pid = std::process::id();
        let generation = 42;
        let endpoint = legacy.join(format!("{pid}-{generation}.sock"));
        std::fs::write(&endpoint, b"").unwrap();
        let lease =
            std::fs::File::create(legacy.join(format!("lease-{pid}-{generation}"))).unwrap();
        fs2::FileExt::lock_exclusive(&lease).unwrap();
        let registry = serde_json::json!({ "sessions": { "fixture": {
            "name": "fixture",
            "pid": pid,
            "socket": endpoint,
            "created_at_unix_ms": generation
        } } });
        std::fs::write(
            legacy.join("registry.json"),
            serde_json::to_vec(&registry).unwrap(),
        )
        .unwrap();
        let product = if cfg!(windows) { "fesTerm" } else { "festerm" };
        let hosted = root.join("protected").join(product).join("sessiond");
        let launch = initial_hosted_launch_in(&legacy, hosted, "fixture").unwrap();
        let expected = launch.legacy.clone().unwrap();
        let installation = uuid::Uuid::new_v4().to_string();
        let consent = uuid::Uuid::new_v4().to_string();
        let store = Store::open(&root.join("consent"), &installation, true).unwrap();
        store
            .prepare_hosted(&consent, "spawn-v1:fixture", "fixture", launch)
            .unwrap();

        drop(lease);
        assert!(legacy_session_in(&legacy, "fixture").unwrap().is_none());
        let committed = store.commit_requested(&consent).unwrap();
        assert_eq!(deferred_restart(&committed), Some(&expected));
        assert_eq!(committed.failure, Some(Failure::RestartRequired));
        assert_eq!(deferred_restart(&store.read().unwrap()), Some(&expected));
    }

    #[test]
    fn hosting_preparation_waits_for_an_inflight_legacy_start() {
        let fixture = trusted_hosting_fixture();
        let root = trusted_hosting_root(&fixture);
        let legacy = root.join("legacy").join("sessiond");
        std::fs::create_dir_all(&legacy).unwrap();
        let guard = festerm_sessiond::lock_legacy_start_in(&legacy, "fixture").unwrap();
        let product = if cfg!(windows) { "fesTerm" } else { "festerm" };
        let hosted = root.join("protected").join(product).join("sessiond");
        let (started_tx, started_rx) = mpsc::channel();
        let (result_tx, result_rx) = mpsc::channel();
        let thread_legacy = legacy.clone();
        let worker = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            result_tx
                .send(initial_hosted_launch_in(&thread_legacy, hosted, "fixture"))
                .unwrap();
        });
        started_rx.recv().unwrap();
        assert!(matches!(
            result_rx.recv_timeout(Duration::from_millis(50)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        let pid = std::process::id();
        let generation = 42;
        let endpoint = legacy.join(format!("{pid}-{generation}.sock"));
        std::fs::write(&endpoint, b"").unwrap();
        let lease =
            std::fs::File::create(legacy.join(format!("lease-{pid}-{generation}"))).unwrap();
        fs2::FileExt::lock_exclusive(&lease).unwrap();
        let registry = serde_json::json!({ "sessions": { "fixture": {
            "name": "fixture",
            "pid": pid,
            "socket": endpoint,
            "created_at_unix_ms": generation
        } } });
        std::fs::write(
            legacy.join("registry.json"),
            serde_json::to_vec(&registry).unwrap(),
        )
        .unwrap();
        drop(guard);
        let launch = result_rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
            .unwrap();
        worker.join().unwrap();
        let selected = launch.legacy.unwrap();
        assert_eq!(selected.pid, pid);
        assert_eq!(selected.generation, generation);
        drop(lease);
    }

    #[test]
    fn fresh_approval_checks_deferred_exit_without_stopping_a_session() {
        const CHILD: &str = "FESTERM_TEST_FRESH_AFTER_EXIT";
        if std::env::var_os(CHILD).is_none() {
            let fixture = trusted_hosting_fixture();
            let root = trusted_hosting_root(&fixture)
                .join("legacy")
                .join("sessiond");
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "app::profile_hosting::tests::fresh_approval_checks_deferred_exit_without_stopping_a_session",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .env("FESTERM_SESSIOND_RUNTIME_ROOT", root)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "isolated recovery test failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }

        let namespace = profile_hosting::namespace().unwrap();
        festerm_sessiond::prepare_native_runtime(&namespace.join("installations")).unwrap();
        let legacy_root = festerm_sessiond::runtime_root().unwrap();
        let hosted_root = profile_hosting::hosted_runtime().unwrap();
        let helpers = staging::Helpers {
            setup: PathBuf::new(),
            cli: PathBuf::new(),
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        for (pid, expected_error) in [
            (std::process::id(), "profile_host.restart_required"),
            (i32::MAX as u32, "profile_host.command_mismatch"),
        ] {
            let installation = uuid::Uuid::new_v4().to_string();
            let consent = uuid::Uuid::new_v4().to_string();
            let binding = LocalTunnelHosting::new(&installation, &consent, true).unwrap();
            let shell = if cfg!(windows) {
                std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into())
            } else {
                "/bin/sh".into()
            };
            let profile = Profile::local("fixture", &shell, Vec::new(), None)
                .unwrap()
                .with_persistence(PersistenceProviderKind::FestermSessiond, "fixture")
                .unwrap()
                .with_local_tunnel_hosting(Some(binding.clone()))
                .unwrap();
            let verified_fingerprint = fingerprint(&profile).unwrap();
            let saved_fingerprint = if pid == std::process::id() {
                &verified_fingerprint
            } else {
                "spawn-v1:fixture"
            };
            let expected = Target {
                runtime_root: legacy_root.clone(),
                name: "fixture".into(),
                pid,
                generation: 42,
                endpoint: format!("session-{pid}-42"),
            };
            let store = Store::open(
                &profile_hosting::installation_path(&installation).unwrap(),
                &installation,
                true,
            )
            .unwrap();
            store
                .prepare_hosted(
                    &consent,
                    saved_fingerprint,
                    "fixture",
                    HostedLaunch {
                        runtime_root: hosted_root.clone(),
                        legacy: Some(expected.clone()),
                    },
                )
                .unwrap();
            store.commit_requested(&consent).unwrap();
            let result = runtime.block_on(execute(
                &helpers,
                Work::FreshAfterExit(Box::new(profile), 1024, expected.clone()),
                &CancellationToken::new(),
            ));
            assert_eq!(result.err().as_deref(), Some(expected_error));
            assert_eq!(deferred_restart(&store.read().unwrap()), Some(&expected));
        }
    }

    #[test]
    fn ambiguous_loaded_profiles_cannot_queue_hosting_work() {
        let profile = Profile::local("hosted", "shell", Vec::new(), None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "shared")
            .unwrap()
            .with_local_tunnel_hosting(Some(
                LocalTunnelHosting::new(
                    "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
                    "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
                    true,
                )
                .unwrap(),
            ))
            .unwrap();
        let ordinary = Profile::local("ordinary", "shell", Vec::new(), None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "shared")
            .unwrap();
        let configuration = Configuration::new(vec![profile.clone(), ordinary]).unwrap();
        let mut controller = Controller {
            master_access: Some(true),
            ..Controller::default()
        };
        controller.enqueue(Work::Ensure(Box::new(profile.clone()), 1024));
        controller.start_pending(&configuration, &egui::Context::default());
        assert!(controller.pending.is_none());
        assert!(controller.queue.is_empty());
        assert_eq!(
            controller
                .errors
                .get(binding(&profile).unwrap().installation()),
            Some(&"profile_host.profile_conflict".to_owned())
        );
    }

    #[cfg(unix)]
    #[test]
    fn preparation_rejects_an_oversized_hosted_endpoint() {
        const CHILD: &str = "FESTERM_TEST_LONG_HOSTED_ENDPOINT";
        if std::env::var_os(CHILD).is_none() {
            let fixture = tempfile::tempdir().unwrap();
            let root = std::fs::canonicalize(fixture.path())
                .unwrap()
                .join("long-hosting-path".repeat(6))
                .join("sessiond");
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "app::profile_hosting::tests::preparation_rejects_an_oversized_hosted_endpoint",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .env("FESTERM_SESSIOND_RUNTIME_ROOT", root)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "isolated hosting preflight failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }

        let namespace = profile_hosting::namespace().unwrap();
        assert!(initial_hosted_launch("fixture")
            .unwrap_err()
            .contains("too long"));
        assert!(!namespace.exists());
    }

    #[cfg(unix)]
    #[test]
    fn short_hosted_root_fits_a_typical_macos_home() {
        assert!(verify_hosted_endpoint_capacity(Path::new(
            "/Users/example/.local/state/festerm/h/festerm/sessiond"
        ))
        .is_ok());
    }

    #[test]
    fn a_status_poll_cannot_swallow_explicit_hosting_work() {
        let (binding, _, profile) = fixture();
        let (_, receiver) = mpsc::channel();
        let mut controller = Controller {
            pending: Some(Pending {
                work: Work::Status(binding),
                receiver,
                cancel: CancellationToken::new(),
            }),
            ..Default::default()
        };
        controller.enqueue(Work::Ensure(Box::new(profile.clone()), 1024));
        assert!(matches!(controller.queue.front(), Some(Work::Ensure(..))));
        controller.enqueue(Work::Login(Box::new(Work::Ensure(Box::new(profile), 1024))));
        assert!(matches!(controller.queue.front(), Some(Work::Login(_))));
        assert_eq!(controller.queue.len(), 1);
    }

    #[test]
    fn unverifiable_consent_blocks_profile_removal_instead_of_skipping_revocation() {
        assert!(revocation_grant(Err(GrantReadFailure::Unavailable)).is_err());
        assert!(revocation_grant(Err(GrantReadFailure::Missing))
            .unwrap()
            .is_none());
        assert!(revocation_grant(Err(GrantReadFailure::ForeignConsent))
            .unwrap()
            .is_none());
        let (_, grant, _) = fixture();
        assert_eq!(revocation_grant(Ok(grant.clone())).unwrap(), Some(grant));
    }

    #[test]
    fn queued_removal_cannot_be_replaced_by_ensure_or_login_for_hosting() {
        let (binding, _, profile) = fixture();
        let mut controller = Controller::default();
        controller.enqueue(Work::Remove(binding));
        controller.enqueue(Work::Ensure(Box::new(profile.clone()), 1024));
        controller.enqueue(Work::Login(Box::new(Work::Ensure(Box::new(profile), 1024))));
        assert_eq!(controller.queue.len(), 1);
        assert!(matches!(controller.queue.front(), Some(Work::Remove(_))));
    }

    #[test]
    fn an_unreferenced_host_cannot_be_removed_after_its_profile_reappears() {
        let (binding, mut grant, profile) = fixture();
        let loaded = Configuration::new(vec![profile]).unwrap();
        for phase in [Phase::Exposed, Phase::Prepared] {
            grant.phase = phase;
            assert!(unreferenced_active(
                &Configuration::empty(),
                binding.installation(),
                &grant
            ));
            assert!(!unreferenced_active(
                &loaded,
                binding.installation(),
                &grant
            ));
        }
        assert!(references_grant(
            &loaded,
            binding.installation(),
            binding.consent()
        ));
    }

    #[test]
    fn uncertain_creation_remains_visible_without_a_transient_failure_code() {
        let (_, mut grant, _) = fixture();
        grant.creation_pending = true;
        grant.creation_submitted = true;
        grant.phase = Phase::CleanupPending;
        grant.failure = None;
        let message = phase_message(&grant);
        assert!(message.contains("unconfirmed"));
        assert!(message.contains("old reservation stays tracked"));
    }

    #[test]
    fn cloud_browser_removal_requires_a_qualified_reserved_candidate() {
        let (_, mut grant, _) = fixture();
        let name = grant.cloud_reservation.as_ref().unwrap().name.clone();
        assert!(!cloud_candidate(&grant, &name));
        assert!(!cloud_candidate(&grant, &format!("{name}.")));
        assert!(!cloud_candidate(&grant, "unrelated.usw3"));
        assert!(cloud_candidate(&grant, &format!("{name}.usw3")));
        grant.cloud = Some(profile_hosting::CloudIdentity {
            qualified_id: format!("{name}.use2"),
            incarnation: None,
        });
        assert!(!cloud_candidate(&grant, &format!("{name}.usw3")));
        assert!(cloud_candidate(&grant, &format!("{name}.use2")));
    }

    #[test]
    fn unknown_inventory_cannot_fall_back_to_unmanaged_cloud_deletion() {
        let mut inventory = LocalInventory::default();
        assert!(inventory.cloud_grant("foreign.usw3").unwrap().is_none());
        inventory.truncated = true;
        assert!(inventory.cloud_grant("foreign.usw3").is_err());
        inventory.truncated = false;
        inventory
            .entries
            .push((uuid::Uuid::new_v4().to_string(), None));
        assert!(inventory.cloud_grant("foreign.usw3").is_err());
    }
}
