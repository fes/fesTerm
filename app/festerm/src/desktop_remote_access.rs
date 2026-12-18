//! Foreground desktop consent, never a recipe loader or a daemon authority.
#[path = "desktop_remote_access/automatic.rs"]
mod automatic;
#[cfg(test)]
#[path = "desktop_remote_access/automatic_tests.rs"]
mod automatic_tests;
#[path = "desktop_remote_access/diagnostics.rs"]
mod diagnostics;
#[path = "desktop_remote_access/native.rs"]
mod native;
#[cfg(test)]
#[path = "desktop_remote_access/tests.rs"]
mod tests;
#[path = "desktop_remote_access/view.rs"]
mod view;
pub(crate) use diagnostics::show as show_diagnostics;
pub(crate) use view::show;
pub(crate) use view::show_session_sharing;

use eframe::egui;
use festerm_host_setup::{
    cloud::CleanupContext,
    diagnostics::HostSetupDiagnostic,
    lifecycle::{OrdinaryAccess, Origin, Phase, Settings, Snapshot, Startup},
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
        Arc, Mutex, OnceLock,
    },
};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Default, Eq, PartialEq)]
pub struct FileAccessDraft {
    pub enabled: bool,
    pub root: PathBuf,
    pub locations: Option<Vec<PathBuf>>,
    pub start_root: Option<usize>,
    pub start_in: String,
    pub write: bool,
    pub delete: bool,
}
impl std::fmt::Debug for FileAccessDraft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileAccessDraft")
            .field("enabled", &self.enabled)
            .field("root", &"[private folder]")
            .field("locations", &"[private folders]")
            .field("start_root", &self.start_root)
            .field("start_in", &"[private folder]")
            .field("write", &self.write)
            .field("delete", &self.delete)
            .finish()
    }
}
impl FileAccessDraft {
    fn from_policy(policy: Option<&festerm_tunnel_bridge::file_protocol::Policy>) -> Self {
        match policy {
            Some(policy) => {
                let (start_root, start_in) = if let Some(locations) = &policy.locations {
                    (
                        locations.start.as_ref().map(|start| start.root),
                        locations
                            .start
                            .as_ref()
                            .filter(|start| start.path.as_str() != "/")
                            .map_or_else(String::new, |start| {
                                locations.roots[start.root]
                                    .join(start.path.as_str().trim_start_matches('/'))
                                    .to_string_lossy()
                                    .into_owned()
                            }),
                    )
                } else {
                    (
                        None,
                        policy.start_in.as_ref().map_or_else(String::new, |start| {
                            policy
                                .root
                                .join(start.trim_start_matches('/'))
                                .to_string_lossy()
                                .into_owned()
                        }),
                    )
                };
                Self {
                    enabled: true,
                    root: policy.root.clone(),
                    locations: policy
                        .locations
                        .as_ref()
                        .map(|locations| locations.roots.clone()),
                    start_root,
                    start_in,
                    write: policy.write,
                    delete: policy.delete,
                }
            }
            None => Self::default(),
        }
    }
    fn uses_account_home(&self) -> bool {
        self.start_in == "~" || self.start_in.starts_with("~/")
    }

    fn allowed_locations(&self) -> &[PathBuf] {
        self.locations
            .as_deref()
            .unwrap_or_else(|| std::slice::from_ref(&self.root))
    }

