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
    tab: TabId,
    request: egui::Id,
    target: super::desktop_remote_access::ShareTarget,
    profile: Profile,
    receiver: mpsc::Receiver<Result<(), String>>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    next: Option<(TabId, egui::Id, Profile)>,
    reconcile_stale: bool,
}

#[cfg(feature = "local-host-settings")]
impl ProfileExport {
    fn start(
        tab: TabId,
        request: egui::Id,
        profile: Profile,
        target: super::desktop_remote_access::ShareTarget,
        context: &egui::Context,
    ) -> Self {
        let (sender, receiver) = mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_profile = profile.clone();
        let worker_target = target.clone();
        let worker_cancel = cancel.clone();
        let wake = context.clone();
        std::thread::spawn(move || {
            let outcome = sync_live_profile(&worker_profile, &worker_target, &worker_cancel);
            let _ = sender.send(outcome);
            wake.request_repaint();
        });
        Self {
            tab,
            request,
            target,
            profile,
            receiver,
            cancel,
            next: None,
            reconcile_stale: false,
        }
    }
}

#[cfg(feature = "local-host-settings")]
impl Drop for ProfileExport {
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Release);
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
fn catalog_control() -> Result<festerm_sessiond::host_control::SessionControl, &'static str> {
    let root = super::desktop_remote_access::Controller::state_root()
        .ok_or("Remote-access storage is unavailable on this system.")?
        .join("daemon");
    festerm_sessiond::host_control::SessionControl::existing_only(&root)
        .map_err(|_| "The protected remote profile catalog is unavailable.")
}

#[cfg(not(feature = "local-host-settings"))]
fn catalog_control() -> Result<festerm_sessiond::host_control::SessionControl, &'static str> {
    Err("Computer-level local hosting is unavailable in this build.")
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
    let Some(binding) = binding(profile) else {
        return Ok(None);
    };
    let logical = binding
        .installation()
        .to_owned()
        .try_into()
        .map_err(|_| "The local profile identity is invalid.")?;
    catalog_observer()?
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