    /// The initial location and Up boundary. No location means open the chooser.
    fn start_location_index(&self) -> std::io::Result<Option<usize>> {
        let roots = self.allowed_locations();
        if roots.is_empty() {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        if self.locations.is_none() {
            return Ok(Some(0));
        }
        if let Some(index) = self.start_root {
            return (index < roots.len())
                .then_some(Some(index))
                .ok_or_else(|| std::io::ErrorKind::InvalidInput.into());
        }
        if roots.len() == 1 {
            return Ok(Some(0));
        }
        if self.start_in.is_empty() {
            return Ok(None);
        }
        let mut matches = roots.iter().enumerate().filter(|(_, root)| {
            std::path::Path::new(&self.start_in)
                .strip_prefix(root)
                .is_ok()
        });
        match (matches.next(), matches.next()) {
            (Some((index, _)), None) => Ok(Some(index)),
            _ => Err(std::io::ErrorKind::InvalidInput.into()),
        }
    }

    /// Pure owner input conversion. Home shorthand is resolved only by the worker.
    fn policy(&self) -> std::io::Result<Option<festerm_tunnel_bridge::file_protocol::Policy>> {
        if !self.enabled {
            return Ok(None);
        }
        let index = self.start_location_index()?.unwrap_or(0);
        let root = &self.allowed_locations()[index];
        let start_in = if self.start_in.is_empty() {
            None
        } else {
            let path = std::path::Path::new(&self.start_in);
            if self.start_in.len() > 4096
                || self.start_in.contains("//")
                || self.start_in.contains("\\\\")
                || (self.start_in.ends_with(['/', '\\']) && path != root)
                || !path.is_absolute()
                || self
                    .start_in
                    .split(['/', '\\'])
                    .any(|part| matches!(part, "." | ".."))
            {
                return Err(std::io::ErrorKind::InvalidInput.into());
            }
            let relative = path
                .strip_prefix(root)
                .map_err(|_| std::io::ErrorKind::InvalidInput)?;
            let mut virtual_path = String::from("/");
            for part in relative.components() {
                let std::path::Component::Normal(name) = part else {
                    return Err(std::io::ErrorKind::InvalidInput.into());
                };
                if virtual_path.len() > 1 {
                    virtual_path.push('/');
                }
                let name = name.to_str().ok_or(std::io::ErrorKind::InvalidInput)?;
                festerm_sftp::path::validate_name(name)
                    .map_err(|_| std::io::ErrorKind::InvalidInput)?;
                virtual_path.push_str(name);
            }
            if virtual_path == "/" {
                None
            } else {
                Some(virtual_path)
            }
        };
        let locations = self
            .locations
            .as_ref()
            .map(|roots| -> std::io::Result<_> {
                Ok(festerm_tunnel_bridge::file_protocol::AllowedLocations {
                    roots: roots.clone(),
                    start: if self.start_in.is_empty() && self.start_root.is_none() {
                        None
                    } else {
                        Some(festerm_tunnel_bridge::file_protocol::LocationStart {
                            root: index,
                            path: start_in
                                .clone()
                                .unwrap_or_else(|| "/".into())
                                .try_into()
                                .map_err(|_| std::io::ErrorKind::InvalidInput)?,
                        })
                    },
                })
            })
            .transpose()?;
        let policy = festerm_tunnel_bridge::file_protocol::Policy {
            start_in: if locations.is_some() { None } else { start_in },
            root: self
                .locations
                .as_ref()
                .map_or_else(|| self.root.clone(), |roots| roots[0].clone()),
            locations,
            delete: self.delete,
            write: self.write,
        };
        policy.validate()?;
        Ok(Some(policy))
    }

    fn resolve_start_in(
        &mut self,
        home: impl FnOnce() -> std::io::Result<PathBuf>,
    ) -> std::io::Result<()> {
        if !self.enabled || self.start_in.is_empty() && self.locations.is_none() {
            return Ok(());
        }
        if self.uses_account_home() {
            let suffix = self.start_in.strip_prefix("~/").unwrap_or("");
            if !suffix.is_empty() {
                festerm_tunnel_bridge::file_protocol::StartDirectory::try_from(format!(
                    "/{suffix}"
                ))
                .map_err(|_| std::io::ErrorKind::InvalidInput)?;
                for name in suffix.split('/') {
                    // Validate before joining: a Windows drive/root prefix must
                    // never replace the account-home base of ~/child input.
                    festerm_sftp::path::validate_name(name)
                        .map_err(|_| std::io::ErrorKind::InvalidInput)?;
                }
            }
            let home = home()?;
            self.start_in = if suffix.is_empty() {
                home
            } else {
                home.join(suffix)
            }
            .to_str()
            .ok_or(std::io::ErrorKind::InvalidInput)?
            .to_owned();
        }
        // Native no-follow admission, never canonicalize then ambient-open.
        if let Some(policy) = self.policy()? {
            festerm_tunnel_bridge::filesystem::Filesystem::open(&policy)?
                .validate_owner_locations()?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Draft {
    pub friendly_name: String,
    pub allow_creation: bool,
    pub allow_session_termination: bool,
    pub ordinary_access: OrdinaryAccess,
    pub files: FileAccessDraft,
    pub startup_at_sign_in: bool,
    pub account: String,
    pub manual_bundle: bool,
    pub manifest: String,
    pub signature: String,
    pub archive: String,
    pub owner_public_key: String,
    pub owner_fingerprint: String,
    pub approve_creation: bool,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            friendly_name: host_name_label(&gethostname::gethostname()),
            allow_creation: false,
            allow_session_termination: false,
            ordinary_access: OrdinaryAccess::ProviderOwner,
            files: FileAccessDraft::default(),
            startup_at_sign_in: false,
            account: String::new(),
            manual_bundle: false,
            manifest: String::new(),
            signature: String::new(),
            archive: String::new(),
            owner_public_key: String::new(),
            owner_fingerprint: String::new(),
            approve_creation: false,
        }
    }
}

fn host_name_label(host_name: &std::ffi::OsStr) -> String {
    let mut name = host_name.to_string_lossy().trim().to_owned();
    name.retain(|character| !character.is_control());
    // The cloud-facing friendly-name field permits at most 80 UTF-8 bytes.
    while name.len() > 80 {
        name.pop();
    }
    name
}

impl Draft {
    fn valid_files(&self) -> bool {
        !self.files.enabled
            || self.files.uses_account_home()
                && self.ordinary_access == OrdinaryAccess::ProviderOwner
                && !self
                    .files
                    .start_in
                    .split('/')
                    .any(|part| matches!(part, "." | ".."))
                && {
                    let mut files = self.files.clone();
                    files.start_in.clear();
                    files.policy().is_ok()
                }
            || self.ordinary_access == OrdinaryAccess::ProviderOwner
                && self.files.policy().is_ok_and(|policy| policy.is_some())
    }

    fn settings(&self) -> std::io::Result<Settings> {
        Ok(Settings {
            filesystem: self.files.policy()?,
            friendly_name: self.friendly_name.clone(),
            allow_creation: self.allow_creation,
            allow_session_termination: self.allow_session_termination,
            ordinary_access: self.ordinary_access,
            startup: if self.startup_at_sign_in {
                Startup::UserSignIn
            } else {
                Startup::Manual
            },
        })
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Scope {
    #[default]
    Unobserved,
    Absent,
    Present(Arc<Snapshot>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShareTarget {
    pub tab: crate::tabs::TabId,
    pub profile: Option<String>,
    pub lifecycle_generation: u64,
    pub identity: festerm_sessiond::NativeSessionIdentity,
    pub source: Option<festerm_sessiond::LocalSessionTarget>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShareStep {
    Bind,
    Switch,
    Resume,
    Release,
    Rollback,
}

impl ShareStep {
    fn grants(self) -> bool {
        matches!(self, Self::Bind | Self::Switch)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SharePhase {
    Prepared,
    Active,
    Revoked,
    Released,
    Uncertain,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ShareStatus {
    pub target: ShareTarget,
    pub operation: String,
    pub phase: SharePhase,
}

#[derive(Clone)]
struct ShareTask {
    target: ShareTarget,
    operation: String,
    current: Arc<Mutex<Vec<ShareTarget>>>,
    epoch: Option<(Arc<AtomicU64>, u64)>,
}

impl ShareTask {
    fn is_current(&self, cancel: &CancellationToken) -> bool {
        !cancel.is_cancelled()
            && self
                .epoch
                .as_ref()
                .is_some_and(|(epoch, expected)| epoch.load(Ordering::Acquire) == *expected)
            && self
                .current
                .lock()
                .is_ok_and(|targets| targets.contains(&self.target))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    InspectProfileMetadata,
    RecoverProfileMetadata,
    ApplyAccess(bool),
    ApplyReviewedAccess(bool),
    AbandonMaintenance,
    Refresh,
    ObserveNative,
    InspectOwner,
    Reconcile,
    DiscardBoundEnable,
    Enable,
    ApproveOwner,
    Start,
    Update,
    Disable,
    Uninstall,
    RestoreHost,
    Share(ShareStep),
}

impl Operation {
    fn metadata_only(self) -> bool {
        matches!(
            self,
            Self::InspectProfileMetadata | Self::RecoverProfileMetadata
        )
    }
    fn needs_cancel_fence(self) -> bool {
        matches!(
            self,
            Self::ApplyAccess(_)
                | Self::ApplyReviewedAccess(_)
                | Self::Enable
                | Self::ApproveOwner
                | Self::Start
                | Self::Disable
                | Self::Uninstall
        )
    }

    fn uses_bundle(self) -> bool {
        matches!(self, Self::Enable | Self::Update | Self::RestoreHost)
    }
}

#[derive(Clone, Debug)]
pub enum Action {
    InspectProfileMetadata,
    ReviewProfileMetadata,
    Edit(Draft),
    ApplySettings,
    RetryAutomatic,
    DiagnoseAndRepair,
    AbandonMaintenance,
    SignInAccount,
    CopySignInCode,
    OpenSignInBrowser,
    RequestAccess(bool),
    Refresh,
    Review(Operation),
    Confirm,
    Dismiss,
    Cancel,
    ReviewShare(ShareTarget),
    Share(ShareTarget),
    Unshare(ShareTarget),
    SwitchShare,
    ResumeShare,
    ReleaseShare,
    RollbackShare,
    RecoverShare(String),
    RecoverReviewedShare(ShareStep),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObservationBoundary {
    Scope,
    RunHistory,
    ServiceContext,
    ServiceStage,
    ServiceStart,
    FinalScope,
}

impl ObservationBoundary {
    fn label(self) -> &'static str {
        match self {
            Self::Scope => "protected scope",
            Self::RunHistory => "run history",
            Self::ServiceContext => "native service context",
            Self::ServiceStage => "native service stage",
            Self::ServiceStart => "native start observation",
            Self::FinalScope => "final protected scope",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MaintenanceIssue {
    Interrupted,
    ScopeChanged,
    HostChanged,
    ReleaseChanged,
    TargetVersionChanged,
    Invalid,
}

impl MaintenanceIssue {
    fn notice(self) -> &'static str {
        match self {
            Self::Interrupted => "A previous host setup or update was interrupted. Open Diagnose & repair to review the exact host.",
            Self::ScopeChanged => "The saved maintenance request belongs to a different host. No operation was resumed.",
            Self::HostChanged => "The host changed since its saved maintenance request. Open Diagnose & repair to review the current host.",
            Self::ReleaseChanged => "The recorded host components changed since the saved maintenance request. Open Diagnose & repair before continuing.",
            Self::TargetVersionChanged => "The saved maintenance request targeted another app version. Open Diagnose & repair before continuing.",
            Self::Invalid => "The saved maintenance request could not be read safely. Keep access off and review Recovery.",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Self::Interrupted => "A saved maintenance step may have completed or may still need recovery. fesTerm does not replay it or assume it succeeded. Use Diagnose & repair to review the current host. Signing in again does not clear this request.",
            Self::ScopeChanged => "The installation, binding or origin differs from the saved maintenance request. fesTerm did not adopt another host or clear the saved request. Refresh and review the exact installation.",
            Self::HostChanged => "The same host no longer matches the saved lifecycle snapshot. fesTerm did not resume or discard the saved request. Review the current host before another operation.",
            Self::ReleaseChanged => "The recorded native component provenance differs from the saved maintenance request. fesTerm did not resume or discard it; review the current host and recorded version.",
            Self::TargetVersionChanged => "The saved maintenance request names a different app version. fesTerm did not resume or discard it; review the current host before another operation.",
            Self::Invalid => "The protected maintenance record is invalid or unreadable. It was retained; fesTerm did not infer an outcome or clear it. Review Recovery without deleting protected files.",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Interrupted => "maintenance_interrupted",
            Self::ScopeChanged => "maintenance_scope_changed",
            Self::HostChanged => "maintenance_host_changed",
            Self::ReleaseChanged => "maintenance_release_changed",
            Self::TargetVersionChanged => "maintenance_target_version_changed",
            Self::Invalid => "maintenance_invalid",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Busy,
    Observation {
        boundary: ObservationBoundary,
        kind: std::io::ErrorKind,
    },
    Cancelled,
    Timeout,
    NativeTimeout,
    NativeObservationUnqualified,
    SettingsPending,
    RefreshFirst,
    ScopeChanged,
    PrivateStorage,
    FileAccessReview,
    FileHelperUnsupported,
    MacHostHelperUnsupported,
    MacHostIdentityUnsupported,
    SignedBundle,
    BundleNotPublished,
    AcquisitionUnavailable,
    NativeVault,
    SignIn,
    OwnerApproval,
    PlatformPrerequisite,
    Reconciliation,
    Maintenance(MaintenanceIssue),
    ShareCapability,
    SessionChanged,
    NoNativeObservation,
    UpdateBlocked,
    UpdateIncomplete,
    RestoreTunnelAbsent,
    RestoreNativeUnconfirmed,
    InvalidDraft,
    CloudUncertain,
}

impl Failure {
    fn cleanup_retryable(self) -> bool {
        matches!(
            self,
            Self::Reconciliation
                | Self::CloudUncertain
                | Self::RestoreTunnelAbsent
                | Self::RestoreNativeUnconfirmed
                | Self::Maintenance(
                    MaintenanceIssue::Interrupted
                        | MaintenanceIssue::HostChanged
                        | MaintenanceIssue::ReleaseChanged
                        | MaintenanceIssue::TargetVersionChanged
                )
        )
    }
    pub fn notice(self) -> &'static str {
        match self {
            Self::Observation { .. } => {
                "Status observation is unavailable. Refresh local status before another change."
            }
            Self::SignIn => {
                "Host account verification is required. Review access settings to sign in."
            }
            Self::NativeObservationUnqualified => "The host status could not be confirmed. Refresh local status.",
            Self::SettingsPending => "Saved host settings have not finished applying. Refresh local status and apply settings again.",
            Self::NativeVault => "Unlock the credential store, then retry.",
            Self::NativeTimeout => "The host took too long to respond. Refresh status before making another change.",
            Self::RefreshFirst | Self::ScopeChanged => "Refresh local status, then review again.",
            Self::OwnerApproval => "Review owner approval in Advanced / Recovery.",
            Self::Busy => "Host state is busy. Wait, then refresh local status.",
            Self::Cancelled => "Revocation may still be draining. Wait before retrying.",
            Self::Timeout => "The host took too long to respond. Refresh status to see whether it finished.",
            Self::ShareCapability => "This running shell does not support HOST sharing.",
            Self::SessionChanged => "The running session changed. Review it again.",
            Self::BundleNotPublished => "The signed host bundle for this build is not published.",
            Self::AcquisitionUnavailable => "Host component download failed. Retry explicitly.",
            Self::SignedBundle => "Host component verification failed. Nothing was installed.",
            Self::CloudUncertain => "Host setup could not finish. Review Recovery before retrying.",
            Self::Reconciliation => "Cleanup is incomplete. Keep remote access off until cleanup finishes.",
            Self::Maintenance(issue) => issue.notice(),
            Self::PrivateStorage => "fesTerm can’t open the storage it needs for remote access. Review recovery options under Details.",
            Self::FileAccessReview => {
                "Disable remote access, then review the file folder and permissions."
            }
            Self::FileHelperUnsupported => {
                "This host component does not support remote file access."
            }
            Self::MacHostIdentityUnsupported => "Use matching signed app and host components before enabling remote access.",
            Self::MacHostHelperUnsupported => "Update the host component before enabling remote access.",
            Self::PlatformPrerequisite => {
                "Host setup is not qualified for this startup policy or platform."
            }
            Self::NoNativeObservation => "No native host registration was observed.",
            Self::UpdateBlocked => {
                "Disable access and refresh the recorded host version before updating."
            }
            Self::UpdateIncomplete => {
                "Host update did not complete. Keep access off and review Recovery."
            }
            Self::RestoreTunnelAbsent => "The saved tunnel no longer exists. Review cleanup instead.",
            Self::RestoreNativeUnconfirmed => "Windows could not verify a safe task restore. Remote access stays off.",
            Self::InvalidDraft => "Check the host settings before reviewing.",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Observation { .. } => "A protected status read did not complete. Setup may already have committed. Current endpoint readiness is unknown. Refresh local status; do not repeat Enable or Start to refresh the display.",
            Self::NativeObservationUnqualified => "The operation may have completed. Refresh local status before repeating it.",
            Self::SettingsPending => "The native host registration does not match the saved settings. Refresh local status and apply the remote access settings again. Existing persistent shells are retained.",
            Self::Busy => "Wait for current work to finish, then refresh local status before another change.",
            Self::Cancelled => "Cancelled. Mutating work must finish revocation before retry.",
            Self::Timeout => "The five-minute deadline expired and cancellation was requested. Native or cloud work may have completed or may still be draining. Refresh local status and review Recovery before another change; nothing is retried automatically.",
            Self::NativeTimeout => "A native host operation exceeded its deadline. The native command may not have run or may have completed; its outcome is uncertain. Refresh local status and review Recovery before another operation. Nothing is retried automatically.",
            Self::RefreshFirst => "Refresh this installation before reviewing an action.",
            Self::ScopeChanged => "Installation or consent changed. Refresh and review again.",
            Self::PrivateStorage => "Protected desktop state is unavailable or foreign. Do not adopt a headless installation or weaken its permissions.",
            Self::FileAccessReview => "Choose an absolute allowed location and an existing, accessible starting folder inside it. File access requires connections through your GitHub account. Disable remote access before changing file settings, then review Enable again. Current protected settings were retained.",
            Self::MacHostIdentityUnsupported => "This app and the authenticated host component must be signed with Apple-issued Developer ID Application certificates from the same developer team. Use the official signed fesTerm app. Ad-hoc development builds cannot share the required protected storage. No account sign-in or host setup was started.",
            Self::MacHostHelperUnsupported => "Select a matching signed host component with macOS startup support. If already installed, disable remote access and use Update before reviewing Enable. No automatic fallback or startup is attempted.",
            Self::FileHelperUnsupported => "Obtain a matching signed host component with remote file access support, or explicitly turn file access off while remote access is disabled. Remote access was not enabled and no replacement was applied.",
            Self::SignedBundle => "This build's authenticated native host bundle was refused. Changed bytes, invalid signatures and unsupported publishers are not installed. No older or unsigned fallback is attempted.",
            Self::BundleNotPublished => "The exact current-version native host bundle is not published. Genuine schema-2 release assets remain unqualified. Nothing is installed; retry explicitly after publication. No older/latest/schema-1 fallback.",
            Self::AcquisitionUnavailable => "Authenticated bundle acquisition is unavailable or exceeded its bounded deadline. Nothing is installed; retry explicitly. No automatic manual-path, older-version or unsigned fallback.",
            Self::NativeVault => "Unlock the native credential store and retry. There is no file-credential fallback.",
            Self::SignIn => "Sign in to the selected GitHub account and retry. Your settings and sharing choice are retained.",
            Self::OwnerApproval => "Review the public owner key and its independently confirmed fingerprint. Access and creation permissions require separate approval.",
            Self::PlatformPrerequisite => "The signed native helper or selected startup policy is not qualified on this platform. Do not bypass admission or enable a different OS service.",
            Self::Reconciliation => "Cleanup or revocation is incomplete. Keep access fenced; refresh and retry the exact installation. Do not delete resources from an uncertain receipt.",
            Self::Maintenance(issue) => issue.message(),
            Self::ShareCapability => "This shell has no authenticated connected-local source capability. Older or remote helpers remain unsupported; metadata, a PID or a guessed runtime directory cannot grant sharing.",
            Self::SessionChanged => "The selected profile, native session or generation changed. Nothing was shared, stopped or restarted.",
            Self::NoNativeObservation => "No native registration receipt was published. Status has no manager observation; this is not fabricated native absence.",
            Self::UpdateIncomplete => "Retain the original signed bundle and replacement operation. Refresh update status and retry only that same target; no automatic rollback, cache repair or reenable occurred.",
            Self::RestoreTunnelAbsent => "The original account confirmed that this tunnel is absent. Restore needs the original tunnel; use Review cleanup to finish removing this host.",
            Self::RestoreNativeUnconfirmed => "The removed task, prior update, or replacement task could not be verified. No task is overwritten or started. Refresh status and review again.",
            Self::UpdateBlocked => "Updating requires a bound disabled host, a newer current-build signed bundle and the same recorded update intent. Finish an interrupted update with its original signed bundle; do not reinstall or repair the cache.",
            Self::InvalidDraft => "A field exceeds its bounded input limit. Shorten it before review.",
            Self::CloudUncertain => "Cloud access is denied, offline or uncertain. Retain the protected receipt and access fence; retry explicitly with the original account. There is no verified removal target.",
        }
    }

    fn observation_detail(self) -> Option<String> {
        match self {
            Self::Observation { boundary, kind } => Some(format!(
                "Status boundary: {}; I/O kind: {kind:?}.",
                boundary.label()
            )),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MetadataRecoveryState {
    #[default]
    Hidden,
    Checking,
    Eligible(usize),
    Pending(usize),
    Incomplete,
    Busy,
    Refused,
    NoEffect,
    Recovered,
    AlreadyCompleted,
}

#[derive(Clone)]
struct MetadataReview {
    token: Arc<Mutex<Option<festerm_host_setup::profile_metadata_recovery::RecoveryReview>>>,
    generation: u64,
    root: PathBuf,
    friendly_name: String,
}
struct MetadataReport {
    state: MetadataRecoveryState,
    review: Option<festerm_host_setup::profile_metadata_recovery::RecoveryReview>,
    completed: Option<Box<Snapshot>>,
}

#[derive(Clone, Debug, Default)]
pub struct View {
    /// Public identity only; these accounts never supply host credentials.
    pub metadata_recovery: MetadataRecoveryState,
    pub metadata_review_generation: u64,
    pub accounts: Vec<HostAccount>,
    pub access_requested: Option<bool>,
    pub draft: Draft,
    pub scope: Scope,
    pub review: Option<Operation>,
    pub busy: bool,
    pub cancelling: bool,
    pub failure: Option<Failure>,
    /// Last operation metadata only; never inferred from a generic local error.
    pub diagnostic: Option<HostSetupDiagnostic>,
    /// Recognized historical runtime evidence, never readiness or operation authority.
    pub runtime_history: Vec<festerm_host_setup::controller::runtime_diagnostics::Record>,
    pub process: Option<String>,
    pub release: Option<festerm_host_setup::services::ReleaseMetadata>,
    /// Protected current-epoch history; never a live endpoint observation.
    pub last_run: Option<festerm_host_setup::controller::RunState>,
    pub owner_binding: Option<String>,
    pub owner_approved: bool,
    pub owner_revision: Option<u64>,
    pub cleanup: Option<CleanupContext>,
    pub bound_enable_discard: Option<festerm_host_setup::cloud::BoundEnableDiscardReview>,
    pub cleanup_verified_for_manual_review: bool,
    pub device_code: Option<DeviceCode>,
    pub device_copied: Option<bool>,
    pub device_opened: Option<bool>,
    pub share_review: Option<ShareTarget>,
    pub sharing: Option<ShareStatus>,
    pub share_operation_input: String,
    pub bundle_status: BundleStatus,
    pub repair_status: Option<RepairStatus>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RepairStatus {
    Checking,
    Applying,
    Restarting,
    Cleaning,
    CleanupReview,
    CleanupComplete,
    CleanupChoices,
    Restoring,
    RestoredOff,
    Ready,
    Off,
    ReviewRequired,
    Blocked,
    Cancelled,
}

impl RepairStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Checking => "Checking the existing host and its protected settings…",
            Self::Applying => "Applying the reviewed repairs and checking the host…",
            Self::Restarting => "Restarting the approved host and checking its reported state…",
            Self::Cleaning => "Retrying cleanup for this exact host…",
            Self::CleanupReview => {
                "Cloud cleanup still needs provider review. No resource was deleted."
            }
            Self::CleanupComplete => "The host is removed. Remote access stays off.",
            Self::CleanupChoices => "Choose whether to restore this host or finish removing it.",
            Self::Restoring => "Verifying the existing tunnel and restoring the Windows task. Access stays off.",
            Self::RestoredOff => "Host restored with remote access off. Retry your saved local profiles, or turn on remote access separately.",
            Self::Ready => {
                "Checks complete. Last reported: listening; endpoint reachability is not verified."
            }
            Self::Off => {
                "Checks complete. Access is off; no installation or permissions were changed."
            }
            Self::ReviewRequired => {
                "Review required before changing access, permissions, or host components."
            }
            Self::Blocked => {
                "Repair could not continue safely. The reported problem still needs attention."
            }
            Self::Cancelled => "Repair cancelled. No further repair steps will run.",
        }
    }
}

struct RepairRequest {
    expected: Scope,
    desired: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HostAccount {
    pub account_id: u64,
    pub login: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BundleStatus {
    #[default]
    Idle,
    Acquiring,
    Authenticated,
    Qualifying,
    Complete,
    Blocked,
    Cancelled,
}

impl BundleStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Idle => {
                "Not requested. Only explicit Enable, Update or Restore confirmation acquires a bundle."
            }
            Self::Acquiring => {
                "Acquiring / verifying exact current host bundle on the bounded worker…"
            }
            Self::Authenticated => "Owned bundle bytes authenticated; rechecking current consent.",
            Self::Qualifying => "Qualifying the native publisher and protected installation.",
            Self::Complete => {
                "Authenticated bundle setup returned. This is NOT endpoint readiness."
            }
            Self::Blocked => {
                "Bundle setup blocked. Review the actionable error; nothing selects a fallback."
            }
            Self::Cancelled => {
                "Acceptance cancelled. Synchronous verification may still be draining."
            }
        }
    }
}

impl View {
    fn metadata_recovery_available(&self) -> bool {
        self.metadata_recovery != MetadataRecoveryState::Hidden
            || matches!(self.scope, Scope::Unobserved)
                && matches!(
                    self.failure,
                    Some(
                        Failure::PrivateStorage
                            | Failure::Observation {
                                boundary: ObservationBoundary::Scope,
                                ..
                            }
                    )
                )
    }
    pub fn access_enabled(&self) -> bool {
        matches!(&self.scope, Scope::Present(snapshot) if matches!(
            snapshot.phase, Phase::EnableRequested | Phase::Provisioned | Phase::Reconciling
        ))
    }

    /// Recorded setup state, without implying a live endpoint observation.
    pub fn access_summary(&self) -> &'static str {
        match &self.scope {
            Scope::Unobserved => "Not observed",
            Scope::Absent => "Off",
            Scope::Present(snapshot) => match snapshot.phase {
                Phase::EnableRequested => "Setup pending",
                Phase::Provisioned => "Configured",
                Phase::Reconciling => "Recovery pending",
                Phase::StopRequested => "Disabling",
                Phase::CleanupPending => "Cleanup pending",
                Phase::Disabled | Phase::Removed => "Off",
            },
        }
    }

    pub fn access_status(&self) -> Option<bool> {
        // An explicit reduction fences legacy profile publishers immediately,
        // including while native disable is draining or awaiting recovery.
        if self.access_requested == Some(false) {
            return Some(false);
        }
        match &self.scope {
            Scope::Unobserved => None,
            Scope::Absent => Some(false),
            Scope::Present(snapshot) => Some(matches!(
                snapshot.phase,
                Phase::EnableRequested | Phase::Provisioned | Phase::Reconciling
            )),
        }
    }

    fn bound_account(&self) -> Option<&str> {
        match &self.scope {
            Scope::Present(snapshot) if snapshot.phase != Phase::Removed => snapshot
                .binding
                .as_ref()
                .and_then(|binding| binding.account.strip_prefix("github:")),
            _ => None,
        }
    }

    pub fn enabled_status(&self) -> &'static str {
        use festerm_host_setup::controller::RunState;
        match self.last_run {
            Some(RunState::Starting) => "Remote access is enabled. Last reported: starting.",
            Some(RunState::Listening) => "Remote access is enabled. Last reported: listening.",
            Some(RunState::Stopped) => "Remote access is enabled. Last reported: stopped.",
            Some(RunState::Failed) => "Remote access is enabled. Last reported: failed.",
            None => "Remote access is enabled. No current host report is available.",
        }
    }

    fn can_review_cleanup_restore(&self) -> bool {
        cfg!(windows)
            && matches!((&self.scope, &self.cleanup),
                (Scope::Present(snapshot), Some(context))
                    if snapshot.origin == Origin::Desktop
                        && snapshot.phase == Phase::CleanupPending
                        && snapshot.binding.is_some()
                        && context.installation == snapshot.installation
                        && context.epoch == snapshot.epoch)
    }

    fn update_eligible(&self) -> bool {
        matches!(&self.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Disabled && snapshot.binding.is_some())
            && self
                .release
                .as_ref()
                .is_some_and(|release| release.update_available(festerm_host_setup::VERSION))
    }

    pub fn observation_label(&self) -> &'static str {
        match &self.scope {
            Scope::Unobserved => "Not observed. No readiness assertion.",
            Scope::Absent => "Last observation: no desktop installation.",
            Scope::Present(snapshot) => match snapshot.phase {
                Phase::Disabled => {
                    "Last recorded Disabled. Persistent shells are not stop targets."
                }
                Phase::CleanupPending => "Last recorded CleanupPending; keep access fenced.",
                Phase::Removed => "Recorded Removed; not a fresh provider observation.",
                _ => "Last local observation only. Endpoint readiness is NOT verified.",
            },
        }
    }
}

#[derive(Clone)]
struct Request {
    metadata_review: Option<MetadataReview>,
    metadata_cancel: Option<Arc<AtomicBool>>,
    operation: Operation,
    expected: Scope,
    draft: Draft,
    root: PathBuf,
    cancel_fence: bool,
    owned: Arc<Mutex<Option<Snapshot>>>,
    owner_revision: Option<u64>,
    sharing: Option<ShareTask>,
    release: Option<festerm_host_setup::services::ReleaseMetadata>,
    bound_enable_discard: Option<festerm_host_setup::cloud::BoundEnableDiscardReview>,
}

#[derive(Default)]
struct Report {
    metadata: Option<MetadataReport>,
    /// A validated, exact-scope interrupted maintenance intent, never a grant.
    automatic_desired: Option<bool>,
    /// Authenticated setup returned; independent of subsequent status reads.
    setup_complete: bool,
    /// Same-invocation Enable completion only, never runtime Listening evidence.
    enable_start_scope: Option<Arc<Snapshot>>,
    scope: Scope,
    release: Option<festerm_host_setup::services::ReleaseMetadata>,
    process: Option<String>,
    last_run: Option<festerm_host_setup::controller::RunState>,
    owner_binding: Option<String>,
    owner_approved: bool,
    owner_revision: Option<u64>,
    cleanup: Option<CleanupContext>,
    bound_enable_discard: Option<festerm_host_setup::cloud::BoundEnableDiscardReview>,
    cleanup_verified_for_manual_review: bool,
    failure: Option<Failure>,
    diagnostic: Option<HostSetupDiagnostic>,
    runtime_history: Vec<festerm_host_setup::controller::runtime_diagnostics::Record>,
    sharing: Option<ShareStatus>,
}

#[derive(Clone)]
pub struct DeviceCode(zeroize::Zeroizing<String>);

#[cfg(test)]
pub(crate) fn gallery_device_code() -> DeviceCode {
    DeviceCode(zeroize::Zeroizing::new("DEMO-CODE".into()))
}

#[cfg(test)]
pub(crate) const GALLERY_HOST_NAME: &str = "Synthetic review workstation";

#[cfg(test)]
pub(crate) fn gallery_view() -> View {
    let mut view = View::default();
    view.draft.friendly_name = GALLERY_HOST_NAME.into();
    view
}

impl std::fmt::Debug for DeviceCode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("DeviceCode(<private>)")
    }
}

enum Progress {
    DeviceCode(DeviceCode),
    Bundle(BundleStatus),
}

trait Backend: Send + Sync {
    fn execute(
        &self,
        request: Request,
        cancel: &CancellationToken,
        progress: SyncSender<Progress>,
    ) -> Result<Report, Failure>;
}

struct Permit {
    slots: Arc<AtomicU8>,
    bit: u8,
}

impl Permit {
    fn take(slots: &Arc<AtomicU8>, bit: u8) -> Result<Self, Failure> {
        if slots.fetch_or(bit, Ordering::AcqRel) & bit != 0 {
            return Err(Failure::Busy);
        }
        Ok(Self {
            slots: slots.clone(),
            bit,
        })
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.slots.fetch_and(!self.bit, Ordering::Release);
    }
}

struct Pending {
    metadata_context: Option<(PathBuf, String)>,
    metadata_cancel: Option<Arc<AtomicBool>>,
    generation: u64,
    operation: Operation,
    cancel: CancellationToken,
    result: Receiver<Result<Report, Failure>>,
    progress: Receiver<Progress>,
    sharing: Option<ShareTask>,
}

pub(crate) struct Controller {
    metadata_review: Option<MetadataReview>,
    view: View,
    root: Option<PathBuf>,
    backend: Arc<dyn Backend>,
    slots: Arc<AtomicU8>,
    generation: u64,
    pending: Option<Pending>,
    fence: Option<Pending>,
    owned: Arc<Mutex<Option<Snapshot>>>,
    draft_edited: bool,
    files_edited: bool,
    share_targets: Arc<Mutex<Vec<ShareTarget>>>,
    share_request: Option<ShareTask>,
    share_epoch: Option<Arc<AtomicU64>>,
    share_review_epoch: Option<u64>,
    startup_observation_attempted: bool,
    startup_maintenance_pending: bool,
    automatic_requested: Option<bool>,
    automatic_reviewed: bool,
    automatic_resume: Option<bool>,
    awaiting_account: bool,
    readiness_observation: Option<(u8, std::time::Instant)>,
    repair_request: Option<RepairRequest>,
    repair_scope: Option<Scope>,
    off_after_drain: Option<Scope>,
    off_after_refresh: Option<Scope>,
    device_actions: super::tunnel_browser::DeviceActions,
}

impl Controller {
    pub fn native() -> Self {
        static SLOTS: OnceLock<Arc<AtomicU8>> = OnceLock::new();
        Self::new(
            Self::state_root(),
            Arc::new(native::Native),
            SLOTS.get_or_init(|| Arc::new(AtomicU8::new(0))).clone(),
        )
    }

    fn new(root: Option<PathBuf>, backend: Arc<dyn Backend>, slots: Arc<AtomicU8>) -> Self {
        Self {
            metadata_review: None,
            view: View::default(),
            root,
            backend,
            slots,
            generation: 0,
            pending: None,
            fence: None,
            owned: Arc::new(Mutex::new(None)),
            draft_edited: false,
            files_edited: false,
            share_targets: Arc::new(Mutex::new(Vec::new())),
            share_request: None,
            share_epoch: None,
            share_review_epoch: None,
            startup_observation_attempted: false,
            startup_maintenance_pending: false,
            automatic_requested: None,
            automatic_reviewed: false,
            automatic_resume: None,
            awaiting_account: false,
            readiness_observation: None,
            repair_request: None,
            repair_scope: None,
            off_after_drain: None,
            off_after_refresh: None,
            device_actions: super::tunnel_browser::DeviceActions::default(),
        }
    }

    pub(crate) fn state_root() -> Option<PathBuf> {
        directories::ProjectDirs::from("com", "fes", "fesTerm")
            .map(|dirs| dirs.data_local_dir().join("remote-access-desktop-v1"))
    }

    pub fn view(&self) -> View {
        self.view.clone()
    }

    pub fn ensure_startup_observation(&mut self, context: &egui::Context) {
        if !self.startup_observation_attempted && matches!(self.view.scope, Scope::Unobserved) {
            self.startup_observation_attempted = true;
            self.startup_maintenance_pending = true;
            self.start(Operation::Refresh, false, context);
        }
    }

    pub fn observe_accounts(&mut self, accounts: Vec<HostAccount>) {
        self.view.accounts = accounts;
        self.select_automatic_account();
        if self.awaiting_account && !self.view.draft.account.is_empty() {
            self.awaiting_account = false;
            self.view.failure = None;
            self.automatic_requested = Some(true);
        }
    }

    fn select_automatic_account(&mut self) {
        if let Some(bound) = self.view.bound_account().map(str::to_owned) {
            self.view.draft.account = bound;
        } else if self.view.draft.account.is_empty() {
            let mut accounts = self
                .view
                .accounts
                .iter()
                .filter(|account| account.account_id != 0);
            if let (Some(account), None) = (accounts.next(), accounts.next()) {
                self.view.draft.account = account.account_id.to_string();
            }
        }
    }

    fn apply_access(&mut self, desired: bool, context: &egui::Context) {
        self.apply_access_with_policy(desired, false, context);
    }

    fn apply_access_with_policy(&mut self, desired: bool, reviewed: bool, context: &egui::Context) {
        self.repair_request = None;
        self.view.repair_status = None;
        self.repair_scope = None;
        self.view.access_requested = Some(desired);
        self.view.review = None;
        self.view.share_review = None;
        self.automatic_requested = None;
        self.automatic_reviewed = reviewed;
        self.startup_maintenance_pending = false;
        self.awaiting_account = false;
        self.readiness_observation = None;
        if matches!(&self.view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::CleanupPending)
        {
            self.view.access_requested = Some(false);
            if self.view.failure.is_none() {
                self.view.failure = Some(Failure::Reconciliation);
            }
            return;
        }
        if matches!(self.view.scope, Scope::Unobserved) {
            self.automatic_requested = Some(desired);
            self.start(Operation::Refresh, false, context);
            return;
        }
        self.select_automatic_account();
        if desired && self.view.draft.account.is_empty() {
            self.awaiting_account = true;
            self.view.failure = Some(Failure::SignIn);
            return;
        }
        self.awaiting_account = false;
        self.start(
            if reviewed {
                Operation::ApplyReviewedAccess(desired)
            } else {
                Operation::ApplyAccess(desired)
            },
            false,
            context,
        );
    }

    pub fn reject_changed_session(&mut self) {
        self.view.failure = Some(Failure::SessionChanged);
        self.view.share_review = None;
    }

    pub fn observe_share_targets(&mut self, targets: Vec<ShareTarget>) {
        let changed = self.view.sharing.as_ref().is_some_and(|sharing| {
            !targets.contains(&sharing.target)
                && self.pending.as_ref().is_some_and(
                    |pending| matches!(pending.operation, Operation::Share(step) if step.grants()),
                )
        });
        *self
            .share_targets
            .lock()
            .expect("healthy sharing selection") = targets;
        if changed {
            if let Some(pending) = &self.pending {
                pending.cancel.cancel();
            }
        }
    }

    pub fn observe_share_epoch(&mut self, epoch: Arc<AtomicU64>) {
        if self.view.share_review.is_some()
            && self.share_review_epoch != Some(epoch.load(Ordering::Acquire))
        {
            self.view.share_review = None;
            self.share_review_epoch = None;
        }
        self.share_epoch = Some(epoch);
    }

    pub fn action(&mut self, action: Action, context: &egui::Context) {
        if matches!(action, Action::RequestAccess(false))
            && (self.pending.is_some() || self.fence.is_some())
        {
            if self
                .pending
                .as_ref()
                .is_some_and(|pending| pending.operation.metadata_only())
            {
                self.view.access_requested = Some(false);
                self.cancel(context);
                return;
            }
            // Reductions dominate a pending grant. Keep every worker's permit
            // until it drains, then reobserve only this captured installation.
            self.view.access_requested = Some(false);
            self.automatic_requested = None;
            self.startup_maintenance_pending = false;
            self.awaiting_account = false;
            self.readiness_observation = None;
            if self.off_after_drain.is_none()
                && self.off_after_refresh.is_none()
                && !self
                    .pending
                    .as_ref()
                    .is_some_and(|pending| pending.operation == Operation::ApplyAccess(false))
            {
                self.off_after_drain = Some(self.view.scope.clone());
                self.cancel(context);
            }
            return;
        }
        if matches!(action, Action::CopySignInCode | Action::OpenSignInBrowser) {
            if let Some(code) = &self.view.device_code {
                let delivery = match action {
                    Action::CopySignInCode => super::tunnel_browser::DeviceAction::Copy,
                    _ => super::tunnel_browser::DeviceAction::OpenBrowser,
                };
                #[cfg(not(test))]
                self.device_actions.handle(delivery, &code.0);
                #[cfg(test)]
                let _ = (delivery, code);
                (self.view.device_copied, self.view.device_opened) = self.device_actions.delivery();
            }
            return;
        }
        if matches!(action, Action::Cancel) {
            self.cancel(context);
            return;
        }
        if self.pending.is_some() || self.fence.is_some() {
            self.view.failure = Some(Failure::Busy);
            return;
        }
        let metadata_available = self.view.metadata_recovery_available();
        if !matches!(
            action,
            Action::InspectProfileMetadata
                | Action::ReviewProfileMetadata
                | Action::Confirm
                | Action::Dismiss
        ) {
            self.metadata_review = None;
            self.view.metadata_recovery = if matches!(action, Action::Edit(_)) && metadata_available
            {
                MetadataRecoveryState::NoEffect
            } else {
                MetadataRecoveryState::Hidden
            };
            if self.view.review == Some(Operation::RecoverProfileMetadata) {
                self.view.review = None;
            }
        }
        let previous_failure = self.view.failure;
        self.view.failure = None;
        match action {
            Action::InspectProfileMetadata => {
                if !metadata_available {
                    self.view.failure = Some(Failure::ScopeChanged);
                    return;
                }
                self.metadata_review = None;
                self.view.metadata_recovery = MetadataRecoveryState::Checking;
                self.automatic_requested = None;
                self.automatic_resume = None;
                self.startup_maintenance_pending = false;
                self.awaiting_account = false;
                self.start(Operation::InspectProfileMetadata, false, context);
            }
            Action::ReviewProfileMetadata => {
                if self.metadata_review_current() {
                    self.view.review = Some(Operation::RecoverProfileMetadata);
                } else {
                    self.view.failure = Some(Failure::ScopeChanged);
                }
            }
            Action::SignInAccount => self.view.failure = Some(Failure::SignIn),
            Action::CopySignInCode | Action::OpenSignInBrowser => {
                unreachable!("handled before worker admission")
            }
            Action::RequestAccess(requested) => {
                self.view.diagnostic = None;
                self.apply_access(requested, context);
            }
            Action::ApplySettings => {
                self.draft_edited = true;
                self.files_edited = true;
                let desired = self
                    .view
                    .access_requested
                    .unwrap_or_else(|| self.view.access_enabled());
                self.apply_access_with_policy(desired, true, context);
            }
            Action::RetryAutomatic => {
                if matches!(&self.view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::CleanupPending)
                {
                    self.action(Action::DiagnoseAndRepair, context);
                    return;
                }
                let desired = self
                    .view
                    .access_requested
                    .unwrap_or_else(|| self.view.access_enabled());
                self.apply_access_with_policy(desired, self.automatic_reviewed, context);
            }
            Action::DiagnoseAndRepair => {
                self.automatic_requested = None;
                self.automatic_resume = None;
                self.startup_maintenance_pending = false;
                self.awaiting_account = false;
                self.readiness_observation = None;
                self.repair_scope = None;
                self.view.repair_status = Some(RepairStatus::Checking);
                self.repair_request = Some(RepairRequest {
                    expected: self.view.scope.clone(),
                    desired: self
                        .view
                        .access_requested
                        .unwrap_or_else(|| self.view.access_enabled()),
                });
                self.start(Operation::Refresh, false, context);
                if !self.view.busy {
                    self.repair_request = None;
                    self.view.repair_status = Some(RepairStatus::Blocked);
                }
            }
            Action::AbandonMaintenance => {
                self.view.access_requested = Some(false);
                self.automatic_requested = None;
                self.awaiting_account = false;
                self.startup_maintenance_pending = false;
                self.readiness_observation = None;
                self.start(Operation::AbandonMaintenance, false, context);
            }
            Action::Edit(draft) => {
                if self
                    .view
                    .bound_account()
                    .is_some_and(|account| account != draft.account)
                {
                    self.view.failure = Some(Failure::ScopeChanged);
                    return;
                }
                if draft
                    .files
                    .root
                    .to_str()
                    .is_none_or(|root| root.len() > 4096)
                {
                    self.view.failure = Some(Failure::InvalidDraft);
                    return;
                }
                if [
                    &draft.friendly_name,
                    &draft.account,
                    &draft.manifest,
                    &draft.signature,
                    &draft.archive,
                    &draft.owner_public_key,
                    &draft.owner_fingerprint,
                ]
                .iter()
                .any(|value| value.len() > 4096)
                {
                    self.view.failure = Some(Failure::InvalidDraft);
                    return;
                }
                self.view.diagnostic = None;
                if self.view.repair_status.is_some() {
                    self.readiness_observation = None;
                }
                self.view.repair_status = None;
                self.repair_scope = None;
                self.files_edited |= draft.files != self.view.draft.files;
                self.view.draft = draft;
                self.draft_edited = true;
                self.view.review = None;
                self.view.share_review = None;
                if self.awaiting_account && !self.view.draft.account.is_empty() {
                    self.awaiting_account = false;
                    self.automatic_requested = Some(true);
                }
            }
            Action::Dismiss => {
                self.view.repair_status = (self.view.repair_status
                    == Some(RepairStatus::ReviewRequired))
                .then_some(RepairStatus::Cancelled);
                if self.view.review == Some(Operation::RecoverProfileMetadata) {
                    self.metadata_review = None;
                    self.view.metadata_recovery = MetadataRecoveryState::NoEffect;
                }
                if matches!(
                    self.view.review,
                    Some(Operation::Enable | Operation::Disable | Operation::Update)
                ) {
                    self.view.access_requested = None;
                }
                self.view.review = None;
                self.view.share_review = None;
            }
            Action::Refresh => {
                if self.view.repair_status.is_some() {
                    self.readiness_observation = None;
                }
                self.view.repair_status = None;
                self.repair_scope = None;
                self.start(Operation::Refresh, false, context);
            }
            Action::Review(operation) => {
                let cleanup_pending = operation == Operation::Uninstall
                    && matches!(&self.view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::CleanupPending);
                if cleanup_pending
                    && previous_failure.is_some_and(|failure| !failure.cleanup_retryable())
                {
                    self.view.review = None;
                    self.view.failure = previous_failure;
                    return;
                }
                if operation.metadata_only()
                    || matches!(operation, Operation::ApplyReviewedAccess(_))
                {
                    self.view.failure = Some(Failure::ScopeChanged);
                } else if operation == Operation::Enable && !self.view.draft.valid_files() {
                    self.view.review = None;
                    self.view.failure = Some(Failure::FileAccessReview);
                } else if (operation == Operation::DiscardBoundEnable
                    && self.view.bound_enable_discard.is_none())
                    || (operation == Operation::RestoreHost
                        && !self.view.can_review_cleanup_restore())
                {
                    self.view.review = None;
                    self.view.failure = Some(Failure::Reconciliation);
                } else if operation == Operation::Update && !self.view.update_eligible() {
                    self.view.review = None;
                    self.view.failure = Some(Failure::UpdateBlocked);
                } else if matches!(operation, Operation::Share(_)) {
                    self.view.failure = Some(Failure::InvalidDraft);
                } else if matches!(self.view.scope, Scope::Unobserved) {
                    self.view.failure = Some(Failure::RefreshFirst);
                } else {
                    if matches!(operation, Operation::Update | Operation::DiscardBoundEnable) {
                        self.view.access_requested = Some(false);
                    }
                    self.view.review = Some(operation);
                    if cleanup_pending {
                        self.view.failure = previous_failure;
                    }
                }
            }
            Action::Confirm => {
                if let Some(operation) = self.view.review.take() {
                    if operation == Operation::RecoverProfileMetadata {
                        if !self.metadata_review_current() {
                            self.view.failure = Some(Failure::ScopeChanged);
                            return;
                        }
                        self.view.access_requested = Some(false);
                        self.automatic_requested = None;
                        self.automatic_resume = None;
                        self.startup_maintenance_pending = false;
                        self.awaiting_account = false;
                        self.readiness_observation = None;
                    }
                    match operation {
                        Operation::Enable => self.view.access_requested = Some(true),
                        Operation::Disable | Operation::Uninstall => self.fence_access_request(),
                        Operation::RestoreHost => {
                            if !self.view.can_review_cleanup_restore() {
                                self.view.failure = Some(Failure::ScopeChanged);
                                return;
                            }
                            self.fence_access_request();
                            self.automatic_resume = None;
                        }
                        _ => {}
                    }
                    if self.view.repair_status == Some(RepairStatus::ReviewRequired) {
                        self.view.repair_status = matches!(operation, Operation::ApplyAccess(_))
                            .then_some(RepairStatus::Applying);
                    }
                    if operation == Operation::Uninstall
                        && matches!(&self.view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::CleanupPending)
                    {
                        self.view.repair_status = Some(RepairStatus::Cleaning);
                    }
                    if operation == Operation::RestoreHost {
                        self.view.repair_status = Some(RepairStatus::Restoring);
                    }
                    let operation = match operation {
                        Operation::ApplyAccess(desired) => {
                            self.draft_edited = true;
                            self.files_edited = true;
                            self.automatic_reviewed = true;
                            Operation::ApplyReviewedAccess(desired)
                        }
                        operation => operation,
                    };
                    self.start(operation, false, context);
                    if operation == Operation::RestoreHost && !self.view.busy {
                        self.view.repair_status = Some(RepairStatus::Blocked);
                    }
                }
            }
            Action::ReviewShare(target) => {
                self.view.review = None;
                self.view.share_review = Some(target);
                self.share_review_epoch = self
                    .share_epoch
                    .as_ref()
                    .map(|epoch| epoch.load(Ordering::Acquire));
            }
            Action::Share(target) => self.start_share(ShareStep::Bind, target, None, context),
            Action::Unshare(target) => self.start_share(ShareStep::Release, target, None, context),
            Action::SwitchShare => self.start_retained_share(ShareStep::Switch, context),
            Action::ResumeShare => self.start_retained_share(ShareStep::Resume, context),
            Action::ReleaseShare => self.start_retained_share(ShareStep::Release, context),
            Action::RollbackShare => self.start_retained_share(ShareStep::Rollback, context),
            Action::RecoverReviewedShare(step) => self.recover_reviewed_share(step, context),
            Action::RecoverShare(operation) => {
                if operation.len() > 128 || operation.chars().any(char::is_control) {
                    self.view.failure = Some(Failure::InvalidDraft);
                } else {
                    self.view.share_operation_input = operation;
                }
            }
            Action::Cancel => unreachable!(),
        }
    }

    fn start_retained_share(&mut self, step: ShareStep, context: &egui::Context) {
        let Some(sharing) = self.view.sharing.clone() else {
            self.view.failure = Some(Failure::SessionChanged);
            return;
        };
        self.start_share(step, sharing.target, Some(sharing.operation), context);
    }

    fn recover_reviewed_share(&mut self, step: ShareStep, context: &egui::Context) {
        if step.grants() {
            self.view.failure = Some(Failure::InvalidDraft);
            return;
        }
        let Some(target) = self.view.share_review.clone() else {
            self.view.failure = Some(Failure::SessionChanged);
            return;
        };
        if self
            .share_epoch
            .as_ref()
            .is_none_or(|epoch| self.share_review_epoch != Some(epoch.load(Ordering::Acquire)))
            || !self
                .share_targets
                .lock()
                .expect("healthy sharing selection")
                .contains(&target)
        {
            self.view.failure = Some(Failure::SessionChanged);
            return;
        }
        let original = self.view.share_operation_input.clone();
        if original.is_empty() {
            self.view.failure = Some(Failure::Reconciliation);
            return;
        }
        self.start_share(step, target, Some(original), context);
    }

    fn start_share(
        &mut self,
        step: ShareStep,
        target: ShareTarget,
        original: Option<String>,
        context: &egui::Context,
    ) {
        if step.grants() {
            if target.source.is_none() {
                self.view.failure = Some(Failure::ShareCapability);
                return;
            }
            if self.view.share_review.as_ref() != Some(&target) {
                self.view.failure = Some(Failure::SessionChanged);
                return;
            }
            if self
                .share_epoch
                .as_ref()
                .is_none_or(|epoch| self.share_review_epoch != Some(epoch.load(Ordering::Acquire)))
            {
                self.view.failure = Some(Failure::SessionChanged);
                return;
            }
            if self.view.owner_revision.is_none()
                || !matches!(&self.view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Provisioned)
            {
                self.view.failure = Some(Failure::OwnerApproval);
                return;
            }
        }
        let retained = self.view.sharing.as_ref().filter(|sharing| {
            sharing.target == target
                && (step != ShareStep::Bind || sharing.phase != SharePhase::Released)
        });
        let operation = if let Some(original) = original {
            original
        } else if let Some(sharing) = retained {
            sharing.operation.clone()
        } else if step == ShareStep::Bind && self.view.share_operation_input.is_empty() {
            if self
                .view
                .sharing
                .as_ref()
                .is_some_and(|sharing| sharing.phase != SharePhase::Released)
            {
                self.view.failure = Some(Failure::Reconciliation);
                return;
            }
            uuid::Uuid::new_v4().to_string()
        } else {
            if self.view.share_operation_input.is_empty() {
                self.view.failure = Some(Failure::Reconciliation);
                return;
            }
            self.view.share_operation_input.clone()
        };
        self.view.sharing = Some(ShareStatus {
            target: target.clone(),
            operation: operation.clone(),
            phase: SharePhase::Uncertain,
        });
        self.share_request = Some(ShareTask {
            target,
            operation,
            current: self.share_targets.clone(),
            epoch: self
                .share_epoch
                .as_ref()
                .zip(self.share_review_epoch)
                .map(|(epoch, expected)| (epoch.clone(), expected)),
        });
        self.start(Operation::Share(step), false, context);
    }

    fn metadata_review_current(&self) -> bool {
        self.metadata_review.as_ref().is_some_and(|review| {
            review.generation == self.generation
                && self.root.as_ref() == Some(&review.root)
                && self.view.draft.friendly_name == review.friendly_name
                && matches!(
                    self.view.metadata_recovery,
                    MetadataRecoveryState::Eligible(_) | MetadataRecoveryState::Pending(_)
                )
                && review.token.lock().is_ok_and(|token| token.is_some())
        })
    }

    fn poll_metadata(&mut self, context: &egui::Context) {
        let Some(pending) = self.pending.as_ref() else {
            return;
        };
        let result = match pending.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                context.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
            Err(TryRecvError::Disconnected) => Err(Failure::Reconciliation),
        };
        let pending = self.pending.take().expect("metadata operation");
        let same_context = pending
            .metadata_context
            .as_ref()
            .is_some_and(|(root, name)| {
                self.root.as_ref() == Some(root) && self.view.draft.friendly_name == *name
            });
        let current = same_context && pending.generation == self.generation;
        self.metadata_review = None;
        let metadata = result.ok().and_then(|report| report.metadata);
        if let Some(metadata) = metadata {
            let safe_completion = metadata.completed.as_ref().is_some_and(|s| {
                s.phase == Phase::Disabled && s.binding.is_none() && s.pending_ticket().is_none()
            });
            if current
                || same_context
                    && (safe_completion || metadata.state == MetadataRecoveryState::NoEffect)
            {
                self.view.metadata_recovery = metadata.state;
                self.view.failure = None;
                if let Some(snapshot) = metadata.completed {
                    self.view.access_requested = Some(matches!(
                        snapshot.phase,
                        Phase::EnableRequested | Phase::Provisioned | Phase::Reconciling
                    ));
                    self.view.scope = Scope::Present(Arc::new(*snapshot));
                    self.view.failure = None;
                }
                if current {
                    if let Some(review) = metadata.review {
                        self.view.metadata_review_generation = self.generation;
                        self.metadata_review = Some(MetadataReview {
                            token: Arc::new(Mutex::new(Some(review))),
                            generation: self.generation,
                            root: self.root.clone().expect("reviewed root"),
                            friendly_name: self.view.draft.friendly_name.clone(),
                        });
                    }
                }
            } else if same_context && pending.operation == Operation::InspectProfileMetadata {
                self.view.metadata_recovery = MetadataRecoveryState::NoEffect;
                self.view.failure = None;
            } else {
                self.view.metadata_recovery = MetadataRecoveryState::Incomplete;
            }
        } else {
            self.view.metadata_recovery = MetadataRecoveryState::Incomplete;
        }
        self.view.busy = false;
        self.view.cancelling = false;
        self.view.review = if current && self.metadata_review.is_some() {
            Some(Operation::RecoverProfileMetadata)
        } else {
            None
        };
        // Metadata operations never queue automatic Enable/Disable or native work.
        context.request_repaint();
    }

    fn fence_access_request(&mut self) {
        self.view.access_requested = Some(false);
        self.automatic_requested = None;
        self.awaiting_account = false;
        self.startup_maintenance_pending = false;
        self.readiness_observation = None;
    }

    fn start(&mut self, operation: Operation, fence: bool, context: &egui::Context) {
        self.view.diagnostic = None;
        self.view.runtime_history.clear();
        self.view.review = None;
        if !matches!(operation, Operation::Share(_)) {
            self.view.share_review = None;
            self.share_review_epoch = None;
        }
        let Some(root) = self.root.clone() else {
            self.view.failure = Some(Failure::PrivateStorage);
            return;
        };
        let permit = match Permit::take(&self.slots, if fence { 2 } else { 1 }) {
            Ok(permit) => permit,
            Err(error) => {
                self.view.failure = Some(error);
                return;
            }
        };
        let metadata_cancel = (operation == Operation::RecoverProfileMetadata)
            .then(|| Arc::new(AtomicBool::new(false)));
        let request = Request {
            metadata_review: if operation == Operation::RecoverProfileMetadata {
                self.metadata_review.take()
            } else {
                None
            },
            metadata_cancel: metadata_cancel.clone(),
            operation,
            expected: self.view.scope.clone(),
            draft: self.view.draft.clone(),
            root,
            cancel_fence: fence,
            owned: self.owned.clone(),
            owner_revision: self.view.owner_revision,
            sharing: self.share_request.take(),
            release: self.view.release.clone(),
            bound_enable_discard: self.view.bound_enable_discard.clone(),
        };
        self.view.cleanup_verified_for_manual_review = false;
        if operation.uses_bundle() {
            self.view.bundle_status = BundleStatus::Acquiring;
        }
        if !fence && !matches!(operation, Operation::Share(_)) {
            *self.owned.lock().expect("healthy owned scope") = None;
        }
        let (sender, result) = mpsc::sync_channel(1);
        // Two bundle transitions plus the single foreground device prompt;
        // status must never displace the code needed to finish explicit sign-in.
        let (progress_sender, progress) = mpsc::sync_channel(3);
        let cancel = CancellationToken::new();
        let worker_cancel = cancel.clone();
        let backend = self.backend.clone();
        let repaint = context.clone();
        self.generation = self.generation.wrapping_add(1);
        let pending = Pending {
            metadata_context: operation
                .metadata_only()
                .then(|| (request.root.clone(), request.draft.friendly_name.clone())),
            metadata_cancel,
            generation: self.generation,
            operation,
            cancel,
            result,
            progress,
            sharing: request.sharing.clone(),
        };
        match std::thread::Builder::new()
            .name("desktop-remote-access".into())
            .spawn(move || {
                let report = backend.execute(request, &worker_cancel, progress_sender);
                // All native work and its context must drain before the UI can
                // consume completion and admit the next operation.
                drop(worker_cancel);
                drop(backend);
                drop(permit);
                let _ = sender.send(report);
                repaint.request_repaint();
            }) {
            Ok(_) => {
                if fence {
                    self.fence = Some(pending);
                } else {
                    self.pending = Some(pending);
                }
                self.view.busy = true;
                context.request_repaint_after(std::time::Duration::from_millis(100));
            }
            Err(_) => self.view.failure = Some(Failure::Busy),
        }
    }

    fn cancel(&mut self, context: &egui::Context) {
        self.repair_request = None;
        self.repair_scope = None;
        if self.view.repair_status.is_some() {
            self.view.repair_status = Some(RepairStatus::Cancelled);
        }
        self.automatic_requested = None;
        self.startup_maintenance_pending = false;
        self.awaiting_account = false;
        self.readiness_observation = None;
        self.view.diagnostic = None;
        if self.view.cancelling {
            return;
        }
        let Some(pending) = &self.pending else {
            self.view.review = None;
            return;
        };
        if let Some(flag) = &pending.metadata_cancel {
            flag.store(true, Ordering::Release);
        }
        pending.cancel.cancel();
        let needs_fence = pending.operation.needs_cancel_fence();
        let share_grant = matches!(pending.operation, Operation::Share(step) if step.grants());
        self.generation = self.generation.wrapping_add(1);
        self.view.cancelling = true;
        self.view.device_code = None;
        self.view.device_copied = None;
        self.view.device_opened = None;
        self.device_actions = super::tunnel_browser::DeviceActions::default();
        self.view.failure = Some(Failure::Cancelled);
        if pending.operation.uses_bundle() {
            self.view.bundle_status = BundleStatus::Cancelled;
        }
        if needs_fence && self.fence.is_none() {
            self.start(Operation::Disable, true, context);
        } else if share_grant && self.fence.is_none() {
            if let Some(sharing) = &mut self.view.sharing {
                sharing.phase = SharePhase::Uncertain;
                self.share_request = Some(ShareTask {
                    target: sharing.target.clone(),
                    operation: sharing.operation.clone(),
                    current: self.share_targets.clone(),
                    epoch: None,
                });
                self.start(Operation::Share(ShareStep::Release), true, context);
            }
        }
        // Admission remains held until the backend returns and its context
        // drains. A cancellation token or UI deadline cannot release it.
    }

    pub fn poll(&mut self, context: &egui::Context) {
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.operation.metadata_only())
        {
            self.poll_metadata(context);
            return;
        }
        if !self.view.cancelling
            && self.pending.as_ref().is_some_and(|pending| {
                matches!(pending.operation, Operation::Share(step) if step.grants())
                    && pending
                        .sharing
                        .as_ref()
                        .is_none_or(|task| !task.is_current(&pending.cancel))
            })
        {
            self.cancel(context);
        }
        for fence in [false, true] {
            let slot = if fence {
                &mut self.fence
            } else {
                &mut self.pending
            };
            let Some(pending) = slot else { continue };
            if pending.generation == self.generation {
                while let Ok(progress) = pending.progress.try_recv() {
                    match progress {
                        Progress::DeviceCode(code) => {
                            if self
                                .view
                                .device_code
                                .as_ref()
                                .is_none_or(|current| current.0.as_str() != code.0.as_str())
                            {
                                self.device_actions =
                                    super::tunnel_browser::DeviceActions::default();
                                #[cfg(not(test))]
                                self.device_actions.initial(&code.0);
                                (self.view.device_copied, self.view.device_opened) =
                                    self.device_actions.delivery();
                            }
                            self.view.device_code = Some(code);
                        }
                        Progress::Bundle(status) => self.view.bundle_status = status,
                    }
                }
            }
            let result = match pending.result.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Disconnected) => Some(Err(Failure::Reconciliation)),
                Err(TryRecvError::Empty) => None,
            };
            if let Some(result) = result {
                let pending = slot
                    .take()
                    .expect("completed operation belongs to this slot");
                if pending.generation == self.generation {
                    self.view.device_code = None;
                    self.view.device_copied = None;
                    self.view.device_opened = None;
                    self.device_actions = super::tunnel_browser::DeviceActions::default();
                    if pending.operation.uses_bundle() {
                        self.view.bundle_status = match &result {
                            Ok(report) if report.failure == Some(Failure::Cancelled) => {
                                BundleStatus::Cancelled
                            }
                            Err(Failure::Cancelled) => BundleStatus::Cancelled,
                            Ok(report)
                                if report.failure.is_none()
                                    || report.setup_complete
                                        && matches!(
                                            report.failure,
                                            Some(Failure::Observation { .. })
                                        ) =>
                            {
                                BundleStatus::Complete
                            }
                            _ => BundleStatus::Blocked,
                        };
                    }
                    match result {
                        Ok(mut report) => {
                            if self.view.repair_status == Some(RepairStatus::Restarting)
                                && self.repair_scope.as_ref() != Some(&report.scope)
                                && report.failure.is_none()
                            {
                                report.failure = Some(Failure::ScopeChanged);
                            }
                            if report.failure.is_none() {
                                use festerm_host_setup::controller::RunState;
                                if pending.operation == Operation::Start
                                    && self.view.repair_status == Some(RepairStatus::Restarting)
                                    && matches!(
                                        report.last_run,
                                        Some(RunState::Stopped | RunState::Failed)
                                    )
                                {
                                    // Native Start can finish before new run history is published.
                                    report.last_run = None;
                                }
                                if report.last_run == Some(RunState::Starting)
                                    && self.readiness_observation.is_none()
                                    && (matches!(
                                        pending.operation,
                                        Operation::ApplyAccess(true)
                                            | Operation::ApplyReviewedAccess(true)
                                    ) || self.startup_maintenance_pending
                                        || self.view.repair_status
                                            == Some(RepairStatus::Restarting))
                                {
                                    self.readiness_observation =
                                        Some((12, std::time::Instant::now()));
                                }
                                if pending.operation == Operation::Start
                                    && self.view.repair_status == Some(RepairStatus::Restarting)
                                    && self.readiness_observation.is_none()
                                    && report.last_run.is_none()
                                {
                                    self.readiness_observation =
                                        Some((12, std::time::Instant::now()));
                                }
                                if let Some((remaining, _)) = self.readiness_observation {
                                    match report.last_run {
                                        Some(RunState::Listening) => {
                                            self.readiness_observation = None
                                        }
                                        Some(RunState::Stopped | RunState::Failed) => {
                                            report.failure =
                                                Some(Failure::NativeObservationUnqualified);
                                            self.readiness_observation = None;
                                        }
                                        Some(RunState::Starting) | None => {
                                            if remaining == 0 {
                                                report.failure = Some(Failure::NativeTimeout);
                                                self.readiness_observation = None;
                                            } else {
                                                self.readiness_observation = Some((
                                                    remaining - 1,
                                                    std::time::Instant::now()
                                                        + std::time::Duration::from_secs(1),
                                                ));
                                            }
                                        }
                                    }
                                }
                            } else {
                                self.readiness_observation = None;
                            }
                            self.automatic_resume = report.automatic_desired;
                            if pending.operation == Operation::Refresh && !self.files_edited {
                                if let Scope::Present(snapshot) = &report.scope {
                                    self.view.draft.files = FileAccessDraft::from_policy(
                                        snapshot.settings.filesystem.as_ref(),
                                    );
                                }
                            }
                            if pending.operation == Operation::Refresh && !self.draft_edited {
                                if let Scope::Present(snapshot) = &report.scope {
                                    self.view.draft.friendly_name =
                                        snapshot.settings.friendly_name.clone();
                                    self.view.draft.allow_creation =
                                        snapshot.settings.allow_creation;
                                    self.view.draft.allow_session_termination =
                                        snapshot.settings.allow_session_termination;
                                    self.view.draft.ordinary_access =
                                        snapshot.settings.ordinary_access;
                                    self.view.draft.startup_at_sign_in =
                                        snapshot.settings.startup == Startup::UserSignIn;
                                    if let Some(binding) = &snapshot.binding {
                                        if let Some(account) =
                                            binding.account.strip_prefix("github:")
                                        {
                                            self.view.draft.account = account.into();
                                        }
                                    }
                                }
                            }
                            self.view.scope = report.scope;
                            if matches!(&self.view.scope, Scope::Present(snapshot) if
                                matches!(snapshot.phase, Phase::CleanupPending | Phase::Removed))
                            {
                                self.fence_access_request();
                                self.automatic_resume = None;
                            }
                            self.view.release = report.release;
                            self.view.process = report.process;
                            self.view.last_run = report.last_run;
                            self.view.runtime_history = if !self.view.cancelling
                                && matches!(&self.view.scope, Scope::Present(_))
                                && !matches!(
                                    report.failure,
                                    Some(
                                        Failure::Cancelled
                                            | Failure::ScopeChanged
                                            | Failure::SessionChanged
                                    )
                                ) {
                                report.runtime_history
                            } else {
                                Vec::new()
                            };
                            self.view.owner_binding = report.owner_binding;
                            self.view.owner_approved = report.owner_approved;
                            self.view.owner_revision = report.owner_revision;
                            self.view.cleanup = report.cleanup;
                            self.view.bound_enable_discard = report.bound_enable_discard;
                            self.view.cleanup_verified_for_manual_review =
                                report.cleanup_verified_for_manual_review;
                            self.view.diagnostic = if !self.view.cancelling
                                && report.failure.is_some()
                                && !matches!(
                                    report.failure,
                                    Some(
                                        Failure::Cancelled
                                            | Failure::ScopeChanged
                                            | Failure::SessionChanged
                                    )
                                ) {
                                report.diagnostic
                            } else {
                                None
                            };
                            self.view.failure = report.failure;
                            if self.view.repair_status == Some(RepairStatus::Cleaning) {
                                self.view.repair_status = Some(
                                    if matches!(&self.view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Removed)
                                    {
                                        RepairStatus::CleanupComplete
                                    } else if self.view.cleanup_verified_for_manual_review
                                        && matches!(&self.view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::CleanupPending)
                                    {
                                        RepairStatus::CleanupReview
                                    } else {
                                        RepairStatus::Blocked
                                    },
                                );
                            }
                            if self.view.repair_status == Some(RepairStatus::Restoring) {
                                self.view.repair_status = Some(
                                    if self.view.failure.is_none()
                                        && matches!(&self.view.scope, Scope::Present(snapshot)
                                            if snapshot.phase == Phase::Disabled)
                                    {
                                        RepairStatus::RestoredOff
                                    } else {
                                        RepairStatus::Blocked
                                    },
                                );
                            }
                            if self.view.repair_status == Some(RepairStatus::Applying) {
                                self.view.repair_status = Some(if self.view.failure.is_some() {
                                    RepairStatus::Blocked
                                } else if pending.operation == Operation::ApplyReviewedAccess(false)
                                {
                                    RepairStatus::Off
                                } else if self.view.last_run
                                    == Some(festerm_host_setup::controller::RunState::Listening)
                                {
                                    RepairStatus::Ready
                                } else {
                                    self.repair_scope = Some(self.view.scope.clone());
                                    if self.readiness_observation.is_none() {
                                        self.readiness_observation =
                                            Some((11, std::time::Instant::now()));
                                    }
                                    RepairStatus::Restarting
                                });
                            }
                            if self.view.repair_status == Some(RepairStatus::Restarting) {
                                if self.view.failure.is_some() {
                                    self.view.repair_status = Some(RepairStatus::Blocked);
                                } else if self.view.last_run
                                    == Some(festerm_host_setup::controller::RunState::Listening)
                                {
                                    self.view.repair_status = Some(RepairStatus::Ready);
                                }
                            }
                            if let Some(sharing) = report.sharing {
                                self.view.sharing = Some(sharing);
                            }
                        }
                        Err(error) => {
                            // A failed mandatory observation cannot leave an
                            // obsolete pre-operation phase presented as current.
                            if pending.operation == Operation::Refresh
                                || matches!(
                                    pending.operation,
                                    Operation::ApplyAccess(_) | Operation::ApplyReviewedAccess(_)
                                )
                                || matches!(error, Failure::Observation { .. })
                                || matches!(
                                    pending.operation,
                                    Operation::Enable | Operation::RestoreHost
                                ) && matches!(
                                    error,
                                    Failure::Busy
                                        | Failure::Timeout
                                        | Failure::NativeTimeout
                                        | Failure::PrivateStorage
                                        | Failure::NativeObservationUnqualified
                                        | Failure::ScopeChanged
                                        | Failure::Reconciliation
                                        | Failure::CloudUncertain
                                )
                            {
                                self.view.scope = Scope::Unobserved;
                                self.view.owner_binding = None;
                                self.view.owner_approved = false;
                                self.view.owner_revision = None;
                            }
                            self.view.last_run = None;
                            self.view.runtime_history.clear();
                            self.view.process = None;
                            self.view.release = None;
                            self.view.bound_enable_discard = None;
                            self.view.diagnostic = None;
                            self.view.failure = Some(error);
                            if matches!(
                                self.view.repair_status,
                                Some(
                                    RepairStatus::Restarting
                                        | RepairStatus::Applying
                                        | RepairStatus::Cleaning
                                        | RepairStatus::Restoring
                                )
                            ) {
                                self.view.repair_status = Some(RepairStatus::Blocked);
                            }
                        }
                    }
                }
            }
        }
        self.view.busy = self.pending.is_some() || self.fence.is_some();
        if self.view.busy {
            context.request_repaint_after(std::time::Duration::from_millis(100));
        } else {
            self.view.cancelling = false;
            if let Some(mut expected) = self.off_after_drain.take() {
                // An initially absent host can become bound only through the
                // exact foreground worker's protected owned-scope checkpoint.
                if let Some(owned) = self.owned.lock().expect("healthy owned scope").clone() {
                    let same = match &expected {
                        Scope::Absent => true,
                        Scope::Present(snapshot) => {
                            snapshot.installation == owned.installation
                                && snapshot.origin == owned.origin
                                && (snapshot.binding.is_none() || snapshot.binding == owned.binding)
                        }
                        Scope::Unobserved => false,
                    };
                    if same {
                        expected = Scope::Present(Arc::new(owned));
                    }
                }
                self.off_after_refresh = Some(expected);
                self.view.failure = None;
                self.start(Operation::Refresh, false, context);
                return;
            }
            if let Some(expected) = self.off_after_refresh.take() {
                let same = match (&expected, &self.view.scope) {
                    (Scope::Absent, Scope::Absent) => true,
                    (Scope::Present(expected), Scope::Present(current)) => {
                        expected.installation == current.installation
                            && expected.origin == current.origin
                            && expected.binding == current.binding
                    }
                    _ => false,
                };
                if same
                    && (self.view.failure.is_none()
                        || matches!(
                            self.view.failure,
                            Some(
                                Failure::Reconciliation
                                    | Failure::Maintenance(
                                        MaintenanceIssue::Interrupted
                                            | MaintenanceIssue::HostChanged
                                            | MaintenanceIssue::ReleaseChanged
                                            | MaintenanceIssue::TargetVersionChanged
                                            | MaintenanceIssue::Invalid
                                    )
                                    | Failure::Observation {
                                        boundary: ObservationBoundary::RunHistory,
                                        ..
                                    }
                            )
                        ))
                {
                    self.view.failure = None;
                    self.apply_access(false, context);
                } else if !same {
                    self.view.failure = Some(Failure::ScopeChanged);
                }
                return;
            }
            if let Some(request) = self.repair_request.take() {
                self.finish_repair(request, context);
                return;
            }
            if self.view.failure.is_some() {
                self.automatic_requested = None;
                self.startup_maintenance_pending = false;
                self.readiness_observation = None;
            } else if let Some(desired) = self.automatic_requested.take() {
                self.apply_access_with_policy(desired, self.automatic_reviewed, context);
            } else if self.startup_maintenance_pending {
                self.startup_maintenance_pending = false;
                let desired = self.automatic_resume.or_else(|| match &self.view.scope {
                    Scope::Present(snapshot) if snapshot.phase == Phase::Provisioned => Some(true),
                    Scope::Present(snapshot) if snapshot.phase == Phase::Disabled => Some(false),
                    _ => None,
                });
                let needs_update =
                    self.view.release.as_ref().is_some_and(|release| {
                        release.update_available(festerm_host_setup::VERSION)
                    });
                let needs_start = matches!(&self.view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Provisioned)
                    && matches!(
                        self.view.last_run,
                        Some(
                            festerm_host_setup::controller::RunState::Stopped
                                | festerm_host_setup::controller::RunState::Failed
                        )
                    );
                if let Some(desired) = desired
                    .filter(|_| needs_update || needs_start || self.automatic_resume.is_some())
                {
                    self.apply_access(desired, context);
                } else if matches!(&self.view.scope, Scope::Present(snapshot)
                    if !matches!(snapshot.phase, Phase::Provisioned | Phase::Disabled | Phase::Removed))
                {
                    self.view.failure = Some(Failure::Reconciliation);
                }
            } else if let Some((_, due)) = self.readiness_observation {
                let now = std::time::Instant::now();
                if now >= due {
                    self.start(Operation::Refresh, false, context);
                } else {
                    context.request_repaint_after(due - now);
                }
            }
        }
    }

    fn finish_repair(&mut self, request: RepairRequest, context: &egui::Context) {
        if self.view.failure.is_some() && matches!(self.view.scope, Scope::Unobserved) {
            self.view.repair_status = Some(RepairStatus::Blocked);
            return;
        }
        if !matches!(request.expected, Scope::Unobserved) && request.expected != self.view.scope {
            self.view.failure = Some(Failure::ScopeChanged);
            self.view.repair_status = Some(RepairStatus::Blocked);
            return;
        }
        if self.view.can_review_cleanup_restore() {
            self.view.repair_status = Some(RepairStatus::CleanupChoices);
            return;
        }
        let step = if self.view.failure.is_none()
            && self.automatic_resume.is_some()
            && !matches!(&self.view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::CleanupPending)
        {
            // Retained maintenance needs consent to its original bounded path,
            // not a new restart inferred from the current observation.
            Ok(Some(Operation::ApplyAccess(request.desired)))
        } else {
            automatic::repair_step(&self.view, request.desired)
        };
        match step {
            Ok(None) => {
                self.view.repair_status = Some(if request.desired {
                    RepairStatus::Ready
                } else {
                    RepairStatus::Off
                });
            }
            Ok(Some(Operation::Start)) if !matches!(request.expected, Scope::Unobserved) => {
                self.repair_scope = Some(self.view.scope.clone());
                self.view.repair_status = Some(RepairStatus::Restarting);
                self.start(Operation::Start, false, context);
                if !self.view.busy {
                    self.view.repair_status = Some(RepairStatus::Blocked);
                }
            }
            Ok(Some(Operation::Refresh)) => {
                self.repair_scope = Some(self.view.scope.clone());
                self.view.repair_status = Some(RepairStatus::Restarting);
                self.readiness_observation = Some((11, std::time::Instant::now()));
                context.request_repaint();
            }
            Ok(Some(operation)) => {
                self.action(Action::Review(operation), context);
                self.view.repair_status = Some(if self.view.review.is_some() {
                    RepairStatus::ReviewRequired
                } else {
                    RepairStatus::Blocked
                });
            }
            Err(error) => {
                self.view.failure = Some(error);
                self.view.repair_status = Some(RepairStatus::Blocked);
            }
        }
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.cancel(&egui::Context::default());
    }
}

impl super::FesTermApp {
    pub(crate) fn dispatch_local_remote_access(&mut self, action: Action, context: &egui::Context) {
        if matches!(
            &action,
            Action::RequestAccess(false) | Action::AbandonMaintenance
        ) || (matches!(&action, Action::Confirm)
            && matches!(
                self.local_remote_access.view().review,
                Some(Operation::Disable | Operation::ApplyAccess(false))
            ))
        {
            self.suspend_profile_hosting();
        }
        let target = match &action {
            Action::ReviewShare(target) | Action::Share(target) | Action::Unshare(target) => {
                Some(target)
            }
            _ => None,
        };
        let targets = self.state.local_share_targets();
        if target.is_some_and(|target| !targets.contains(target)) {
            self.local_remote_access.reject_changed_session();
            return;
        }
        self.local_remote_access.observe_share_targets(targets);
        self.local_remote_access
            .observe_share_epoch(self.state.local_share_epoch());
        self.local_remote_access.action(action, context);
    }
}