fn sync_profile_catalog(profile: &Profile, enabled: bool) -> Result<(), &'static str> {
    let binding = binding(profile).ok_or("The profile has no remote-access identity.")?;
    let logical = binding
        .installation()
        .to_owned()
        .try_into()
        .map_err(|_| "The local profile identity is invalid.")?;
    let recipe = catalog_recipe(profile)?;
    catalog_control()?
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
) -> Result<(), String> {
    let binding = binding(profile).ok_or("The profile has no remote-access identity.")?;
    if binding.enabled() && cancel.load(std::sync::atomic::Ordering::Acquire) {
        return Err("Profile export was cancelled.".into());
    }
    let root = super::desktop_remote_access::Controller::state_root()
        .ok_or("Remote-access storage is unavailable.")?;
    let source = target
        .source
        .as_ref()
        .ok_or("This running shell does not support sharing. No replacement shell was started.")?;
    // A catalog-owned generation already belongs to this protected namespace.
    if source.runtime_root() == root.join("daemon") {
        if catalog_status(profile).map_err(str::to_owned)?.is_none() {
            return Err("The running shell has no matching protected profile entry. No replacement shell was registered.".into());
        }
        return sync_profile_catalog(profile, binding.enabled()).map_err(str::to_owned);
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
        || !binding.enabled() || !cancel.load(std::sync::atomic::Ordering::Acquire))
        .map(|_| ())
        .map_err(|failure| {
            // These finite enums contain no source paths, identities or credentials.
            tracing::warn!(stage = ?failure.stage, error = ?failure.error, "live profile export refused");
            if failure.error == festerm_host_setup::private_session_sharing::Error::Unsupported {
            "This running shell uses an older helper that cannot safely toggle profile export. It was retained without starting a replacement shell.".to_owned()
        } else {
            "The exact running shell could not be exported. No replacement shell was started; retry Save after checking remote access.".to_owned()
        }
        })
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

#[cfg(feature = "local-host-settings")]
fn connect_catalog_profile(
    profile: &Profile,
    revision: festerm_host_protocol::Epoch,
    enabled: bool,
    size: festerm_session::TerminalSize,
    scrollback: usize,
    notifier: std::sync::Arc<dyn festerm_session::SessionEventNotifier>,
    allow_start: bool,
) -> Result<festerm_sessiond::PersistentSession, String> {
    let binding = binding(profile).ok_or("profile_host.binding")?;
    let logical = binding
        .installation()
        .to_owned()
        .try_into()
        .map_err(|_| "profile_host.binding")?;
    let recipe = catalog_recipe(profile)?;
    let root = super::desktop_remote_access::Controller::state_root()
        .ok_or("Remote-access storage is unavailable on this system.")?;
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
    .map_err(|error| error.to_string())?;
    let target = Target {
        runtime_root: target.runtime_root,
        name: target.identity.name,
        pid: target.identity.pid,
        generation: target.identity.created_at_unix_ms,
        endpoint: target.identity.endpoint,
    };
    attach_target(&target, notifier)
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
) -> Result<festerm_sessiond::PersistentSession, String> {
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
) -> (Result<festerm_sessiond::PersistentSession, String>, bool) {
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
) -> Result<festerm_sessiond::PersistentSession, String> {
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
            return attach_target(target, notifier);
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
            return attach_target(&current, notifier);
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
        return attach_target(target, notifier);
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
    attach_target(&target, notifier)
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

    pub(super) fn set_master_access(&mut self, configuration: &Configuration, enabled: bool) {
        self.master_access = Some(enabled);
        self.reconcile_master_access(configuration, enabled);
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
            let catalog = catalog_status(previous)?;
            if old.enabled() && catalog.is_some() {
                sync_profile_catalog(previous, false)?;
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

    fn prepare(
        &mut self,
        profile: Profile,
        previous: Option<&Profile>,
        expose: bool,
        explicit_enable: bool,
        _selected_account: Option<&str>,
    ) -> Result<(Profile, bool), &'static str> {
        self.prepare_with_catalog(
            profile,
            previous,
            expose,
            explicit_enable,
            _selected_account,
            catalog_status,
        )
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
        let LocalProfileEdit {
            original_id,
            profile,
            expose,
            explicit_enable,
        } = edit;
        let previous = original_id
            .as_deref()
            .and_then(|id| self.state.configuration().profile(id))
            .cloned();
        #[cfg(feature = "local-host-settings")]
        if let Some(pending) = &self.local_hosting.profile_export {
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
                    match legacy_session(persistence.session_name()) {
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
        let plan = validate_hosted_names(
            self.state.configuration(),
            original_id.as_deref(),
            &profile,
            expose,
        )
        .and_then(|_| {
            #[cfg(feature = "local-host-settings")]
            if live_target.is_some() {
                return self.local_hosting.prepare_with_catalog(
                    profile,
                    previous.as_ref(),
                    expose,
                    explicit_enable,
                    None,
                    |previous| {
                        let status = catalog_status(previous)?;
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
            self.local_hosting
                .prepare(profile, previous.as_ref(), expose, explicit_enable, None)
        });
        let outcome = match plan {
            Err(message) => Err(message.to_owned()),
            Ok((profile, _prepared)) => {
                let replacement = self
                    .state
                    .configuration()
                    .with_edited_profile(original_id.as_deref(), profile.clone());
                if self.apply_configuration_save(
                    replacement,
                    super::ConfigurationStartupStatus::ProfileSaveFailure,
                    super::ConfigurationReloader::save_profile,
                ) {
                    #[cfg(feature = "local-host-settings")]
                    if let Some(mut target) = live_target
                        .filter(|_| binding(&profile).is_some_and(LocalTunnelHosting::is_catalog))
                    {
                        target.profile = Some(profile.identifier().to_owned());
                        self.local_hosting.profile_export = Some(ProfileExport::start(
                            tab_id, request, profile, target, context,
                        ));
                        return;
                    }
                    sync_saved_catalog(&profile, sync_profile_catalog).map_err(str::to_owned)
                } else {
                    Err(self.configuration_status.settings_message().to_owned())
                }
            }
        };
        screens::report_local_profile_save_outcome(context, tab_id, request, outcome);
    }

    pub(super) fn poll_local_hosts(&mut self, context: &egui::Context) {
        #[cfg(feature = "local-host-settings")]
        if let Some(pending) = &self.local_hosting.profile_export {
            if self
                .state
                .configuration()
                .profile(pending.profile.identifier())
                != Some(&pending.profile)
                || !self
                    .state
                    .local_share_targets()
                    .iter()
                    .any(|current| same_export_source(&pending.target, current))
            {
                pending
                    .cancel
                    .store(true, std::sync::atomic::Ordering::Release);
            }
            let outcome = match pending.receiver.try_recv() {
                Ok(outcome) => Some(outcome),
                Err(mpsc::TryRecvError::Disconnected) => Some(Err("Profile export could not be confirmed. Retry Save to reconcile the exact shell.".into())),
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if let Some(outcome) = outcome {
                let mut pending = self
                    .local_hosting
                    .profile_export
                    .take()
                    .expect("pending export");
                if let Some((tab, request, profile)) = pending.next.take() {
                    let mut target = pending.target.clone();
                    target.profile = Some(profile.identifier().to_owned());
                    self.local_hosting.profile_export =
                        Some(ProfileExport::start(tab, request, profile, target, context));
                    return;
                }
                if pending.cancel.load(std::sync::atomic::Ordering::Acquire)
                    && binding(&pending.profile).is_some_and(LocalTunnelHosting::enabled)
                {
                    if let Ok(disabled) = pending.profile.clone().with_local_tunnel_hosting(
                        binding(&pending.profile).map(|binding| binding.with_enabled(false)),
                    ) {
                        let mut reduction = ProfileExport::start(
                            pending.tab,
                            pending.request,
                            disabled,
                            pending.target.clone(),
                            context,
                        );
                        reduction.reconcile_stale = true;
                        self.local_hosting.profile_export = Some(reduction);
                        return;
                    }
                }
                let outcome = if pending.reconcile_stale && outcome.is_ok() {
                    Err("The profile or running shell changed. Its captured export was withdrawn; retry Save for the current shell.".into())
                } else {
                    outcome
                };
                screens::report_local_profile_save_outcome(
                    context,
                    pending.tab,
                    pending.request,
                    outcome,
                );
            }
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
                        confirmed = ui.button("Revoke and remove").clicked();
                        let cancel = ui.button("Cancel");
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
                    confirmed = ui.button(if new_shell { "Start new shell and expose" } else { "Recreate tunnel" }).clicked();
                    let cancel = ui.button("Cancel");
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
