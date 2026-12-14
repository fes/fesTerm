//! Foreground-only HOST consent and authorized inventory. Public recipes enter
//! as untrusted selection hints, never as native credential references.

use super::FesTermApp;
use crate::tabs::{AppCommand, AppState, TabContent, TabId};
use eframe::egui;
use festerm_config::{
    host_recipes::{
        AccountReference, ConnectionBehavior, HostHint, HostReference, Lifetime, PublicRecipe,
        Recipe,
    },
    DevTunnelAccount,
};
use festerm_secret_store::{SecretReference, SecretStore, SecretStoreError};
use festerm_tunnel_bridge::host_client::{
    self,
    approvals::{Receipt, ReceiptIndex, ReviewedOwner},
    ApprovedAttachment, ApprovedContext, ClientContext, CreationIntent, CreationMode, EndIntent,
    Inventory, Outcome, Scope, Target, Worker,
};
use festerm_tunnel_client::{
    host_control::{Binding, ConnectionPermit},
    identity::{self, Identity},
    service::{self, ResolvedTunnel},
};
use std::{
    sync::{mpsc, Arc, OnceLock},
    time::{Duration, Instant},
};
use tokio_util::sync::CancellationToken;

/// Local worker metadata; authentication recovery is never inferred from text.
pub(crate) struct RequestFailure {
    pub(crate) message: String,
    pub(crate) needs_sign_in: bool,
}
impl std::fmt::Debug for RequestFailure {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("HostRequestFailure")
            .field("needs_sign_in", &self.needs_sign_in)
            .finish()
    }
}
impl RequestFailure {
    fn renewal(error: festerm_tunnel_client::Error) -> Self {
        use festerm_tunnel_client::Error;
        if error == Error::Expired {
            return Self::expired();
        }
        let mut failure = Self::from(error);
        if !matches!(error, Error::Cancelled | Error::Busy | Error::Store) {
            failure.needs_sign_in = true;
            failure.message.push_str(" Account renewal did not complete. Sign in again in Settings; no credential exchange was replayed.");
        }
        failure
    }

    // Initial account reads only. A later refresh fence/publication Store error
    // retains its existing uncertain-outcome and recovery semantics.
    fn credential_read(error: SecretStoreError) -> Self {
        let message = match error {
            SecretStoreError::Missing => "Saved sign-in is missing. Sign in again in Settings.",
            SecretStoreError::LockedOrUnavailable => {
                "Secure storage is locked or unavailable. Unlock it or check its service, then retry."
            }
            SecretStoreError::Unsupported => "Secure storage is not supported in this build.",
            SecretStoreError::BackendFailure => {
                "Secure storage could not be read. Check your system credential storage, then retry."
            }
            SecretStoreError::InvalidReference => {
                "Saved sign-in data is invalid. Review this account in Settings."
            }
            SecretStoreError::TooLarge => {
                "Saved sign-in data exceeds the supported limit. Review this account in Settings."
            }
        };
        Self::from(message)
    }

    fn expired() -> Self {
        Self {
            message: "GitHub sign-in expired. Sign in again to continue.".into(),
            needs_sign_in: true,
        }
    }
}
impl From<String> for RequestFailure {
    fn from(message: String) -> Self {
        Self {
            message,
            needs_sign_in: false,
        }
    }
}
impl From<&str> for RequestFailure {
    fn from(message: &str) -> Self {
        message.to_owned().into()
    }
}
impl From<festerm_tunnel_client::Error> for RequestFailure {
    fn from(error: festerm_tunnel_client::Error) -> Self {
        Self {
            message: error.to_string(),
            needs_sign_in: matches!(
                error.original_error(),
                festerm_tunnel_client::Error::Expired
                    | festerm_tunnel_client::Error::AccountChanged
            ),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReauthenticationOrigin {
    Discovery {
        tab: TabId,
        request: egui::Id,
    },
    Browser {
        tab: TabId,
        request: egui::Id,
        generation: u64,
    },
}
/// Ephemeral dispatch witness. It is never serialized or copied into logs.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Reauthentication {
    pub(crate) origin: ReauthenticationOrigin,
    pub(crate) account: DevTunnelAccount,
}
impl std::fmt::Debug for Reauthentication {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str("HostReauthentication(<private>)")
    }
}

enum ResultEvent {
    Prepared(Receipt),
    Resolved(Box<(Receipt, ResolvedTunnel)>),
    Ordinary(Box<(host_client::ordinary::OrdinaryContext, Inventory)>),
    EndPrepared(festerm_host_protocol::OperationId, Arc<EndIntent>),
}

enum Action {
    Reauthenticate,
    Ordinary,
    AdvancedOwner,
    Load,
    Prepare,
    Inventory,
    Attach(Target),
    ReviewTakeover(Target),
    ConfirmTakeover,
    CancelTakeover,
    ReviewEnd(Target),
    ConfirmEnd,
    CancelEnd,
    EnsureProfile {
        logical: host_client::LogicalSessionId,
        revision: festerm_host_protocol::Epoch,
        name: String,
    },
    Create,
}

/// Reuse only an unambiguous same-account, exact-locator public identity.
/// The protected receipt and live host pin still have to verify before inventory.
fn known_host_reference(
    context: &egui::Context,
    configuration: &festerm_config::Configuration,
    account_id: u64,
    locator: &str,
) -> Option<HostReference> {
    let remembered = crate::screens::host_workspace::remembered_hosts(context);
    let candidates = remembered
        .iter()
        .filter(|host| host.hint.locator == locator)
        .map(|host| &host.reference)
        .chain(
            configuration
                .host_recipes()
                .recipes()
                .iter()
                .filter_map(|recipe| {
                    recipe
                        .host_hint
                        .as_ref()
                        .filter(|hint| hint.locator == locator)
                        .map(|_| &recipe.host)
                }),
        )
        .filter(|reference| reference.account == AccountReference::Github { account_id });
    let mut known = None;
    for reference in candidates {
        if known.as_ref().is_some_and(|known| known != reference) {
            return None;
        }
        known = Some(reference.clone());
    }
    known
}

fn ordinary_privacy_loss(cancel: CancellationToken) -> Arc<dyn Fn() + Send + Sync> {
    Arc::new(move || cancel.cancel())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PrivacyPreparationFailure {
    Unavailable,
    Timeout,
    CleanupUnresolved,
}

impl PrivacyPreparationFailure {
    fn notice(self) -> &'static str {
        match self {
            Self::Unavailable => {
                "Device privacy monitoring could not start. Check Diagnostics before retrying."
            }
            Self::Timeout => {
                "Device privacy monitoring did not become ready. Retry explicitly after preparation finishes."
            }
            Self::CleanupUnresolved => {
                "Device privacy cleanup is unresolved. Restart fesTerm before connecting again."
            }
        }
    }
}

#[derive(Clone)]
pub(super) struct PrivacyPreparationDiagnostic {
    generation: u64,
    failure: Arc<OnceLock<PrivacyPreparationFailure>>,
    windows_startup: Arc<OnceLock<crate::recording_privacy::WindowsPrivacyDiagnostic>>,
}

impl PrivacyPreparationDiagnostic {
    pub(super) fn new(generation: u64) -> Self {
        Self {
            generation,
            failure: Arc::new(OnceLock::new()),
            windows_startup: Arc::new(OnceLock::new()),
        }
    }
}

fn record_privacy_preparation_failure(
    diagnostic: &PrivacyPreparationDiagnostic,
    browser_cancel: &CancellationToken,
    failure: PrivacyPreparationFailure,
    context: &egui::Context,
) {
    // Browser/user cancellation is distinct from the child transport cancellation
    // caused by privacy loss. This slot carries metadata, never authority.
    if !browser_cancel.is_cancelled() && diagnostic.failure.set(failure).is_ok() {
        context.request_repaint();
    }
}

fn record_privacy_preparation_report(
    diagnostic: &PrivacyPreparationDiagnostic,
    browser_cancel: &CancellationToken,
    report: crate::recording_privacy::PreparationFailureReport,
    context: &egui::Context,
) {
    if browser_cancel.is_cancelled() {
        return;
    }
    // Initialize detail only while winning the existing first-failure slot.
    // Readers require that slot before exposing detail, so repeated callbacks
    // cannot combine an earlier failure with a later diagnostic.
    let mut recorded = false;
    diagnostic.failure.get_or_init(|| {
        if let Some(detail) = report.windows_startup {
            let _ = diagnostic.windows_startup.set(detail);
        }
        recorded = true;
        if report.cleanup_unresolved {
            PrivacyPreparationFailure::CleanupUnresolved
        } else {
            PrivacyPreparationFailure::Unavailable
        }
    });
    if recorded {
        context.request_repaint();
    }
}

fn valid_session_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control)
}

pub(super) const MAX_PARALLEL_DISCOVERIES: usize = 3;
const MAX_QUEUED_DISCOVERIES: usize = 32;
// Native vault prompts are human-paced. Only service resolution consumes the
// separate network budget; a cancelled native call retains its admission permit
// until it returns and cannot publish a late result.
const OWNER_VAULT_BUDGET: Duration = Duration::from_secs(300);
const HOST_RESOLUTION_BUDGET: Duration = Duration::from_secs(30);

fn owner_worker_budget(action: &Action) -> Duration {
    OWNER_VAULT_BUDGET
        + if matches!(action, Action::Inventory) {
            HOST_RESOLUTION_BUDGET
        } else {
            Duration::ZERO
        }
}

fn deliver_owner_completion<T>(
    sender: &mpsc::SyncSender<T>,
    cancel: &CancellationToken,
    result: T,
) -> bool {
    !cancel.is_cancelled() && sender.try_send(result).is_ok()
}

// Reuse the checkpoint's immutable review as well as its original operation.
// Display names can change independently of the confirmed exact target.
fn prepare_end_original(
    approved: &ClientContext,
    intent: Arc<EndIntent>,
    store: Arc<host_client::originals::OriginalStore>,
    originals: Vec<host_client::originals::RecoveredOriginal>,
    review_text: String,
) -> Result<Arc<EndIntent>, RequestFailure> {
    let mut previous = originals
        .into_iter()
        .filter_map(|original| match original.intent {
            host_client::originals::RecoveredIntent::End(previous)
                if previous.target() == intent.target() =>
            {
                Some((previous, original.review))
            }
            _ => None,
        });
    let selected = previous.next();
    if previous.next().is_some() {
        return Err("A previous termination needs attention.".into());
    }
    let (intent, review) = if let Some((previous, captured_review)) = selected {
        if !previous.matches_context(approved)
            || intent.is_issued() && intent.operation() != previous.operation()
        {
            return Err("A previous termination needs attention.".into());
        }
        (previous, captured_review)
    } else {
        (intent, review_text)
    };
    intent
        .protect_original(store, review)
        .map_err(|_| RequestFailure::from("Couldn’t prepare session termination."))?;
    Ok(intent)
}

/// Reserves a discovery permit only when another permit would still remain,
/// so background host refreshes never take the last connection slot.
fn reserve_with_headroom(budgets: &host_client::Budgets) -> Option<ConnectionPermit> {
    let permit = ConnectionPermit::reserve(budgets).ok()?;
    ConnectionPermit::reserve(budgets).ok()?;
    Some(permit)
}

pub(super) struct QueuedDiscovery {
    tab: TabId,
    request: egui::Id,
    account: DevTunnelAccount,
}

pub(super) struct Discovery {
    tab: TabId,
    request: egui::Id,
    account: DevTunnelAccount,
    cancel: CancellationToken,
    receiver: mpsc::Receiver<Result<Vec<service::TunnelSummary>, RequestFailure>>,
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[cfg(test)]
type OrdinaryFuture = std::pin::Pin<
    Box<
        dyn std::future::Future<
                Output = Result<
                    (host_client::ordinary::OrdinaryContext, Inventory),
                    host_client::Failure,
                >,
            > + Send,
    >,
>;
#[cfg(test)]
type OrdinaryService = Arc<dyn Fn(u64, String, CancellationToken) -> OrdinaryFuture + Send + Sync>;

struct TakeoverReview {
    reviewed: host_client::ReviewedTakeover,
    host: HostReference,
    locator: String,
    name: String,
    host_name: String,
    cancel_focused: bool,
}

struct EndReview {
    intent: Arc<EndIntent>,
    name: String,
    host_name: String,
    generation: u64,
    cancel_focused: bool,
}

#[derive(Clone, Copy)]
enum SessionReviewKind {
    Takeover,
    Terminate,
}

fn show_session_action_review(
    context: &egui::Context,
    id: egui::Id,
    kind: SessionReviewKind,
    name: &str,
    host_name: &str,
    busy: bool,
    cancel_focused: &mut bool,
) -> Option<Action> {
    use festerm_ui_egui::controls::{
        action_footer, action_footer_height, ActionButtonRole, FooterAction,
    };
    let (title, label, summary, role, confirm, dismiss) = match kind {
        SessionReviewKind::Takeover => (
            "Take over session?",
            "Take over",
            "Disconnect the current view and continue here.",
            ActionButtonRole::Accent,
            Action::ConfirmTakeover,
            Action::CancelTakeover,
        ),
        SessionReviewKind::Terminate => (
            "Terminate session?",
            "Terminate",
            "This ends the shell and stops programs running in it.",
            ActionButtonRole::DangerOutline,
            Action::ConfirmEnd,
            Action::CancelEnd,
        ),
    };
    let mut action = None;
    let modal = egui::Modal::new(id).show(context, |ui| {
        super::confirmations::prepare_confirmation(ui, context, 400.0);
        let actions = [
            FooterAction::new("Cancel", ActionButtonRole::Secondary),
            FooterAction::new(label, role).enabled(!busy),
        ];
        let body_height = (ui.available_height()
            - action_footer_height(ui, &actions)
            - 8.0
            - ui.spacing().item_spacing.y * 2.0)
            .max(0.0);
        egui::ScrollArea::vertical()
            .max_height(body_height)
            .show(ui, |ui| {
                ui.heading(title);
                ui.label(format!("{name} on {host_name}"));
                ui.label(summary);
            });
        ui.add_space(8.0);
        let [cancel, confirm_button] = action_footer(ui, actions);
        if !*cancel_focused {
            cancel.request_focus();
            *cancel_focused = true;
        }
        if cancel.clicked() || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
            action = Some(false);
        } else if confirm_button.clicked() {
            action = Some(true);
        }
    });
    if modal.should_close() || action == Some(false) {
        Some(dismiss)
    } else {
        action.map(|_| confirm)
    }
}

pub(super) struct Browser {
    tab: TabId,
    request: egui::Id,
    recipe: PublicRecipe,
    account: DevTunnelAccount,
    account_reference: SecretReference,
    cancel: CancellationToken,
    prerequisite: zeroize::Zeroizing<String>,
    fingerprint: String,
    consent: bool,
    host_approved: bool,
    creation_confirmed: bool,
    locator: String,
    receipt: Option<Receipt>,
    ordinary: Option<host_client::ordinary::OrdinaryContext>,
    ordinary_selected: bool,
    ordinary_lifetime: Option<CancellationToken>,
    privacy_preparation: Option<PrivacyPreparationDiagnostic>,
    #[cfg(test)]
    ordinary_service: Option<OrdinaryService>,
    #[cfg(test)]
    ordinary_privacy_loss: Option<Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(test)]
    gallery_owner: Option<(festerm_tunnel_bridge::owner_auth::OwnerBinding, [u8; 32])>,
    #[cfg(test)]
    gallery_original: Option<(String, bool)>,
    resolved: Option<ResolvedTunnel>,
    receiver: Option<mpsc::Receiver<Result<ResultEvent, RequestFailure>>>,
    pending_deadline: Option<(Instant, CancellationToken)>,
    worker: Option<Worker>,
    inventory: Option<Inventory>,
    end_review: Option<EndReview>,
    takeover_review: Option<TakeoverReview>,
    ending: Option<Target>,
    generation: u64,
    feedback: Option<String>,
    needs_sign_in: bool,
    workspace: bool,
    discovered: bool,
    directory_only: bool,
    auto_connect: bool,
    new_session: bool,
    session_name: String,
    profile_name: String,
    unbound: bool,
    resolve_after_load: bool,
    profile_target: Option<Target>,
    save_new_profile: bool,
    pending_created_profile: Option<(Scope, host_client::AttachmentId, String)>,
    profile_label: Option<String>,
}

impl Drop for Browser {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[cfg(test)]
impl FesTermApp {
    pub(crate) fn gallery_host_browser(scene: &str) -> Self {
        let requested_scene = scene;
        let scene = match scene {
            "retry-original"
            | "resolved-original"
            | "always-create"
            | "attach-only"
            | "workspace-new-shell"
            | "workspace-new-shell-narrow" => "create",
            "workspace-sessions"
            | "workspace-narrow"
            | "workspace-save-profile"
            | "workspace-save-failed"
            | "workspace-save-result"
            | "workspace-takeover"
            | "workspace-terminate"
            | "workspace-row-details"
            | "workspace-shared-profiles" => "sessions",
            "workspace-connecting" => "working",
            "workspace-empty" => "inventory",
            "workspace-unknown" => "unknown",
            "workspace-approve" => "owner",
            _ => scene,
        };
        use festerm_config::{
            host_recipes::{HostReference, Recipe},
            AccountProvider, Configuration,
        };
        let account = DevTunnelAccount::new(
            "synthetic-github",
            AccountProvider::Github,
            42,
            "synthetic-devuser",
            SecretReference::generate(),
        )
        .unwrap();
        let mut recipe = PublicRecipe::persistent(
            "Synthetic build host",
            HostReference {
                id: "11111111-1111-4111-8111-111111111111".parse().unwrap(),
                account: AccountReference::Github { account_id: 42 },
            },
            Recipe {
                shell: Some("/bin/sh".into()),
                args: vec!["-l".into()],
                cwd: Some("/work/synthetic".into()),
            },
        )
        .unwrap();
        recipe.id =
            festerm_config::host_recipes::RecipeId::parse("22222222-2222-4222-8222-222222222222")
                .unwrap();
        recipe.logical_session = "33333333-3333-4333-8333-333333333333".parse().unwrap();
        let (configuration, _) = Configuration::empty()
            .with_account(account.clone())
            .unwrap();
        let mut app = Self::for_test_with_configuration(configuration);
        let context = egui::Context::default();
        app.state.dispatch(AppCommand::OpenProfiles, &context);
        let mut browser = Browser {
            tab: app.state.active(),
            request: egui::Id::new("gallery-host-review"),
            recipe,
            account_reference: account.credential_reference().duplicate_for_transport(),
            account,
            cancel: CancellationToken::new(),
            prerequisite: zeroize::Zeroizing::new(String::new()),
            fingerprint: String::new(),
            consent: false,
            host_approved: false,
            creation_confirmed: false,
            locator: "review-build.use".into(),
            receipt: None,
            ordinary: None,
            ordinary_selected: false,
            ordinary_lifetime: None,
            privacy_preparation: None,
            #[cfg(test)]
            ordinary_service: None,
            #[cfg(test)]
            ordinary_privacy_loss: None,
            gallery_owner: None,
            gallery_original: None,
            resolved: None,
            receiver: None,
            pending_deadline: None,
            worker: None,
            inventory: None,
            end_review: None,
            takeover_review: None,
            ending: None,
            generation: 1,
            feedback: None,
            needs_sign_in: false,
            workspace: false,
            discovered: false,
            directory_only: false,
            auto_connect: false,
            new_session: false,
            session_name: String::new(),
            profile_name: String::new(),
            unbound: false,
            resolve_after_load: false,
            profile_target: None,
            save_new_profile: false,
            pending_created_profile: None,
            profile_label: None,
        };
        if scene == "error" {
            browser.feedback = Some("Unlock the native credential store and retry explicitly. No file fallback, host enrollment or session creation occurred.".into());
        }
        if scene == "working" {
            let (_, receiver) = mpsc::channel();
            browser.receiver = Some(receiver);
        }
        if matches!(
            scene,
            "owner" | "inventory" | "unknown" | "sessions" | "create" | "temporary"
        ) {
            use festerm_tunnel_bridge::owner_auth::{OwnerBinding, PinnedHost};
            browser.gallery_owner = Some((
                OwnerBinding {
                    installation: "44444444-4444-4444-8444-444444444444".into(),
                    host: PinnedHost {
                        host: browser.recipe.host.id.clone(),
                        host_key_fingerprint: "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"
                            .into(),
                    },
                    account: "github:42".into(),
                    principal: "55555555-5555-4555-8555-555555555555".parse().unwrap(),
                },
                [
                    0xd7, 0x5a, 0x98, 0x01, 0x82, 0xb1, 0x0a, 0xb7, 0xd5, 0x4b, 0xfe, 0xd3, 0xc9,
                    0x64, 0x07, 0x3a, 0x0e, 0xe1, 0x72, 0xf3, 0xda, 0xa6, 0x23, 0x25, 0xaf, 0x02,
                    0x1a, 0x68, 0xf7, 0x07, 0x51, 0x1a,
                ],
            ));
            browser.host_approved = scene != "owner";
        }
        if matches!(
            scene,
            "inventory" | "unknown" | "sessions" | "create" | "temporary"
        ) {
            browser.inventory = Some(Inventory {
                capabilities: Default::default(),
                sessions: Vec::new(),
                profiles: Vec::new(),
                unknown: if scene == "unknown" {
                    vec![Target {
                        logical: browser.recipe.logical_session.clone(),
                        generation: "7".to_owned().try_into().unwrap(),
                    }]
                } else {
                    Vec::new()
                },
            });
            let inventory = browser.inventory.as_mut().unwrap();
            inventory.capabilities.attach = true;
            inventory.capabilities.inventory = true;
            if matches!(scene, "sessions" | "create" | "temporary") {
                inventory.sessions = serde_json::from_value(serde_json::json!([
                    {
                        "target": { "logical": "33333333-3333-4333-8333-333333333333", "generation": "7" },
                        "name": "Synthetic build", "lifetime": { "kind": "persistent" }, "attached": false
                    },
                    {
                        "target": { "logical": "66666666-6666-4666-8666-666666666666", "generation": "8" },
                        "name": "Synthetic occupied shell", "lifetime": { "kind": "persistent" }, "attached": true
                    }
                ])).expect("synthetic authorized session summaries");
            }
            if scene == "create" || scene == "temporary" {
                inventory.capabilities.create = true;
                inventory.capabilities.ensure = true;
                inventory.capabilities.creation_allowed = true;
                browser.creation_confirmed = true;
            }
            if scene == "temporary" {
                inventory.capabilities.temporary = true;
                browser.recipe.lifetime = Lifetime::Temporary {
                    reconnect_grace_seconds: 60,
                };
            }
        }
        match requested_scene {
            "retry-original" | "resolved-original" => {
                browser.gallery_original = Some((
                    format!(
                        "Original action · logical {} · attachment 77777777-7777-4777-8777-777777777777 · issued None",
                        browser.recipe.logical_session
                    ),
                    requested_scene == "resolved-original",
                ));
            }
            "always-create" => browser.recipe.behavior = ConnectionBehavior::AlwaysCreate,
            "attach-only" => {
                browser.recipe.behavior = ConnectionBehavior::AttachOnly {
                    generation: "7".to_owned().try_into().unwrap(),
                }
            }
            _ => {}
        }
        if requested_scene.starts_with("workspace-") {
            browser.workspace = true;
            browser.ordinary_selected = true;
            browser.discovered = true;
            browser.recipe.host_hint = Some(HostHint {
                locator: browser.locator.clone(),
                name: "Synthetic build host".into(),
            });
            browser.recipe.behavior = ConnectionBehavior::ChooseSession;
            browser.recipe.launch = Recipe {
                shell: None,
                args: Vec::new(),
                cwd: None,
            };
            if requested_scene.starts_with("workspace-new-shell") {
                browser.new_session = true;
                browser.session_name = "Project work".into();
                browser.save_new_profile = true;
                browser.profile_name = "Project work".into();
            }
            if matches!(
                requested_scene,
                "workspace-save-profile" | "workspace-save-failed"
            ) {
                browser.profile_target = browser
                    .inventory
                    .as_ref()
                    .and_then(|inventory| inventory.sessions.first())
                    .map(|session| session.target.clone());
                browser.profile_name = "Build shortcut".into();
            }
            match requested_scene {
                "workspace-verify" | "workspace-approve" => browser.ordinary_selected = false,
                "workspace-attention" => {
                    browser.feedback = Some(
                        concat!(
                        "The selected host could not complete the connection. ",
                        "Refresh the account directory and retry this exact host after verifying ",
                        "that the host is still available to this GitHub account.",
                    )
                        .into(),
                    );
                    browser.needs_sign_in = true;
                }
                "workspace-save-failed" => {
                    browser.feedback = Some("Profile could not be saved. Try again.".into());
                }
                "workspace-save-result" => {
                    let session = &browser.inventory.as_ref().unwrap().sessions[0];
                    let recipe = session_shortcut(
                        &browser.recipe,
                        &session.target,
                        &session.name,
                        session.lifetime,
                        "Build shortcut".into(),
                    );
                    let (configuration, _) = app
                        .state
                        .configuration()
                        .clone()
                        .with_host_recipe_command(
                            festerm_config::host_recipes::MetadataCommand::Save(recipe),
                        )
                        .unwrap();
                    app.state.replace_configuration(configuration);
                    browser.feedback = Some("Profile saved.".into());
                }
                "workspace-terminate" | "workspace-row-details" => {
                    browser
                        .inventory
                        .as_mut()
                        .unwrap()
                        .capabilities
                        .explicit_end = true;
                }
                "workspace-shared-profiles" => {
                    let inventory = browser.inventory.as_mut().unwrap();
                    inventory.capabilities.profiles = true;
                    inventory.capabilities.ensure_profile = true;
                    inventory.capabilities.creation_allowed = true;
                    let logical = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa".parse().unwrap();
                    inventory.profiles = vec![
                        festerm_host_protocol::ProfileSummary {
                            logical,
                            revision: festerm_host_protocol::Epoch::new(7).unwrap(),
                            name: "Synthetic project shell".into(),
                        },
                        festerm_host_protocol::ProfileSummary {
                            logical: inventory.sessions[0].target.logical.clone(),
                            revision: festerm_host_protocol::Epoch::new(7).unwrap(),
                            name: "Synthetic build".into(),
                        },
                    ];
                }
                _ => {}
            }
        }
        app.host_browser = Some(browser);
        app
    }
}

impl Browser {
    fn privacy_preparation_failure(&self) -> Option<PrivacyPreparationFailure> {
        self.privacy_preparation
            .as_ref()
            .filter(|diagnostic| diagnostic.generation == self.generation)
            .and_then(|diagnostic| diagnostic.failure.get().copied())
    }

    fn privacy_diagnostics(&self, ui: &mut egui::Ui) {
        if let Some(failure) = self.privacy_preparation_failure() {
            ui.collapsing("Diagnostics", |ui| {
                ui.label(failure.notice());
                ui.label("Connection admission remains closed. No session result or absence was accepted.");
                if let Some(detail) = self.privacy_preparation.as_ref()
                    .filter(|diagnostic| diagnostic.generation == self.generation)
                    .and_then(|diagnostic| diagnostic.windows_startup.get()) {
                    ui.label(detail.detail());
                    if detail.service_not_running {
                        ui.label("Remote Desktop Services (TermService) is not running. Review Windows privacy-monitor prerequisites before retrying. fesTerm does not start the service or enable Remote Desktop.");
                    }
                }
                #[cfg(windows)]
                ui.label("Windows requires an active, unlocked WTS session and a running Remote Desktop Services (TermService) service for lock and sleep monitoring. fesTerm does not start services or enable Remote Desktop. Unavailable does not identify which prerequisite failed.");
            });
        }
    }

    fn current(&self, state: &AppState, context: &egui::Context) -> bool {
        let origin_current = state.tabs().iter().any(|tab| {
            tab.id == self.tab
                && if self.workspace {
                    matches!(tab.content, TabContent::Launcher | TabContent::Profiles)
                        && crate::screens::host_workspace::request_is_current(
                            context,
                            self.tab,
                            self.request,
                        )
                } else {
                    matches!(tab.content, TabContent::Profiles)
                        && crate::screens::host_recipe_request_is_current(
                            context,
                            self.tab,
                            self.request,
                        )
                }
        });
        origin_current
            && (self.discovered
                || state.configuration().host_recipes().get(&self.recipe.id) == Some(&self.recipe))
            && state.configuration().accounts().iter().any(|account| {
                account.account_id() == self.account.account_id()
                    && account.credential_reference() == &self.account_reference
            })
    }

    fn browse_account(
        &mut self,
        account: DevTunnelAccount,
        request: egui::Id,
        context: &egui::Context,
    ) {
        if !self.workspace {
            crate::screens::report_host_recipe_outcome(
                context,
                self.tab,
                self.request,
                Err(
                    "The saved-profile connection was cancelled by account selection. Select a host in Find & Connect.",
                ),
            );
        }
        self.workspace = true;
        // Retire only this host operation. The account lifetime token is shared by
        // existing terminal tabs and must not be cancelled for a directory filter.
        self.cancel.cancel();
        if let Some((_, token)) = self.pending_deadline.take() {
            token.cancel();
        }
        self.receiver = None;
        if let Some(worker) = self.worker.take() {
            worker.cancel();
        }
        self.cancel = CancellationToken::new();
        self.request = request;
        self.generation = 0;
        self.account_reference = account.credential_reference().duplicate_for_transport();
        self.account = account;
        self.directory_only = true;
        self.auto_connect = false;
        self.resolve_after_load = false;
        self.discovered = true;
        self.ordinary = None;
        self.ordinary_lifetime = None;
        self.privacy_preparation = None;
        self.receipt = None;
        self.resolved = None;
        self.inventory = None;
        self.end_review = None;
        self.takeover_review = None;
        self.host_approved = false;
        self.consent = false;
        self.creation_confirmed = false;
        self.prerequisite.clear();
        self.fingerprint.clear();
        self.locator.clear();
        self.recipe.host_hint = None;
        self.feedback = None;
        self.needs_sign_in = false;
        self.new_session = false;
        self.session_name.clear();
        self.profile_name.clear();
        self.profile_target = None;
        self.save_new_profile = false;
        self.pending_created_profile = None;
        self.profile_label = None;
        #[cfg(test)]
        {
            self.gallery_owner = None;
        }
    }

    fn prepare_new_host_shell(&mut self) {
        self.recipe.session_name = Some(self.session_name.trim().to_owned());
        self.recipe.lifetime = Lifetime::Persistent {};
        self.recipe.launch = Recipe {
            shell: None,
            args: Vec::new(),
            cwd: None,
        };
        self.recipe.behavior = ConnectionBehavior::AlwaysCreate;
        self.creation_confirmed = true;
    }

    fn confirmed_creation_shortcut(
        &mut self,
        scope: &Scope,
        attachment: &host_client::AttachmentId,
        session: &festerm_host_protocol::SessionSummary,
    ) -> Option<PublicRecipe> {
        let (original_scope, original_attachment, name) = self.pending_created_profile.as_ref()?;
        if original_scope != scope || original_attachment != attachment {
            return None;
        }
        let name = name.clone();
        self.pending_created_profile = None;
        Some(session_shortcut(
            &self.recipe,
            &session.target,
            &session.name,
            session.lifetime,
            name,
        ))
    }

    fn busy(&self) -> bool {
        self.receiver.is_some() || self.worker.is_some()
    }

    fn context(&self) -> Result<ClientContext, String> {
        if self.directory_only {
            return Err("Select a host before connecting.".into());
        }
        if let Some(context) = &self.ordinary {
            return Ok(context.clone().into());
        }
        if self.ordinary_selected {
            return Err("Connect to this host with the selected provider account first.".into());
        }
        let receipt = self
            .receipt
            .as_ref()
            .ok_or("Load or prepare the protected receipt first.")?;
        let resolved = self
            .resolved
            .as_ref()
            .ok_or("Explicitly find authorized sessions first.")?;
        let binding = Binding::new(
            receipt.binding().host.host.clone(),
            receipt.binding().account.clone(),
            format!(
                "{}.{}/{}/{}",
                resolved.binding.tunnel_id,
                resolved.binding.cluster,
                resolved.binding.host_id,
                resolved.binding.port
            ),
        )
        .map_err(|_| "The selected endpoint binding is invalid.")?;
        ApprovedContext::from_protected_approval(
            receipt.binding().clone(),
            receipt.reference(),
            resolved.endpoint.clone(),
            resolved.binding.port,
            resolved.connect_token.clone(),
            binding,
        )
        .map(Into::into)
        .map_err(|error| error.message().to_owned())
    }

    fn scope(&self, context: &ClientContext) -> Scope {
        Scope {
            request: uuid::Uuid::new_v4()
                .to_string()
                .try_into()
                .expect("UUID operation"),
            generation: self.generation,
            binding: context.binding().clone(),
        }
    }

    fn allows_target(&self, target: &Target) -> bool {
        if self.directory_only {
            return false;
        }
        match &self.recipe.behavior {
            ConnectionBehavior::ChooseSession => true,
            ConnectionBehavior::ResumeOrCreate | ConnectionBehavior::ResumeOnly {} => {
                target.logical == self.recipe.logical_session
            }
            ConnectionBehavior::AttachOnly { generation } => {
                target.logical == self.recipe.logical_session && target.generation == *generation
            }
            ConnectionBehavior::AlwaysCreate => false,
        }
    }

    fn automatic_target(&self) -> Option<&Target> {
        if matches!(self.recipe.behavior, ConnectionBehavior::ChooseSession) {
            return None;
        }
        self.inventory
            .as_ref()?
            .sessions
            .iter()
            .find(|session| self.allows_target(&session.target))
            .map(|session| &session.target)
    }

    fn creation_mode(&self) -> Option<CreationMode> {
        match self.recipe.behavior {
            ConnectionBehavior::ResumeOrCreate => Some(CreationMode::Ensure),
            ConnectionBehavior::AlwaysCreate | ConnectionBehavior::ChooseSession => {
                Some(CreationMode::Create)
            }
            ConnectionBehavior::AttachOnly { .. } | ConnectionBehavior::ResumeOnly {} => None,
        }
    }

    fn allows_creation(&self) -> bool {
        !self.directory_only
            && self.host_approved
            && self.creation_confirmed
            && self.inventory.as_ref().is_some_and(|inventory| {
                let caps = inventory.capabilities;
                caps.attach
                    && (matches!(self.recipe.lifetime, Lifetime::Persistent {}) || caps.temporary)
                    && match self.creation_mode() {
                        Some(CreationMode::Create) => caps.create && caps.creation_allowed,
                        Some(CreationMode::Ensure) => caps.ensure,
                        None => false,
                    }
            })
    }

    fn creation_request(&self) -> Option<(CreationMode, host_client::Creation)> {
        if !self.allows_creation() {
            return None;
        }
        let mode = self.creation_mode()?;
        Some((
            mode,
            host_client::Creation {
                logical: if mode == CreationMode::Ensure {
                    self.recipe.logical_session.clone()
                } else {
                    host_client::LogicalSessionId::new()
                },
                attachment: host_client::AttachmentId::new(),
                name: Some(self.recipe.session_name().to_owned()),
                recipe: self.recipe.launch.clone(),
                lifetime: self.recipe.lifetime,
            },
        ))
    }

    fn expire_pending(&mut self, now: Instant) {
        if self
            .pending_deadline
            .as_ref()
            .is_some_and(|(deadline, _)| now >= *deadline)
        {
            let (_, cancel) = self.pending_deadline.take().expect("expired deadline");
            cancel.cancel();
            self.receiver = None;
            self.feedback = Some(if self.ordinary_selected {
                "The selected host connection timed out. A native device key may have been saved locally. Retry this host explicitly; no session absence or replay is inferred."
            } else {
                "The protected owner worker timed out. Native preparation may have completed locally; reload the same protected receipt. No host session is known to be absent."
            }.into());
        }
    }
}

impl crate::tabs::AppState {
    fn host_creation_intent(
        &mut self,
        recipe: &PublicRecipe,
        reference: &SecretReference,
        approved: &ClientContext,
        make: impl FnOnce() -> Option<(CreationMode, host_client::Creation)>,
    ) -> Result<Arc<CreationIntent>, String> {
        self.host_creation_intents
            .retain(|(_, _, intent)| !intent.is_presented());
        if let Some((original, credential, intent)) = self
            .host_creation_intents
            .iter()
            .find(|(original, _, _)| original.id == recipe.id)
        {
            if original != recipe || credential != reference {
                return Err("The original action remains unresolved under its original recipe/account credential. No replacement action was issued.".into());
            }
            return Ok(intent.clone());
        }
        if self.host_creation_intents.len() >= 16 {
            return Err("The bounded original-operation registry is full. Unresolved actions were retained; no new action was issued.".into());
        }
        let (mode, creation) = make().ok_or("Explicit creation approval is no longer current.")?;
        let intent = Arc::new(
            CreationIntent::new(approved, mode, creation)
                .map_err(|error| error.message().to_owned())?,
        );
        self.host_creation_intents.push((
            recipe.clone(),
            reference.duplicate_for_transport(),
            intent.clone(),
        ));
        Ok(intent)
    }
}

impl FesTermApp {
    pub(super) fn review_host(
        &mut self,
        tab: TabId,
        request: egui::Id,
        recipe: PublicRecipe,
        context: &egui::Context,
    ) {
        if !self.state.tabs().iter().any(|candidate| {
            candidate.id == tab && matches!(candidate.content, TabContent::Profiles)
        }) || !crate::screens::host_recipe_request_is_current(context, tab, request)
            || self.state.configuration().host_recipes().get(&recipe.id) != Some(&recipe)
        {
            return;
        }
        let AccountReference::Github { account_id } = recipe.host.account;
        let Some(account) = self
            .state
            .configuration()
            .accounts()
            .iter()
            .find(|account| account.account_id() == account_id)
            .cloned()
        else {
            crate::screens::report_host_recipe_outcome(
                context,
                tab,
                request,
                Err(
                    "This recipe's account is not signed in locally. Add or select that account explicitly in Profiles; no sign-in was started.",
                ),
            );
            return;
        };
        if let Some(previous) = self.host_browser.take() {
            crate::screens::report_host_recipe_outcome(
                context,
                previous.tab,
                previous.request,
                Err("The previous foreground host review was cancelled."),
            );
        }
        let locator = recipe
            .host_hint
            .as_ref()
            .map(|hint| hint.locator.clone())
            .unwrap_or_default();
        let resume_saved = !locator.is_empty();
        self.host_browser = Some(Browser {
            tab,
            request,
            recipe,
            account_reference: account.credential_reference().duplicate_for_transport(),
            account,
            cancel: CancellationToken::new(),
            prerequisite: zeroize::Zeroizing::new(String::new()),
            fingerprint: String::new(),
            consent: false,
            host_approved: false,
            creation_confirmed: false,
            locator,
            receipt: None,
            ordinary: None,
            ordinary_selected: true,
            ordinary_lifetime: None,
            privacy_preparation: None,
            #[cfg(test)]
            ordinary_service: None,
            #[cfg(test)]
            ordinary_privacy_loss: None,
            #[cfg(test)]
            gallery_owner: None,
            #[cfg(test)]
            gallery_original: None,
            resolved: None,
            receiver: None,
            pending_deadline: None,
            worker: None,
            inventory: None,
            end_review: None,
            takeover_review: None,
            ending: None,
            generation: 0,
            feedback: None,
            needs_sign_in: false,
            workspace: false,
            discovered: false,
            directory_only: false,
            auto_connect: resume_saved,
            new_session: false,
            session_name: String::new(),
            profile_name: String::new(),
            unbound: false,
            resolve_after_load: resume_saved,
            profile_target: None,
            save_new_profile: false,
            pending_created_profile: None,
            profile_label: None,
        });
        self.begin_ordinary_host(context);
    }

    pub(super) fn host_reauthentication_command(
        &mut self,
        request: Reauthentication,
        context: &egui::Context,
    ) -> Option<AppCommand> {
        let tab = match request.origin {
            ReauthenticationOrigin::Discovery { tab, .. }
            | ReauthenticationOrigin::Browser { tab, .. } => tab,
        };
        if self.state.active_tab().id != tab
            || !matches!(
                self.state.active_tab().content,
                TabContent::Launcher | TabContent::Profiles
            )
            || self
                .state
                .configuration()
                .account(request.account.identifier())
                != Some(&request.account)
        {
            return None;
        }
        match request.origin {
            ReauthenticationOrigin::Discovery {
                tab,
                request: generation,
            } => {
                if !crate::screens::host_workspace::reauthentication_is_current(
                    context, tab, generation, &request,
                ) {
                    return None;
                }
                crate::screens::host_workspace::clear_reauthentication(context, tab);
            }
            ReauthenticationOrigin::Browser {
                tab,
                request: generation,
                generation: operation,
            } => {
                if !self.host_browser.as_ref().is_some_and(|browser| {
                    browser.tab == tab
                        && browser.request == generation
                        && browser.generation == operation
                        && browser.account == request.account
                        && browser.current(&self.state, context)
                        && browser.needs_sign_in
                        && !browser.busy()
                }) {
                    return None;
                }
                crate::screens::host_workspace::report_outcome(
                    context,
                    tab,
                    generation,
                    "Complete sign-in, then explicitly refresh the selected host.",
                );
                crate::screens::report_host_recipe_outcome(
                    context,
                    tab,
                    generation,
                    Err("Complete sign-in, then explicitly refresh the selected host."),
                );
                self.host_browser = None;
            }
        }
        Some(AppCommand::ReauthenticateDevTunnelAccount {
            account: request.account.identifier().to_owned(),
        })
    }

    pub(super) fn dispatch_host_reauthentication(
        &mut self,
        request: Reauthentication,
        context: &egui::Context,
    ) {
        if let Some(command) = self.host_reauthentication_command(request, context) {
            self.dispatch_account_reauthentication(command, context);
        }
    }

    /// The existing central reauthentication command owns the actual sign-in.
    pub(super) fn dispatch_account_reauthentication(
        &mut self,
        command: AppCommand,
        context: &egui::Context,
    ) {
        if let AppCommand::ReauthenticateDevTunnelAccount { account } = command {
            self.reauthenticate_dev_tunnel_account(&account, context);
        }
    }

    pub(super) fn find_host_tunnels(
        &mut self,
        tab: TabId,
        request: egui::Id,
        account_key: &str,
        context: &egui::Context,
    ) {
        let Some(account) = self.state.configuration().account(account_key).cloned() else {
            return;
        };
        if !self.host_discovery_is_current(tab, request, &account, context) {
            return;
        }
        // A newer refresh for the same account supersedes older work; other
        // accounts keep running in parallel.
        self.host_discovery
            .retain(|previous| !(previous.tab == tab && previous.account == account));
        self.host_discovery_queue
            .retain(|previous| !(previous.tab == tab && previous.account == account));
        if self.host_discovery_queue.len() >= MAX_QUEUED_DISCOVERIES {
            crate::screens::host_workspace::report_discovery(
                context,
                tab,
                request,
                account_key,
                Err("Too many host refreshes are waiting. Try again.".into()),
            );
            return;
        }
        self.host_discovery_queue.push_back(QueuedDiscovery {
            tab,
            request,
            account,
        });
        self.start_queued_host_discoveries(context);
    }

    fn host_discovery_is_current(
        &self,
        tab: TabId,
        request: egui::Id,
        account: &DevTunnelAccount,
        context: &egui::Context,
    ) -> bool {
        self.state.tabs().iter().any(|candidate| {
            candidate.id == tab
                && matches!(
                    candidate.content,
                    TabContent::Launcher | TabContent::Profiles
                )
        }) && crate::screens::host_workspace::discovery_is_current(
            context,
            tab,
            request,
            account.identifier(),
        ) && self
            .state
            .configuration()
            .account(account.identifier())
            .is_some_and(|configured| configured == account)
    }

    /// Starts queued discoveries while at most [`MAX_PARALLEL_DISCOVERIES`]
    /// run and one shared connection permit stays free for interactive
    /// connects. Queued work waits for the next UI pass; it is never polled
    /// on a timer.
    fn start_queued_host_discoveries(&mut self, context: &egui::Context) {
        // A queued automatic read must wait for the user to return to this window.
        if !context.input(|input| input.focused) {
            return;
        }
        while self.host_discovery.len() < MAX_PARALLEL_DISCOVERIES {
            let Some(front) = self.host_discovery_queue.front() else {
                return;
            };
            if !self.host_discovery_is_current(front.tab, front.request, &front.account, context) {
                self.host_discovery_queue.pop_front();
                continue;
            }
            let store = match &self.secret_store {
                Ok(store) => Arc::clone(store),
                Err(error) => {
                    let next = self.host_discovery_queue.pop_front().expect("queued");
                    crate::screens::host_workspace::report_discovery(
                        context,
                        next.tab,
                        next.request,
                        next.account.identifier(),
                        Err(RequestFailure::credential_read(*error).message),
                    );
                    continue;
                }
            };
            let Some(permit) = reserve_with_headroom(&self.state.host_client_budgets) else {
                return;
            };
            let next = self.host_discovery_queue.pop_front().expect("queued");
            let cancel = CancellationToken::new();
            let work_cancel = cancel.clone();
            let work_account = next.account.clone();
            let wake = context.clone();
            let (sender, receiver) = mpsc::sync_channel(1);
            let spawned = std::thread::Builder::new().name("festerm-find-hosts".into()).spawn(move || {
            let _permit = permit;
            let result = (|| {
                let _lease = super::tunnel_workflow::account_lease(Some(&work_account))
                    .map_err(|error| error.to_string())?;
                if work_cancel.is_cancelled() { return Err("Discovery cancelled.".into()); }
                let client = identity::registered_client_id().ok_or("GitHub sign-in is unavailable.")?;
                let secret = store.get(work_account.credential_reference())
                    .map_err(RequestFailure::credential_read)?;
                if work_cancel.is_cancelled() { return Err("Discovery cancelled.".into()); }
                let identity = secret.with_bytes(|bytes| Identity::decode_private(bytes,
                    work_account.account_id(), client)).map_err(RequestFailure::from)?;
                let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()
                    .map_err(|_| "Host discovery could not start.")?;
                runtime.block_on(async {
                    let http = festerm_tunnel_client::Https::new().map_err(RequestFailure::from)?;
                    let identity = super::tunnel_account::renew(identity, &work_account, store.as_ref(),
                        client, &http, &work_cancel, &|| if work_cancel.is_cancelled() {
                            Err(festerm_tunnel_client::Error::Cancelled)
                        } else { Ok(()) }).await.map_err(RequestFailure::renewal)?;
                    tokio::select! {
                        _ = work_cancel.cancelled() => Err("Discovery cancelled.".into()),
                        result = tokio::time::timeout(Duration::from_secs(30),
                            service::list_hosts(&identity, &work_cancel)) => {
                            let mut hosts = result.map_err(|_| "Host discovery timed out. Try again.")?
                                .map_err(RequestFailure::from)?;
                            hosts.truncate(32);
                            Ok(hosts)
                        }
                    }
                })
            })();
            if !work_cancel.is_cancelled() { let _ = sender.try_send(result); wake.request_repaint(); }
        });
            if spawned.is_err() {
                crate::screens::host_workspace::report_discovery(
                    context,
                    next.tab,
                    next.request,
                    next.account.identifier(),
                    Err("Host discovery could not start.".into()),
                );
            } else {
                self.host_discovery.push(Discovery {
                    tab: next.tab,
                    request: next.request,
                    account: next.account,
                    cancel,
                    receiver,
                });
            }
        }
    }

    pub(super) fn poll_host_discovery(&mut self, context: &egui::Context) {
        let mut index = 0;
        while index < self.host_discovery.len() {
            let discovery = &self.host_discovery[index];
            if !self.host_discovery_is_current(
                discovery.tab,
                discovery.request,
                &discovery.account,
                context,
            ) {
                let discovery = self.host_discovery.remove(index);
                crate::screens::host_workspace::report_discovery(
                    context,
                    discovery.tab,
                    discovery.request,
                    discovery.account.identifier(),
                    Err(
                        "Discovery cancelled because its account or screen changed. Refresh again."
                            .into(),
                    ),
                );
                continue;
            }
            let result = match discovery.receiver.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => {
                    index += 1;
                    continue;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err(RequestFailure::from("Host discovery stopped. Try again."))
                }
            };
            let discovery = self.host_discovery.remove(index);
            crate::screens::host_workspace::report_typed_discovery(
                context,
                discovery.tab,
                discovery.request,
                &discovery.account,
                result,
            );
        }
        self.start_queued_host_discoveries(context);
    }

    pub(super) fn review_discovered_host(
        &mut self,
        tab: TabId,
        request: egui::Id,
        host: crate::screens::host_workspace::HostChoice,
        context: &egui::Context,
    ) {
        let Some(account) = self.state.configuration().account(&host.account) else {
            return;
        };
        let known = host.reference.or_else(|| {
            known_host_reference(
                context,
                self.state.configuration(),
                account.account_id(),
                &host.locator,
            )
        });
        let unbound = known.is_none();
        let reference = known.unwrap_or_else(|| HostReference {
            id: uuid::Uuid::new_v4()
                .to_string()
                .try_into()
                .expect("UUID host hint"),
            account: AccountReference::Github {
                account_id: account.account_id(),
            },
        });
        let Ok(mut recipe) = PublicRecipe::persistent(
            host.name.clone(),
            reference,
            Recipe {
                shell: None,
                args: Vec::new(),
                cwd: None,
            },
        ) else {
            crate::screens::host_workspace::report_outcome(
                context,
                tab,
                request,
                "The host metadata is invalid.",
            );
            return;
        };
        recipe.behavior = ConnectionBehavior::ChooseSession;
        recipe.host_hint = Some(HostHint {
            locator: host.locator,
            name: host.name,
        });
        self.start_workspace_host(tab, request, recipe, true, unbound, false, context);
    }

    #[allow(clippy::too_many_arguments)]
    fn start_workspace_host(
        &mut self,
        tab: TabId,
        request: egui::Id,
        recipe: PublicRecipe,
        discovered: bool,
        unbound: bool,
        auto_connect: bool,
        context: &egui::Context,
    ) {
        if recipe.validate().is_err() {
            crate::screens::host_workspace::report_outcome(
                context,
                tab,
                request,
                "The saved host or session metadata is invalid.",
            );
            return;
        }
        if !self.state.tabs().iter().any(|candidate| {
            candidate.id == tab
                && matches!(
                    candidate.content,
                    TabContent::Launcher | TabContent::Profiles
                )
        }) || !crate::screens::host_workspace::request_is_current(context, tab, request)
        {
            return;
        }
        let AccountReference::Github { account_id } = recipe.host.account;
        let Some(account) = self
            .state
            .configuration()
            .accounts()
            .iter()
            .find(|account| account.account_id() == account_id)
            .cloned()
        else {
            crate::screens::host_workspace::report_outcome(
                context,
                tab,
                request,
                "Sign in to this account in Settings.",
            );
            return;
        };
        let locator = recipe
            .host_hint
            .as_ref()
            .map(|hint| hint.locator.clone())
            .unwrap_or_default();
        let session_name = recipe.session_name().to_owned();
        self.host_browser = Some(Browser {
            tab,
            request,
            recipe,
            account_reference: account.credential_reference().duplicate_for_transport(),
            account,
            cancel: CancellationToken::new(),
            prerequisite: zeroize::Zeroizing::new(String::new()),
            fingerprint: String::new(),
            consent: false,
            host_approved: false,
            creation_confirmed: false,
            locator,
            receipt: None,
            ordinary: None,
            ordinary_selected: true,
            ordinary_lifetime: None,
            privacy_preparation: None,
            #[cfg(test)]
            ordinary_service: None,
            #[cfg(test)]
            ordinary_privacy_loss: None,
            #[cfg(test)]
            gallery_owner: None,
            #[cfg(test)]
            gallery_original: None,
            resolved: None,
            receiver: None,
            pending_deadline: None,
            worker: None,
            inventory: None,
            end_review: None,
            takeover_review: None,
            ending: None,
            generation: 0,
            feedback: None,
            needs_sign_in: false,
            workspace: true,
            discovered,
            directory_only: false,
            auto_connect,
            new_session: false,
            session_name,
            profile_name: String::new(),
            unbound,
            resolve_after_load: !unbound,
            profile_target: None,
            save_new_profile: false,
            pending_created_profile: None,
            profile_label: None,
        });
        self.begin_ordinary_host(context);
    }

    fn begin_ordinary_host(&mut self, context: &egui::Context) {
        #[cfg(not(test))]
        use host_client::ordinary::OrdinaryKeyIndex;
        let Some(browser) = self.host_browser.as_ref() else {
            return;
        };
        if browser.directory_only
            || !browser.current(&self.state, context)
            || browser.busy()
            || !context.input(|input| input.focused)
        {
            return;
        }
        #[cfg(test)]
        let ordinary_service = browser.ordinary_service.clone();
        #[cfg(test)]
        let privacy_loss = browser
            .ordinary_privacy_loss
            .clone()
            .unwrap_or_else(|| Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let account = browser.account.clone();
        let account_cancel = match self.state.ordinary_account_token(&account) {
            Ok(token) => token,
            Err(error) => {
                self.host_browser
                    .as_mut()
                    .expect("checked browser")
                    .feedback = Some(error.into());
                return;
            }
        };
        let browser = self.host_browser.as_mut().expect("checked browser");
        browser.ordinary_selected = true;
        browser.ordinary_lifetime = Some(account_cancel.clone());
        browser.privacy_preparation = None;
        browser.ordinary = None;
        browser.receipt = None;
        browser.resolved = None;
        browser.host_approved = false;
        browser.consent = false;
        browser.inventory = None;
        browser.feedback = None;
        browser.needs_sign_in = false;
        if service::locator(&browser.locator).is_err() {
            browser.feedback = Some("The selected host has no valid Dev Tunnel locator.".into());
            return;
        }
        let store = match &self.secret_store {
            Ok(store) => store.clone(),
            Err(_) => {
                browser.feedback =
                    Some("Native secure storage is unavailable. No fallback is allowed.".into());
                return;
            }
        };
        let permit = match ConnectionPermit::reserve(&self.state.host_client_budgets) {
            Ok(permit) => Arc::new(permit),
            Err(_) => {
                browser.feedback = Some(
                    "The aggregate HOST worker budget is busy. Retry the selected host.".into(),
                );
                return;
            }
        };
        let Some(generation) = browser.generation.checked_add(1) else {
            browser.feedback = Some("The foreground operation generation is exhausted.".into());
            return;
        };
        browser.generation = generation;
        let preparation = PrivacyPreparationDiagnostic {
            generation,
            failure: Arc::new(OnceLock::new()),
            windows_startup: Arc::new(OnceLock::new()),
        };
        browser.privacy_preparation = Some(preparation.clone());
        let browser_cancel = browser.cancel.clone();
        let locator = browser.locator.clone();
        #[cfg(not(test))]
        let budgets = self.state.host_client_budgets.clone();
        let cancel = browser.cancel.child_token();
        let pending_cancel = cancel.clone();
        let wake = context.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        let spawned = std::thread::Builder::new()
            .name("festerm-ordinary-host".into())
            .spawn(move || {
                let result = (|| {
                    if cancel.is_cancelled() {
                        return Err("Host connection cancelled.".into());
                    }
                    let (identity, guard) = prepare_ordinary_account(
                        &account,
                        store.as_ref(),
                        account_cancel,
                        permit,
                        preparation,
                        browser_cancel,
                        wake.clone(),
                        #[cfg(test)]
                        privacy_loss,
                    )?;
                    if cancel.is_cancelled() {
                        return Err("Host connection cancelled.".into());
                    }
                    #[cfg(test)]
                    {
                        drop(identity);
                        let service =
                            ordinary_service.ok_or("No owned ordinary test service configured.")?;
                        let runtime = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                            .map_err(|_| "Owned ordinary test worker unavailable.")?;
                        guard.check().map_err(|_| "Account credential changed.")?;
                        let result = runtime
                            .block_on(service(account.account_id(), locator, cancel.clone()))
                            .map(|value| ResultEvent::Ordinary(Box::new(value)))
                            .map_err(|error| RequestFailure::from(error.message()));
                        guard.check().map_err(|_| "Account credential changed.")?;
                        result
                    }
                    #[cfg(not(test))]
                    {
                        let index = OrdinaryKeyIndex::native()
                            .map_err(|error| RequestFailure::from(error.message()))?;
                        let runtime = tokio::runtime::Builder::new_current_thread()
                            .enable_all()
                            .build()
                            .map_err(|_| {
                                RequestFailure::from(
                                    "The selected-host client worker could not start.",
                                )
                            })?;
                        runtime
                            .block_on(host_client::ordinary::discover(
                                &identity, &locator, index, &budgets, guard, &cancel,
                            ))
                            .map(|value| ResultEvent::Ordinary(Box::new(value)))
                            .map_err(|error| RequestFailure {
                                needs_sign_in: matches!(
                                    &error,
                                    host_client::Failure::ProviderIdentityExpired
                                ),
                                message: error.message().to_owned(),
                            })
                    }
                })();
                if deliver_owner_completion(&sender, &cancel, result) {
                    wake.request_repaint();
                }
            });
        match spawned {
            Ok(_) => {
                let duration = OWNER_VAULT_BUDGET + HOST_RESOLUTION_BUDGET;
                browser.receiver = Some(receiver);
                browser.pending_deadline = Some((Instant::now() + duration, pending_cancel));
                context.request_repaint_after(duration);
            }
            Err(_) => {
                browser.feedback = Some("The bounded ordinary HOST worker could not start.".into())
            }
        }
    }

    pub(super) fn poll_host_browser(&mut self, context: &egui::Context) {
        if self
            .host_browser
            .as_ref()
            .is_some_and(|browser| !browser.current(&self.state, context))
        {
            let browser = self.host_browser.take().expect("checked browser");
            crate::screens::report_host_recipe_outcome(
                context,
                browser.tab,
                browser.request,
                Err(
                    "Host review cancelled because its editor, recipe or account credential changed. No result was installed.",
                ),
            );
            crate::screens::host_workspace::report_outcome(
                context,
                browser.tab,
                browser.request,
                "Connection cancelled: the host, profile or account changed.",
            );
            return;
        }
        let mut next_action = None;
        let mut ordinary_inventory = None;
        let mut confirmed_profile = None;
        let mut created_attachment = None;
        let Some(browser) = self.host_browser.as_mut() else {
            return;
        };
        if browser
            .ordinary_lifetime
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
        {
            if let Some((_, token)) = browser.pending_deadline.take() {
                token.cancel();
            }
            browser.receiver = None;
            if let Some(worker) = browser.worker.take() {
                worker.cancel();
            }
            browser.ordinary = None;
            browser.inventory = None;
            browser.feedback = Some(browser.privacy_preparation_failure().map(PrivacyPreparationFailure::notice).unwrap_or("Host connection cancelled because account or device privacy changed. Retry explicitly after unlocking.").into());
            return;
        }
        browser.expire_pending(Instant::now());
        let event = browser.receiver.as_ref().and_then(|receiver| match receiver.try_recv() {
            Ok(event) => Some(event),
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(if browser.ordinary_selected {
                "The bounded host connection worker closed without a result. Retry this host explicitly; no session absence is inferred."
            } else {
                "The bounded owner worker closed without a result. Its outcome is not known to be absent."
            }.into())),
            Err(mpsc::TryRecvError::Empty) => None,
        });
        if let Some(event) = event {
            browser.receiver = None;
            browser.pending_deadline = None;
            match event {
                Ok(ResultEvent::Ordinary(result)) => {
                    let (ordinary, inventory) = *result;
                    if ordinary.binding().account()
                        != format!("github:{}", browser.account.account_id())
                        || (!browser.unbound
                            && &browser.recipe.host.id != ordinary.binding().host())
                    {
                        browser.feedback = Some("The authenticated host does not match the selected account or saved profile.".into());
                    } else {
                        browser.recipe.host.id = ordinary.binding().host().clone();
                        browser.unbound = false;
                        browser.host_approved = true;
                        let scope = Scope {
                            request: festerm_host_protocol::OperationId::new(),
                            generation: browser.generation,
                            binding: ordinary.binding().clone(),
                        };
                        browser.ordinary = Some(ordinary);
                        ordinary_inventory = Some(host_client::Completion {
                            scope,
                            outcome: Outcome::Inventory(inventory),
                        });
                    }
                }
                Ok(ResultEvent::EndPrepared(review_operation, intent)) => {
                    let current = browser.end_review.as_ref().is_some_and(|review| {
                        review.generation == browser.generation
                            && review.intent.operation() == &review_operation
                            && review.intent.target() == intent.target()
                    });
                    let ending_target = intent.target().clone();
                    let result = browser.context().and_then(|approved| {
                        if !current || !intent.matches_context(&approved) {
                            return Err("Session termination was cancelled.".into());
                        }
                        let wake = context.clone();
                        let scope = browser.scope(&approved);
                        self.state.host_end_intents.retain(|old| !old.is_resolved());
                        if !self.state.host_end_intents.iter().any(|old| {
                            old.operation() == intent.operation() && old.matches_context(&approved)
                        }) {
                            if self.state.host_end_intents.len() >= 16 {
                                return Err("Finish the pending session actions first.".into());
                            }
                            self.state.host_end_intents.push(intent.clone());
                        }
                        Worker::start(
                            approved,
                            scope,
                            host_client::Operation::End(intent),
                            &self.state.host_client_budgets,
                            Arc::new(move || wake.request_repaint()),
                        )
                        .map_err(|error| error.message().to_owned())
                    });
                    browser.end_review = None;
                    match result {
                        Ok(worker) => {
                            browser.ending = Some(ending_target);
                            browser.worker = Some(worker);
                        }
                        Err(error) => browser.feedback = Some(error),
                    }
                }
                Ok(ResultEvent::Prepared(receipt)) => {
                    browser.receipt = Some(receipt);
                    browser.feedback = Some("Protected local key ready. This does not enroll or authorize it on the host. Review its public key below.".into());
                    if browser.resolve_after_load && service::locator(&browser.locator).is_ok() {
                        browser.resolve_after_load = false;
                        browser.host_approved = true;
                        next_action = Some(Action::Inventory);
                    }
                }
                Ok(ResultEvent::Resolved(pair)) => {
                    let (receipt, resolved) = *pair;
                    browser.receipt = Some(receipt);
                    browser.resolved = Some(resolved);
                    let result = browser.context().and_then(|approved| {
                        let scope = browser.scope(&approved);
                        let wake = context.clone();
                        Worker::start(
                            approved,
                            scope,
                            host_client::Operation::Inventory,
                            &self.state.host_client_budgets,
                            Arc::new(move || wake.request_repaint()),
                        )
                        .map_err(|error| error.message().to_owned())
                    });
                    match result {
                        Ok(worker) => browser.worker = Some(worker),
                        Err(error) => browser.feedback = Some(error),
                    }
                }
                Err(error) => {
                    browser.needs_sign_in = error.needs_sign_in;
                    browser.feedback = Some(error.message);
                }
            }
        }
        let completion = ordinary_inventory.or_else(|| {
            browser
                .worker
                .as_ref()
                .and_then(|worker| worker.try_receive(worker.scope()))
        });
        if let Some(completion) = completion {
            let completed_scope = completion.scope;
            // Preserve only finite failure observations after current browser,
            // account/lifetime and worker scope fences, before generic UI text.
            if let Outcome::Failed(error) = &completion.outcome {
                if let Some(detail) = browser
                    .worker
                    .as_ref()
                    .and_then(|worker| worker.end_failure_diagnostic(&completed_scope, *error))
                {
                    tracing::warn!(
                        event = "host.end_failure",
                        stage = detail.stage,
                        class = detail.class,
                        refusal = detail.refusal,
                        io_kind = detail.io_kind,
                        checkpoint = detail.checkpoint,
                        issued = detail.issued,
                        resolved = detail.resolved,
                        "Session termination could not be confirmed"
                    );
                }
            }
            browser.worker = None;
            let ending = std::mem::take(&mut browser.ending);
            match completion.outcome {
                Outcome::Inventory(inventory) => {
                    if let Some(hint) = &browser.recipe.host_hint {
                        crate::screens::host_workspace::remember_host(
                            context,
                            crate::screens::host_workspace::HostSessions {
                                reference: browser.recipe.host.clone(),
                                hint: hint.clone(),
                                sessions: inventory
                                    .sessions
                                    .iter()
                                    .map(|session| {
                                        crate::screens::host_workspace::SavedSessionChoice {
                                            target: session.target.clone(),
                                            name: session.name.clone(),
                                            lifetime: session.lifetime,
                                        }
                                    })
                                    .collect(),
                            },
                        );
                    }
                    browser.inventory = Some(inventory);
                    browser.feedback = None;
                    if browser.auto_connect {
                        browser.auto_connect = false;
                        let inventory = browser.inventory.as_ref().expect("published inventory");
                        if let Some(session) = browser.automatic_target().and_then(|target| {
                            inventory
                                .sessions
                                .iter()
                                .find(|session| &session.target == target)
                        }) {
                            if session.attached {
                                browser.feedback = Some("This session is already attached.".into());
                            } else {
                                next_action = Some(Action::Attach(session.target.clone()));
                            }
                        } else if matches!(
                            browser.recipe.behavior,
                            ConnectionBehavior::ResumeOrCreate
                        ) && browser.recipe.launch.shell.is_none()
                            && browser.recipe.launch.args.is_empty()
                            && browser.recipe.launch.cwd.is_none()
                            && matches!(browser.recipe.lifetime, Lifetime::Persistent {})
                        {
                            browser.creation_confirmed = true;
                            next_action = Some(Action::Create);
                        } else if matches!(
                            browser.recipe.behavior,
                            ConnectionBehavior::AttachOnly { .. }
                                | ConnectionBehavior::ResumeOnly {}
                        ) {
                            browser.feedback = Some(
                                if inventory.unknown.is_empty() {
                                    "Session not found."
                                } else {
                                    "Session status is unknown. Refresh to try again."
                                }
                                .into(),
                            );
                        }
                    }
                }
                Outcome::Ended { target } => {
                    if let Some(inventory) = &mut browser.inventory {
                        inventory
                            .sessions
                            .retain(|session| session.target != target);
                        inventory.unknown.retain(|unknown| unknown != &target);
                    }
                    browser.feedback = Some("Session terminated.".into());
                }
                Outcome::Failed(error) => {
                    let denied = matches!(
                        &error,
                        host_client::Failure::Control(
                            festerm_tunnel_client::host_control::Error::Refused(
                                festerm_host_protocol::Refusal::Denied
                            )
                        )
                    );
                    if let Some(target) = ending.as_ref().filter(|_| !denied) {
                        if let Some(inventory) = &mut browser.inventory {
                            inventory
                                .sessions
                                .retain(|session| &session.target != target);
                            if !inventory.unknown.contains(target) {
                                inventory.unknown.push(target.clone());
                            }
                        }
                    }
                    browser.feedback = Some(if ending.is_some() && denied {
                        "This session can’t be terminated remotely.".into()
                    } else if ending.is_some() {
                        "Couldn’t confirm termination. Check the session before trying again."
                            .into()
                    } else {
                        error.message().into()
                    })
                }
                Outcome::Created(created) => {
                    let created_session = created.session().clone();
                    if created.disposition() == host_client::EnsureDisposition::Recreated {
                        self.overlays.transient_notice = Some((
                            "Previous session ended. Started a new shell.".into(),
                            Instant::now() + Duration::from_secs(12),
                        ));
                    }
                    let result = browser.context().and_then(|approved| {
                        ApprovedAttachment::from_created(
                            approved,
                            completed_scope.clone(),
                            *created,
                        )
                        .map_err(|error| error.message().to_owned())
                    });
                    match result {
                        Ok(attachment) => {
                            if let Some((_, _, original)) =
                                self.state.host_creation_intents.iter().find(
                                    |(recipe, credential, intent)| {
                                        recipe == &browser.recipe
                                            && credential == &browser.account_reference
                                            && intent.confirmed_target().as_ref()
                                                == Some(&created_session.target)
                                    },
                                )
                            {
                                confirmed_profile = browser.confirmed_creation_shortcut(
                                    &completed_scope,
                                    &original.creation().attachment,
                                    &created_session,
                                );
                            }
                            let tab_id = browser.tab;
                            let request = browser.request;
                            crate::screens::host_workspace::set_connection_label(
                                context,
                                tab_id,
                                request,
                                if browser.discovered {
                                    browser.recipe.session_name().to_owned()
                                } else {
                                    browser.recipe.name.clone()
                                },
                            );
                            created_attachment = Some((tab_id, request, attachment));
                            self.host_browser = None;
                        }
                        Err(error) => browser.feedback = Some(error),
                    }
                }
                Outcome::ProfileEnsured {
                    session,
                    disposition,
                    attachment,
                } => {
                    if disposition == host_client::EnsureDisposition::Recreated {
                        self.overlays.transient_notice = Some((
                            "Previous session ended. Started a new shell.".into(),
                            Instant::now() + Duration::from_secs(12),
                        ));
                    }
                    let result = browser.context().and_then(|approved| {
                        ApprovedAttachment::from_profile_ensured(
                            approved,
                            completed_scope,
                            session,
                            disposition,
                            attachment,
                        )
                        .map_err(|error| error.message().to_owned())
                    });
                    match result {
                        Ok(attachment) => {
                            let tab_id = browser.tab;
                            let request = browser.request;
                            let label = browser
                                .profile_label
                                .take()
                                .unwrap_or_else(|| "Shared profile".into());
                            crate::screens::host_workspace::set_connection_label(
                                context, tab_id, request, label,
                            );
                            self.state.dispatch(
                                AppCommand::OpenApprovedHostFromProfiles {
                                    tab_id,
                                    request,
                                    attachment: Box::new(attachment),
                                },
                                context,
                            );
                            self.host_browser = None;
                        }
                        Err(error) => browser.feedback = Some(error),
                    }
                }
                _ => {
                    browser.feedback =
                        Some("Unexpected inventory completion; no session was attached.".into())
                }
            }
        }
        if let Some(recipe) = confirmed_profile {
            let id = recipe.id.clone();
            self.apply_host_recipe_command(festerm_config::host_recipes::MetadataCommand::Save(
                recipe,
            ));
            if self.state.configuration().host_recipes().get(&id).is_none() {
                self.overlays.transient_notice = Some(("Connected. The local profile could not be saved; save this session from Find & Connect.".into(), Instant::now() + Duration::from_secs(12)));
            }
        }
        if let Some((tab_id, request, attachment)) = created_attachment {
            self.state.dispatch(
                AppCommand::OpenApprovedHostFromProfiles {
                    tab_id,
                    request,
                    attachment: Box::new(attachment),
                },
                context,
            );
        }
        if let Some(action) = next_action {
            self.apply_host_review_action(action, context);
        }
    }

    fn workspace_host_is_inline(&self, context: &egui::Context) -> bool {
        self.host_browser.as_ref().is_some_and(|browser| {
            browser.workspace
                && !crate::screens::host_workspace::profile_request_is_current(
                    context,
                    browser.tab,
                    browser.request,
                )
        })
    }

    pub(super) fn show_inline_host_browser(&mut self, ui: &mut egui::Ui, escape: bool) -> bool {
        let context = ui.ctx().clone();
        if !self.workspace_host_is_inline(&context)
            || self.host_browser.as_ref().is_none_or(|browser| {
                browser.tab != self.state.active() || !browser.current(&self.state, &context)
            })
        {
            return false;
        }
        let shortcuts = self.shortcut_context(&context, false);
        let owns_escape = ui.is_enabled()
            && !self.pane_controls.blocks_input()
            && !shortcuts.blocked
            && !shortcuts.palette_open;
        let escape = owns_escape
            && (escape
                || context.input_mut(|input| {
                    input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                }));
        self.show_workspace_host_surface(&context, Some(ui), escape);
        true
    }

    pub(super) fn show_host_browser(&mut self, context: &egui::Context, escape: bool) {
        use festerm_ui_egui::controls::{action_button, action_button_enabled, ActionButtonRole};
        // Workspace selection is rendered once in its owning tab, not over it.
        if self.workspace_host_is_inline(context) {
            return;
        }

        if self
            .host_browser
            .as_ref()
            .is_some_and(|browser| browser.workspace || browser.recipe.host_hint.is_some())
        {
            self.show_workspace_host(context, escape);
            return;
        }
        let Some(browser) = self.host_browser.as_mut() else {
            return;
        };
        let mut dismiss =
            escape && browser.end_review.is_none() && browser.takeover_review.is_none();
        let mut action = None;
        egui::Modal::new(egui::Id::new("foreground_host_review")).show(context, |ui| {
            super::confirmations::prepare_confirmation(ui, context, 620.0);
            ui.heading("Review selected HOST");
            super::confirmations::confirmation_body(ui, |ui| {
                ui.label(format!("Host: {}", browser.recipe.host.id));
                ui.label(format!("Account: github:{} · {}", browser.account.account_id(), browser.account.login()));
                if browser.ordinary_selected {
                    ui.label("Connecting only to this host with the selected provider account.");
                } else {
                    ui.label("Advanced enrolled-owner connection. Public recipe metadata grants no authority.");
                }
                if let Some(message) = &browser.feedback { ui.label(message); }
                browser.privacy_diagnostics(ui);
                if browser.needs_sign_in && !browser.busy() && action_button(ui, ActionButtonRole::Secondary, "Sign in again").clicked() { action = Some(Action::Reauthenticate); }
                if browser.busy() { ui.spinner(); ui.label("Working on the selected host only…"); }
                ui.add_enabled_ui(!browser.busy(), |ui| {
                    if !browser.ordinary_selected {
                    let owner = browser.receipt.as_ref().map(|receipt| (receipt.binding(), receipt.public_key()));
                    #[cfg(test)]
                    let owner = owner.or_else(|| browser.gallery_owner.as_ref().map(|(binding, public)| (binding, *public)));
                    if let Some((binding, public)) = owner {
                        ui.separator();
                        ui.label(format!("Approved installation: {}", binding.installation));
                        ui.label(format!("Approved principal: {}", binding.principal));
                        ui.label(format!("Pinned host key: {}", binding.host.host_key_fingerprint));
                        let public_key: String = public.iter().map(|byte| format!("{byte:02x}")).collect();
                        let fingerprint = festerm_tunnel_bridge::owner_auth::owner_key_fingerprint(&public);
                        ui.label("Client owner PUBLIC key (not a private key or service token):");
                        ui.monospace(&public_key);
                        if let Ok(fingerprint) = fingerprint {
                            ui.monospace(&fingerprint);
                            if action_button(ui, ActionButtonRole::Secondary, "Copy owner fingerprint").clicked() { ui.ctx().copy_text(fingerprint); }
                        }
                        if action_button(ui, ActionButtonRole::Secondary, "Copy owner public key").clicked() { ui.ctx().copy_text(public_key); }
                        ui.label("On this exact host, run festerm-host approve-owner with this public key and its owner fingerprint. Choose each permission explicitly; nothing here grants host access.");
                        if ui.checkbox(&mut browser.host_approved, "I reviewed this full binding and completed the separate host-local owner approval").changed()
                            && !browser.host_approved
                        {
                            browser.inventory = None;
                            browser.resolved = None;
                            browser.creation_confirmed = false;
                        }
                        ui.label("Selected host's Dev Tunnel locator (id.cluster):");
                        if ui.add(egui::TextEdit::singleline(&mut browser.locator).char_limit(201)).changed() {
                            browser.inventory = None;
                            browser.resolved = None;
                            browser.creation_confirmed = false;
                        }
                        if action_button_enabled(ui, browser.host_approved && service::locator(&browser.locator).is_ok(), ActionButtonRole::Accent, "Find authorized sessions on this host").clicked() {
                            action = Some(Action::Inventory);
                        }
                    } else {
                        if action_button(ui, ActionButtonRole::Secondary, "Load existing protected owner receipt").clicked() { action = Some(Action::Load); }
                        ui.separator();
                        ui.label("First connection: paste ONLY the full binding object from this host's owner_approval_prerequisite. Do not paste credentials or a secret reference.");
                        ui.add(egui::TextEdit::multiline(&mut *browser.prerequisite).char_limit(4096).desired_rows(5));
                        ui.label("Independently verify and enter the SHA256 host-key fingerprint from the host:");
                        ui.add(egui::TextEdit::singleline(&mut browser.fingerprint).min_size(egui::vec2(0.0, 24.0)).char_limit(128));
                        ui.checkbox(&mut browser.consent, "I verified the installation, host, account, principal and host-key fingerprint on the selected host");
                        if action_button_enabled(ui, browser.consent && !browser.fingerprint.is_empty(), ActionButtonRole::Accent, "Trust this exact binding and prepare native owner key").clicked() {
                            action = Some(Action::Prepare);
                        }
                    }
                    } else if browser.inventory.is_none() {
                        if action_button(ui, ActionButtonRole::Accent, "Retry host connection").clicked() { action = Some(Action::Ordinary); }
                        if action_button(ui, ActionButtonRole::Secondary, "Advanced owner connection…").clicked() { action = Some(Action::AdvancedOwner); }
                    }
                    if let Some(inventory) = &browser.inventory {
                        ui.separator();
                        ui.label("Authorized host inventory");
                        if !inventory.unknown.is_empty() {
                            ui.label(format!("{} target(s) remain unknown. Unknown never means absent.", inventory.unknown.len()));
                        }
                        if inventory.sessions.is_empty() {
                            ui.label("No authorized sessions returned. This is not permission or authority to create a shell.");
                        }
                        ui.label(format!("Host permissions: create {} · ensure {} · creation grant {} · temporary {}",
                            inventory.capabilities.create, inventory.capabilities.ensure,
                            inventory.capabilities.creation_allowed, inventory.capabilities.temporary));
                        ui.label(match browser.recipe.behavior {
                            ConnectionBehavior::ChooseSession => "Recipe: choose an existing session, or explicitly create a fresh logical session.",
                            ConnectionBehavior::ResumeOrCreate => "Recipe: explicit ensure lets the host resume this logical session or authorize creation under its journal. Client inventory is never absence authority.",
                            ConnectionBehavior::ResumeOnly {} => "Recipe: resume only this logical session. Never create a replacement.",
                            ConnectionBehavior::AlwaysCreate => "Recipe: explicitly create one fresh logical session. An uncertain reply retains this same action, never another shell.",
                            ConnectionBehavior::AttachOnly { .. } => "Recipe: attach only to its exact logical session and generation.",
                        });
                        if browser.creation_mode().is_some() {
                            ui.monospace(format!("shell {:?}\nargv {:?}\ncwd {:?}\nlifetime {:?}",
                                browser.recipe.launch.shell, browser.recipe.launch.args,
                                browser.recipe.launch.cwd, browser.recipe.lifetime));
                            ui.checkbox(&mut browser.creation_confirmed,
                                "I approve executing these exact launch options and lifetime if the host authorizes creation");
                            let original = self.state.host_creation_intents.iter()
                                .find(|(recipe, _, _)| recipe.id == browser.recipe.id)
                                .map(|(_, _, intent)| (
                                    format!("Original action · logical {} · attachment {} · issued {:?}",
                                        intent.creation().logical, intent.creation().attachment, intent.issued_operation()),
                                    intent.is_resolved() && !intent.is_presented(),
                                ));
                            #[cfg(test)]
                            let original = original.or_else(|| browser.gallery_original.clone());
                            if let Some((text, resolved_without_presentation)) = original {
                                ui.monospace(text);
                                if resolved_without_presentation {
                                    ui.label("The host confirmed this action, but it was not admitted for presentation. Retry retains this same action and cannot create a replacement.");
                                }
                            }
                            if action_button_enabled(ui, browser.allows_creation(), ActionButtonRole::Accent, "Execute / retry the original create or ensure action").clicked() {
                                action = Some(Action::Create);
                            }
                            ui.label("A failed/unknown action is retained in this app process, even after this review closes. Retry reuses its original logical ID, attachment and issued operation. Process restart is not durable reconciliation.");
                            if !inventory.capabilities.creation_allowed {
                                ui.label("Creation permission is not granted. Ensure may only resume an authorized existing session; absence must be refused by the host.");
                            }
                        }
                        for session in &inventory.sessions {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(format!("{} · logical {} · generation {} · {}", session.name, session.target.logical,
                                    session.target.generation.get(), if session.attached { "already attached / busy" } else { "available" }));
                                ui.label(match session.lifetime {
                                    Lifetime::Persistent {} => "Persistent: disconnect keeps the shell running.",
                                    Lifetime::Temporary { .. } => "Temporary: intentional disconnect ends this shell; transport loss has a 60-second grace.",
                                });
                                if action_button_enabled(ui, browser.host_approved && inventory.capabilities.attach && !session.attached && browser.allows_target(&session.target), ActionButtonRole::Accent, "Connect").clicked() {
                                    action = Some(Action::Attach(session.target.clone()));
                                }
                                if session.attached && action_button_enabled(ui, browser.host_approved && inventory.capabilities.attach && browser.allows_target(&session.target), ActionButtonRole::Secondary, "Take over…").clicked() {
                                    action = Some(Action::ReviewTakeover(session.target.clone()));
                                }
                            });
                        }
                        if inventory.capabilities.profiles {
                            ui.separator();
                            ui.strong("Shared profiles");
                            if inventory.profiles.is_empty() {
                                ui.label("No profiles are enabled for this host.");
                            }
                            for profile in &inventory.profiles {
                                if inventory.sessions.iter().any(|session| session.target.logical == profile.logical) {
                                    continue;
                                }
                                let unknown = inventory.unknown.iter().any(|target| target.logical == profile.logical);
                                ui.push_id(profile.logical.as_str(), |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(&profile.name);
                                        ui.small(if unknown { "Unknown" } else { "Not started" });
                                        if action_button_enabled(
                                            ui,
                                            !unknown && inventory.capabilities.ensure_profile
                                                && inventory.capabilities.attach
                                                && inventory.capabilities.creation_allowed,
                                            ActionButtonRole::Accent,
                                            "Start & Connect",
                                        )
                                        .clicked()
                                        {
                                            action = Some(Action::EnsureProfile {
                                                logical: profile.logical.clone(),
                                                revision: profile.revision,
                                                name: profile.name.clone(),
                                            });
                                        }
                                    });
                                });
                            }
                        }
                    }
                });
            });
            if action_button(ui, ActionButtonRole::Secondary, "Cancel").clicked() { dismiss = true; }
        });
        if dismiss {
            let browser = self.host_browser.take().expect("visible browser");
            crate::screens::report_host_recipe_outcome(
                context,
                browser.tab,
                browser.request,
                Err(if browser.ordinary_selected {
                    "Host connection cancelled. A native device key may have been saved locally. Reopen this host explicitly; no input or creation action is replayed."
                } else {
                    "Foreground host review cancelled. Local key preparation may have completed; reload the same protected receipt. No host enrollment or input replay was performed."
                }),
            );
            return;
        }
        action = self.show_host_termination_review(context).or(action);
        if let Some(action) = action {
            self.apply_host_review_action(action, context);
        }
    }

    fn show_host_termination_review(&mut self, context: &egui::Context) -> Option<Action> {
        let mut action = None;
        let busy = self.host_browser.as_ref().is_some_and(Browser::busy);
        if let Some(review) = self
            .host_browser
            .as_mut()
            .and_then(|browser| browser.takeover_review.as_mut())
        {
            action = show_session_action_review(
                context,
                egui::Id::new((
                    "take_over_remote_session",
                    review.reviewed.scope().request.to_string(),
                )),
                SessionReviewKind::Takeover,
                &review.name,
                &review.host_name,
                busy,
                &mut review.cancel_focused,
            );
        }
        if let Some(review) = self
            .host_browser
            .as_mut()
            .and_then(|browser| browser.end_review.as_mut())
        {
            action = show_session_action_review(
                context,
                egui::Id::new((
                    "terminate_remote_session",
                    review.intent.operation().to_string(),
                )),
                SessionReviewKind::Terminate,
                &review.name,
                &review.host_name,
                busy,
                &mut review.cancel_focused,
            )
            .or(action);
        }
        action
    }

    #[cfg(test)]
    pub(super) fn show_gallery_host_in_ui(&mut self, ui: &mut egui::Ui) {
        // Offline gallery DTOs deliberately have no live foreground request.
        // Render their real surface without inventing an execution witness.
        if self
            .host_browser
            .as_ref()
            .is_some_and(|browser| browser.workspace)
        {
            let context = ui.ctx().clone();
            self.show_workspace_host_surface(&context, Some(ui), false);
        } else {
            self.show_host_browser(ui.ctx(), false);
        }
    }

    #[cfg(test)]
    pub(crate) fn show_gallery_session_review(
        context: &egui::Context,
        scene: &str,
        cancel_focused: &mut bool,
    ) {
        let (kind, name) = match scene {
            "workspace-takeover" => (SessionReviewKind::Takeover, "Synthetic occupied shell"),
            "workspace-terminate" => (SessionReviewKind::Terminate, "Synthetic build"),
            _ => return,
        };
        // Only render the confirmation; no reviewed takeover or end intent is created.
        let _ = show_session_action_review(
            context,
            egui::Id::new(("gallery", scene)),
            kind,
            name,
            "Synthetic build host",
            false,
            cancel_focused,
        );
    }

    fn show_workspace_host(&mut self, context: &egui::Context, escape: bool) {
        self.show_workspace_host_surface(context, None, escape);
    }

    fn show_workspace_host_surface(
        &mut self,
        context: &egui::Context,
        inline_ui: Option<&mut egui::Ui>,
        escape: bool,
    ) {
        let inline = inline_ui.is_some();
        use festerm_ui_egui::controls::{action_button, action_button_enabled, ActionButtonRole};
        let selection_mode = self.host_browser.as_ref().is_some_and(|browser| {
            crate::screens::host_workspace::profile_request_is_current(
                context,
                browser.tab,
                browser.request,
            )
        });
        let configuration = self.state.configuration().clone();
        let mut sidebar_command = None;
        let Some(browser) = self.host_browser.as_mut() else {
            return;
        };
        let mut dismiss =
            escape && browser.end_review.is_none() && browser.takeover_review.is_none();
        let mut action = None;
        let mut save = None;
        let mut cancel_profile = false;
        let mut open_profiles = false;
        let mut quick_create = false;
        let mut selection: Option<Option<Target>> = None;
        let source_tab = browser.tab;
        let mut render = |ui: &mut egui::Ui| {
            ui.spacing_mut().interact_size.y = ui.spacing().interact_size.y.max(24.0);
            if !inline {
                super::confirmations::prepare_confirmation(
                    ui,
                    context,
                    if selection_mode { 520.0 } else { 920.0 },
                );
            }
            ui.spacing_mut().item_spacing = egui::vec2(12.0, 10.0);
            if inline {
                ui.label(
                    egui::RichText::new("Find & Connect")
                        .size(24.0)
                        .color(festerm_ui_egui::theme::TEXT_PRIMARY),
                );
            } else {
                ui.heading("Find & Connect");
            }
            ui.add_space(8.0);
            let compact = ui.available_width() < 760.0;
            ui.scope_builder(egui::UiBuilder::new().layout(if compact { egui::Layout::top_down(egui::Align::Min) } else { egui::Layout::left_to_right(egui::Align::Min) }), |ui| {
            if !selection_mode {
                ui.vertical(|ui| {
                    ui.set_width(if compact { ui.available_width() } else { 180.0 });
                    sidebar_command = crate::screens::host_workspace::show_browser_sidebar(ui, browser.tab, &configuration, browser.account.identifier(), &browser.locator, browser.recipe.host_hint.as_ref().map(|hint| hint.name.as_str()).unwrap_or(&browser.recipe.name));
                });
                if compact { ui.separator(); } else { ui.add_space(16.0); }
            }
            ui.vertical(|ui| {
            ui.set_max_width(ui.available_width());
            if browser.directory_only {
                ui.heading("Choose a host");
                ui.label("Select a host on the left. Use Refresh hosts to load this account’s shared hosts.");
            } else {
            ui.heading(browser.recipe.host_hint.as_ref().map(|hint| hint.name.as_str())
                .unwrap_or(&browser.recipe.name));
            ui.small(format!("@{}", browser.account.login()));
            let mut body = |ui: &mut egui::Ui| {
                if browser.busy() {
                    ui.horizontal(|ui| { ui.spinner(); ui.label("Connecting…"); });
                }
                if browser.needs_sign_in && !browser.busy() && action_button(ui, ActionButtonRole::Secondary, "Sign in again").clicked() { action = Some(Action::Reauthenticate); }
                if let Some(message) = &browser.feedback {
                    ui.label(
                        if message.len() > 140 { "The connection needs attention." } else { message });
                    if message.len() > 140 { ui.collapsing("Details", |ui| { ui.add(egui::Label::new(message).wrap()); }); }
                }
                browser.privacy_diagnostics(ui);
                let public_owner_key = browser.receipt.as_ref().map(|receipt| receipt.public_key());
                #[cfg(test)]
                let public_owner_key =
                    public_owner_key.or_else(|| browser.gallery_owner.as_ref().map(|(_, key)| *key));
                ui.add_enabled_ui(!browser.busy(), |ui| {
                    if browser.ordinary_selected && browser.inventory.is_none() {
                        if !browser.busy() && action_button(ui, ActionButtonRole::Accent, "Retry host connection").clicked() {
                            action = Some(Action::Ordinary);
                        }
                        if action_button(ui, ActionButtonRole::Secondary, "Advanced owner connection…").clicked() {
                            action = Some(Action::AdvancedOwner);
                        }
                    } else if !browser.ordinary_selected && public_owner_key.is_none() {
                        ui.label("Verify this host");
                        ui.label("Host details");
                        ui.add(egui::TextEdit::multiline(&mut *browser.prerequisite)
                            .char_limit(4096).desired_rows(3));
                        ui.label("Host fingerprint");
                        ui.add(egui::TextEdit::singleline(&mut browser.fingerprint).char_limit(128));
                        ui.checkbox(&mut browser.consent, "I independently verified this host and account");
                        ui.collapsing("Where to find these details", |ui| {
                            ui.label("On the host, open Settings > Dev Tunnels > Remote access > Advanced · manually pair an owner device. Copy its host details and fingerprint. Never paste a private key or token.");
                        });
                        if action_button_enabled(ui, browser.consent && !browser.fingerprint.is_empty(),
                            ActionButtonRole::Accent, "Prepare client key").clicked() {
                            action = Some(Action::Prepare);
                        }
                        if !browser.unbound && action_button(ui, ActionButtonRole::Secondary,
                            "Retry saved approval").clicked() {
                            browser.resolve_after_load = true;
                            action = Some(Action::Load);
                        }
                    } else if !browser.ordinary_selected && browser.inventory.is_none() {
                        if browser.host_approved
                            && action_button(ui, ActionButtonRole::Secondary, "Review owner approval…").clicked() {
                            browser.host_approved = false;
                            browser.resolved = None;
                        }
                        if !browser.host_approved {
                            ui.label("Approve this client on the host");
                            if let Some(key) = public_owner_key {
                                let public_key: String = key.iter()
                                    .map(|byte| format!("{byte:02x}")).collect();
                                if action_button(ui, ActionButtonRole::Secondary, "Copy public key").clicked() {
                                    context.copy_text(public_key.clone());
                                }
                                if let Ok(fingerprint) = festerm_tunnel_bridge::owner_auth::owner_key_fingerprint(&key) {
                                    if action_button(ui, ActionButtonRole::Secondary, "Copy owner fingerprint").clicked() {
                                        context.copy_text(fingerprint.clone());
                                    }
                                    ui.collapsing("Approval details", |ui| {
                                        ui.monospace(public_key);
                                        ui.monospace(fingerprint);
                                        ui.label("On the host, open Settings > Dev Tunnels > Remote access > Approve a client. Paste this public key and fingerprint, then confirm the selected permissions.");
                                    });
                                }
                            }
                            ui.checkbox(&mut browser.host_approved, "I completed host-side owner approval");
                        }
                        if browser.locator.is_empty() {
                            ui.label("Tunnel name or id");
                            ui.add(egui::TextEdit::singleline(&mut browser.locator).min_size(egui::vec2(0.0, 24.0)).char_limit(201));
                        }
                        if action_button_enabled(ui, browser.host_approved
                            && service::locator(&browser.locator).is_ok(), ActionButtonRole::Accent,
                            "Show sessions").clicked() {
                            action = Some(Action::Inventory);
                        }
                    } else if let Some(inventory) = browser.inventory.clone() {
                        if selection_mode && action_button(ui, ActionButtonRole::Accent, "Use this host").clicked() {
                            selection = Some(None);
                        }
                        if !browser.new_session && browser.profile_target.is_none() {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong("Running sessions");
                            if action_button(ui, ActionButtonRole::Secondary, "Refresh sessions").clicked() {
                                action = Some(Action::Inventory);
                            }
                        });
                        ui.add_space(12.0);
                        if inventory.sessions.is_empty() && inventory.unknown.is_empty() { ui.label("No running sessions shared by this host."); }
                        if !inventory.unknown.is_empty() { ui.label("Some session states are unknown. Refresh sessions before starting another shell."); }
                        let stacked = ui.available_width() < 600.0;
                        egui::Grid::new("host_sessions_table").num_columns(if stacked { 1 } else { 3 }).spacing(egui::vec2(18.0, 14.0)).striped(!stacked).show(ui, |ui| {
                            if !stacked { ui.small("Session"); ui.small("State"); ui.small("Action"); ui.end_row(); }
                            for session in &inventory.sessions {
                                    ui.vertical(|ui| { ui.set_width(if stacked { ui.available_width() } else { 180.0 }); ui.add(egui::Label::new(&session.name).wrap()); ui.small(match session.lifetime { Lifetime::Persistent {} => "Persistent session", Lifetime::Temporary { .. } => "Temporary session" }); });
                                    if stacked { ui.end_row(); }
                                    ui.small(if session.attached { "Attached" } else { "Running" });
                                    if stacked { ui.end_row(); }
                                    ui.vertical(|ui| {
                                    if selection_mode {
                                        if action_button(ui, ActionButtonRole::Accent, "Select session").clicked() { selection = Some(Some(session.target.clone())); }
                                    } else if action_button_enabled(ui, !session.attached && inventory.capabilities.attach && browser.allows_target(&session.target), ActionButtonRole::Accent, "Connect").clicked() {
                                        action = Some(Action::Attach(session.target.clone()));
                                    }
                                    if !selection_mode && session.attached && action_button_enabled(ui, inventory.capabilities.attach && browser.allows_target(&session.target), ActionButtonRole::Secondary, "Take over…").clicked() {
                                        action = Some(Action::ReviewTakeover(session.target.clone()));
                                    }
                                    if !selection_mode { egui::CollapsingHeader::new("Details")
                                        .id_salt(("host-session-details", browser.account.account_id(), browser.recipe.host.id.as_str(), session.target.logical.as_str(), session.target.generation.get()))
                                        .show(ui, |ui| {
                                        ui.small(format!("Logical {} · generation {}", session.target.logical, session.target.generation.get()));
                                    if let Some(saved) = saved_session_profile(self.state.configuration().host_recipes(), &browser.recipe.host, &session.target) {
                                        ui.vertical(|ui| { ui.small(format!("Saved locally · {}", saved.name)); if ui.link("Edit in Profiles").clicked() { open_profiles = true; } });
                                    } else if action_button(ui, ActionButtonRole::Secondary, "Save as profile…").clicked() {
                                        browser.profile_target = Some(session.target.clone());
                                        browser.profile_name = session.name.clone();
                                    }
                                    if inventory.capabilities.explicit_end
                                        && !inventory.unknown.iter().any(|unknown| unknown.logical == session.target.logical)
                                        && action_button(ui, ActionButtonRole::DangerOutline, "Terminate…").clicked() {
                                        action = Some(Action::ReviewEnd(session.target.clone()));
                                    }
                                    }); }
                                    });
                                    ui.end_row();
                            }
                            if inventory.capabilities.profiles {
                                for profile in &inventory.profiles {
                                    // A catalog advertisement and its running logical session are one row.
                                    // Names never identify a remote session, and Unknown never means absent.
                                    if inventory.sessions.iter().any(|session| session.target.logical == profile.logical) { continue; }
                                    let unknown = inventory.unknown.iter().any(|target| target.logical == profile.logical);
                                        ui.vertical(|ui| { ui.set_width(if stacked { ui.available_width() } else { 180.0 }); ui.add(egui::Label::new(&profile.name).wrap()); ui.small("Shared shell"); });
                                        if stacked { ui.end_row(); }
                                        ui.small(if unknown { "Unknown" } else { "Not started" });
                                        if stacked { ui.end_row(); }
                                        if !selection_mode && action_button_enabled(ui, !unknown && inventory.capabilities.ensure_profile && inventory.capabilities.attach && inventory.capabilities.creation_allowed, ActionButtonRole::Accent, "Start & Connect").clicked() {
                                            action = Some(Action::EnsureProfile { logical: profile.logical.clone(), revision: profile.revision, name: profile.name.clone() });
                                        } else if selection_mode { ui.label("—"); }
                                        ui.end_row();
                                }
                            }
                        });
                        ui.add_space(12.0);
                        if !selection_mode && browser.discovered && inventory.capabilities.create && inventory.capabilities.creation_allowed && inventory.capabilities.attach && action_button(ui, ActionButtonRole::Secondary, "New host shell").clicked() {
                            browser.new_session = true;
                            browser.session_name.clear();
                            browser.profile_name.clear();
                            browser.save_new_profile = false;
                        }
                        if !inventory.capabilities.creation_allowed { ui.small("New shell creation is disabled by this host."); }
                        }
                        if let Some(target) = &browser.profile_target {
                            ui.separator();
                            ui.label("Profile name");
                            ui.add(egui::TextEdit::singleline(&mut browser.profile_name).min_size(egui::vec2(0.0, 24.0)).char_limit(200));
                            ui.small("Adds a shortcut for this exact session in this device’s Profiles.");
                            ui.horizontal(|ui| {
                                if action_button(ui, ActionButtonRole::Secondary, "Cancel profile").clicked() {
                                    cancel_profile = true;
                                }
                                if action_button_enabled(ui, !browser.profile_name.trim().is_empty(),
                                    ActionButtonRole::Accent, "Save profile").clicked() {
                                    save = Some(target.clone());
                                }
                            });
                        }
                        let caps = inventory.capabilities;
                        if !selection_mode && browser.discovered && caps.create && caps.creation_allowed && caps.attach {
                            if browser.new_session {
                                ui.separator();
                                ui.heading("New host shell");
                                ui.label("Session name");
                                ui.add(egui::TextEdit::singleline(&mut browser.session_name).min_size(egui::vec2(0.0, 24.0)).char_limit(128));
                                ui.small("Persistent session · Host default shell");
                                ui.checkbox(&mut browser.save_new_profile, "Save as a local profile");
                                if browser.save_new_profile {
                                    ui.label("Profile name");
                                    ui.add(egui::TextEdit::singleline(&mut browser.profile_name).char_limit(200));
                                }
                                ui.horizontal(|ui| {
                                    if action_button(ui, ActionButtonRole::Secondary, "Cancel").clicked() {
                                        browser.new_session = false;
                                    }
                                    if action_button_enabled(ui, valid_session_name(&browser.session_name) && (!browser.save_new_profile || !browser.profile_name.trim().is_empty()),
                                        ActionButtonRole::Accent, "Create & Connect").clicked() {
                                        browser.prepare_new_host_shell();
                                        quick_create = true;
                                        action = Some(Action::Create);
                                    }
                                });
                            }
                        } else if !selection_mode && !browser.discovered && browser.creation_mode().is_some() {
                            ui.separator();
                            ui.label(format!("Session: {}", browser.recipe.session_name()));
                            let custom_launch = browser.recipe.launch.shell.is_some()
                                || !browser.recipe.launch.args.is_empty()
                                || browser.recipe.launch.cwd.is_some()
                                || !matches!(browser.recipe.lifetime, Lifetime::Persistent {});
                            if custom_launch {
                                ui.monospace(format!("shell {:?}\narguments {:?}\ndirectory {:?}\nlifetime {:?}",
                                    browser.recipe.launch.shell, browser.recipe.launch.args,
                                    browser.recipe.launch.cwd, browser.recipe.lifetime));
                                ui.checkbox(&mut browser.creation_confirmed, "I reviewed this launch and session policy");
                            }
                            let supported = match browser.creation_mode() {
                                Some(CreationMode::Ensure) => caps.ensure,
                                Some(CreationMode::Create) => caps.create && caps.creation_allowed,
                                None => false,
                            } && caps.attach && (matches!(browser.recipe.lifetime, Lifetime::Persistent {}) || caps.temporary);
                            if action_button_enabled(ui, supported && (!custom_launch || browser.creation_confirmed),
                                ActionButtonRole::Accent, "Connect / retry original action").clicked() {
                                browser.creation_confirmed = true;
                                action = Some(Action::Create);
                            }
                            if !caps.creation_allowed { ui.small("Creation is off. Existing authorized sessions can still resume."); }
                        }
                    }
                });
            };
            if inline { body(ui); } else { super::confirmations::confirmation_body(ui, body); }
            }
            });
            });
            ui.add_space(12.0);
            if !browser.new_session
                && browser.profile_target.is_none()
                && action_button(ui, ActionButtonRole::Secondary, "Done").clicked()
            {
                dismiss = true;
            }
        };
        if let Some(ui) = inline_ui {
            crate::screens::show_bounded_content_scroll(
                ui,
                (source_tab, "selected_host_workspace"),
                |ui| {
                    ui.vertical(|ui| {
                        ui.add_space(24.0);
                        ui.horizontal(|ui| {
                            ui.add_space(34.0);
                            ui.vertical(&mut render);
                        });
                    });
                },
            );
        } else {
            egui::Modal::new(egui::Id::new("foreground_host_review")).show(context, render);
        }
        if open_profiles {
            self.host_browser = None;
            self.state.dispatch(AppCommand::OpenProfiles, context);
            return;
        }
        if let Some(navigation) = sidebar_command {
            use crate::screens::host_workspace::BrowserNavigation;
            let command = match navigation {
                BrowserNavigation::AccountChanged { account, request } => {
                    let browser = self.host_browser.as_ref().expect("visible browser");
                    if self.state.configuration().account(account.identifier()) != Some(&account)
                        || !crate::screens::host_workspace::request_is_current(
                            context,
                            browser.tab,
                            request,
                        )
                        || !self.state.tabs().iter().any(|tab| {
                            tab.id == browser.tab
                                && matches!(
                                    tab.content,
                                    TabContent::Launcher | TabContent::Profiles
                                )
                        })
                    {
                        return;
                    }
                    self.host_browser
                        .as_mut()
                        .expect("visible browser")
                        .browse_account(account, request, context);
                    return;
                }
                BrowserNavigation::Command(command) => *command,
            };
            match command {
                AppCommand::FindDevTunnelHosts {
                    tab_id,
                    request,
                    account,
                } => self.find_host_tunnels(tab_id, request, &account, context),
                AppCommand::ReviewDevTunnelHost {
                    tab_id,
                    request,
                    host,
                } => self.review_discovered_host(tab_id, request, host, context),
                AppCommand::ReauthenticateHostAccount(request) => {
                    self.dispatch_host_reauthentication(request, context)
                }
                _ => unreachable!(
                    "sidebar emits existing discovery, selection or scoped authentication actions"
                ),
            }
            return;
        }
        if dismiss {
            let browser = self.host_browser.take().expect("visible browser");
            crate::screens::host_workspace::report_outcome(
                context,
                browser.tab,
                browser.request,
                "Connection cancelled. Any issued action is retained for explicit retry.",
            );
            crate::screens::report_host_recipe_outcome(
                context,
                browser.tab,
                browser.request,
                Err("Connection cancelled. Any issued action is retained for explicit retry."),
            );
            return;
        }
        if let Some(target) = selection {
            let browser = self.host_browser.as_mut().expect("visible browser");
            let Some(host) = crate::screens::host_workspace::remembered_hosts(context)
                .into_iter()
                .find(|host| host.reference == browser.recipe.host)
            else {
                browser.feedback = Some("Refresh sessions before selecting this host.".into());
                return;
            };
            self.state.dispatch(
                AppCommand::SelectHostForProfile {
                    tab_id: browser.tab,
                    request: browser.request,
                    host,
                    target,
                },
                context,
            );
            self.host_browser = None;
            return;
        }
        if cancel_profile {
            self.host_browser
                .as_mut()
                .expect("visible browser")
                .profile_target = None;
        }
        if quick_create {
            let browser = self.host_browser.as_mut().expect("visible browser");
            if let Some((original, _, _)) =
                self.state
                    .host_creation_intents
                    .iter()
                    .find(|(original, _, intent)| {
                        !intent.is_presented()
                            && original.host == browser.recipe.host
                            && original.session_name() == browser.recipe.session_name()
                            && original.launch == browser.recipe.launch
                            && original.lifetime == browser.recipe.lifetime
                            && matches!(original.behavior, ConnectionBehavior::AlwaysCreate)
                    })
            {
                browser.recipe = original.clone();
            }
        }
        if let Some(target) = save {
            let browser = self.host_browser.as_ref().expect("visible browser");
            let Some(session) = browser.inventory.as_ref().and_then(|inventory| {
                inventory
                    .sessions
                    .iter()
                    .find(|session| session.target == target)
            }) else {
                return;
            };
            let recipe = session_shortcut(
                &browser.recipe,
                &target,
                &session.name,
                session.lifetime,
                browser.profile_name.trim().to_owned(),
            );
            let saved_id = recipe.id.clone();
            self.apply_host_recipe_command(festerm_config::host_recipes::MetadataCommand::Save(
                recipe,
            ));
            let saved = self
                .state
                .configuration()
                .host_recipes()
                .get(&saved_id)
                .is_some();
            let browser = self.host_browser.as_mut().expect("visible browser");
            browser.feedback = Some(
                if saved {
                    "Profile saved."
                } else {
                    "Profile could not be saved. Try again."
                }
                .into(),
            );
            if saved {
                browser.profile_target = None;
            }
        } else if let Some(action) = self.show_host_termination_review(context).or(action) {
            self.apply_host_review_action(action, context);
        }
    }

    fn review_remote_takeover(&mut self, target: Target) {
        let Some(browser) = self.host_browser.as_mut() else {
            return;
        };
        let selected = browser
            .inventory
            .as_ref()
            .filter(|i| {
                i.capabilities.attach
                    && browser.allows_target(&target)
                    && !i.unknown.iter().any(|t| t.logical == target.logical)
            })
            .and_then(|i| i.sessions.iter().find(|s| s.target == target && s.attached));
        let Some(selected) = selected else {
            browser.feedback =
                Some("Refresh this in-use session before reviewing takeover.".into());
            return;
        };
        let name = selected.name.clone();
        let approved = match browser.context() {
            Ok(c) => c,
            Err(e) => {
                browser.feedback = Some(e);
                return;
            }
        };
        let scope = browser.scope(&approved);
        match host_client::ReviewedTakeover::new(&approved, scope, target) {
            Ok(reviewed) => {
                browser.end_review = None;
                browser.takeover_review = Some(TakeoverReview {
                    reviewed,
                    host: browser.recipe.host.clone(),
                    locator: browser.locator.clone(),
                    name,
                    host_name: browser
                        .recipe
                        .host_hint
                        .as_ref()
                        .map(|h| h.name.clone())
                        .unwrap_or_else(|| browser.recipe.name.clone()),
                    cancel_focused: false,
                });
            }
            Err(e) => browser.feedback = Some(e.message().into()),
        }
    }

    fn review_remote_termination(&mut self, target: Target) {
        let Some(browser) = self.host_browser.as_mut() else {
            return;
        };
        let selected = browser
            .inventory
            .as_ref()
            .filter(|inventory| {
                inventory.capabilities.explicit_end
                    && !inventory
                        .unknown
                        .iter()
                        .any(|unknown| unknown.logical == target.logical)
            })
            .and_then(|inventory| {
                inventory
                    .sessions
                    .iter()
                    .find(|session| session.target == target)
            });
        let Some(selected) = selected else {
            browser.feedback = Some("This session can’t be terminated remotely.".into());
            return;
        };
        let name = selected.name.clone();
        let approved = match browser.context() {
            Ok(approved) => approved,
            Err(error) => {
                browser.feedback = Some(error);
                return;
            }
        };
        self.state
            .host_end_intents
            .retain(|intent| !intent.is_resolved());
        let original = self
            .state
            .host_end_intents
            .iter()
            .find(|intent| intent.target() == &target && intent.matches_context(&approved));
        let intent = original
            .cloned()
            .unwrap_or_else(|| Arc::new(EndIntent::new(&approved, target)));
        browser.takeover_review = None;
        browser.end_review = Some(EndReview {
            intent,
            name,
            host_name: browser
                .recipe
                .host_hint
                .as_ref()
                .map(|hint| hint.name.clone())
                .unwrap_or_else(|| browser.recipe.name.clone()),
            generation: browser.generation,
            cancel_focused: false,
        });
    }

    fn prepare_remote_termination(&mut self, context: &egui::Context) {
        let Some(browser) = self.host_browser.as_mut() else {
            return;
        };
        let Some(review) = &browser.end_review else {
            return;
        };
        let target = review.intent.target().clone();
        if review.generation != browser.generation
            || !browser.inventory.as_ref().is_some_and(|inventory| {
                inventory.capabilities.explicit_end
                    && inventory
                        .sessions
                        .iter()
                        .any(|session| session.target == target)
                    && !inventory
                        .unknown
                        .iter()
                        .any(|unknown| unknown.logical == target.logical)
            })
        {
            browser.end_review = None;
            browser.feedback = Some("This session changed. Refresh the session list.".into());
            return;
        }
        let approved = match browser.context() {
            Ok(approved) if review.intent.matches_context(&approved) => approved,
            _ => {
                browser.end_review = None;
                browser.feedback = Some("Session termination was cancelled.".into());
                return;
            }
        };
        let permit = match ConnectionPermit::reserve(&self.state.host_client_budgets) {
            Ok(permit) => permit,
            Err(_) => {
                browser.feedback = Some("Another session action is still running.".into());
                return;
            }
        };
        let intent = review.intent.clone();
        let operation = intent.operation().clone();
        let review_text = serde_json::json!({"name":review.name,"host":review.host_name,"account":browser.account.account_id()}).to_string();
        let cancel = browser.cancel.child_token();
        let pending_cancel = cancel.clone();
        let wake = context.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        let spawn = std::thread::Builder::new()
            .name("host-terminate-review".into())
            .spawn(move || {
                let _permit = permit;
                let result = (|| {
                    if cancel.is_cancelled() {
                        return Err(RequestFailure::from("Session termination was cancelled."));
                    }
                    let (store, originals) = host_client::originals::OriginalStore::recover_native(
                        &approved,
                    )
                    .map_err(|_| RequestFailure::from("Couldn’t prepare session termination."))?;
                    if cancel.is_cancelled() {
                        return Err(RequestFailure::from("Session termination was cancelled."));
                    }
                    let intent =
                        prepare_end_original(&approved, intent, store, originals, review_text)?;
                    if cancel.is_cancelled() {
                        return Err(RequestFailure::from("Session termination was cancelled."));
                    }
                    Ok(ResultEvent::EndPrepared(operation, intent))
                })();
                if deliver_owner_completion(&sender, &cancel, result) {
                    wake.request_repaint();
                }
            });
        match spawn {
            Ok(_) => {
                browser.receiver = Some(receiver);
                browser.pending_deadline =
                    Some((Instant::now() + OWNER_VAULT_BUDGET, pending_cancel));
            }
            Err(_) => {
                browser.end_review = None;
                browser.feedback = Some("Couldn’t prepare session termination.".into());
            }
        }
    }

    fn apply_host_review_action(&mut self, action: Action, context: &egui::Context) {
        if matches!(action, Action::CancelTakeover) {
            if let Some(browser) = self.host_browser.as_mut() {
                browser.takeover_review = None;
            }
            return;
        }
        if matches!(action, Action::CancelEnd) {
            if let Some(browser) = self
                .host_browser
                .as_mut()
                .filter(|browser| browser.current(&self.state, context))
            {
                if let Some((_, token)) = browser.pending_deadline.take() {
                    token.cancel();
                }
                browser.receiver = None;
                browser.end_review = None;
            }
            return;
        }
        if !self.host_browser.as_ref().is_some_and(|browser| {
            browser.current(&self.state, context) && !browser.busy() && !browser.directory_only
        }) {
            if matches!(action, Action::ConfirmTakeover) {
                if let Some(browser) = self.host_browser.as_mut() {
                    browser.takeover_review = None;
                }
            }
            return;
        }
        if let Action::ReviewTakeover(target) = &action {
            self.review_remote_takeover(target.clone());
            return;
        }
        if let Action::ReviewEnd(target) = &action {
            self.review_remote_termination(target.clone());
            return;
        }
        if matches!(action, Action::ConfirmEnd) {
            self.prepare_remote_termination(context);
            return;
        }
        if matches!(action, Action::Ordinary)
            || (matches!(action, Action::Inventory)
                && self
                    .host_browser
                    .as_ref()
                    .is_some_and(|browser| browser.ordinary_selected))
        {
            self.begin_ordinary_host(context);
            return;
        }
        if matches!(action, Action::AdvancedOwner) {
            let browser = self.host_browser.as_mut().expect("current browser");
            browser.ordinary_selected = false;
            browser.ordinary_lifetime = None;
            browser.privacy_preparation = None;
            browser.ordinary = None;
            browser.inventory = None;
            browser.host_approved = false;
            return;
        }
        if matches!(action, Action::Reauthenticate) {
            let browser = self.host_browser.as_ref().expect("current browser");
            if browser.needs_sign_in {
                let request = Reauthentication {
                    origin: ReauthenticationOrigin::Browser {
                        tab: browser.tab,
                        request: browser.request,
                        generation: browser.generation,
                    },
                    account: browser.account.clone(),
                };
                self.dispatch_host_reauthentication(request, context);
            }
            return;
        }
        let browser = self.host_browser.as_mut().expect("current browser");
        browser.feedback = None;
        browser.needs_sign_in = false;
        if let Action::EnsureProfile {
            logical,
            revision,
            name,
        } = &action
        {
            let selected = browser.inventory.as_ref().is_some_and(|inventory| {
                browser.host_approved
                    && inventory.capabilities.ensure_profile
                    && inventory.capabilities.attach
                    && inventory
                        .profiles
                        .iter()
                        .any(|profile| &profile.logical == logical && profile.revision == *revision)
                    && inventory.capabilities.creation_allowed
                    && !inventory
                        .sessions
                        .iter()
                        .any(|session| &session.target.logical == logical)
                    && !inventory
                        .unknown
                        .iter()
                        .any(|target| &target.logical == logical)
            });
            if !selected {
                return;
            }
            let approved = match browser.context() {
                Ok(approved) => approved,
                Err(error) => {
                    browser.feedback = Some(error);
                    return;
                }
            };
            let Some(generation) = browser.generation.checked_add(1) else {
                browser.feedback = Some(
                    "The foreground operation generation is exhausted. Reopen this review.".into(),
                );
                return;
            };
            browser.generation = generation;
            browser.profile_label = Some(name.clone());
            let scope = browser.scope(&approved);
            let wake = context.clone();
            match Worker::start(
                approved,
                scope,
                host_client::Operation::EnsureProfile {
                    logical: logical.clone(),
                    revision: *revision,
                    attachment: host_client::AttachmentId::new(),
                },
                &self.state.host_client_budgets,
                Arc::new(move || wake.request_repaint()),
            ) {
                Ok(worker) => browser.worker = Some(worker),
                Err(error) => browser.feedback = Some(error.message().into()),
            }
            return;
        }
        if matches!(action, Action::Create) {
            if !browser.allows_creation() {
                return;
            }
            let approved = match browser.context() {
                Ok(approved) => approved,
                Err(error) => {
                    browser.feedback = Some(error);
                    return;
                }
            };
            let intent = match self.state.host_creation_intent(
                &browser.recipe,
                &browser.account_reference,
                &approved,
                || browser.creation_request(),
            ) {
                Ok(intent) => intent,
                Err(error) => {
                    browser.feedback = Some(error);
                    return;
                }
            };
            let Some(generation) = browser.generation.checked_add(1) else {
                return;
            };
            browser.generation = generation;
            let scope = browser.scope(&approved);
            if browser.save_new_profile {
                browser.pending_created_profile = Some((
                    scope.clone(),
                    intent.creation().attachment.clone(),
                    browser.profile_name.trim().to_owned(),
                ));
            } else if let Some((pending_scope, attachment, _)) =
                &mut browser.pending_created_profile
            {
                if attachment == &intent.creation().attachment {
                    *pending_scope = scope.clone();
                }
            }
            let wake = context.clone();
            match Worker::start(
                approved,
                scope,
                host_client::Operation::Create(intent),
                &self.state.host_client_budgets,
                Arc::new(move || wake.request_repaint()),
            ) {
                Ok(worker) => browser.worker = Some(worker),
                Err(error) => browser.feedback = Some(error.message().into()),
            }
            return;
        }
        let reviewed_takeover = if matches!(action, Action::ConfirmTakeover) {
            browser.takeover_review.take()
        } else {
            None
        };
        let selected_target = match &action {
            Action::Attach(target) => Some(target.clone()),
            Action::ConfirmTakeover => reviewed_takeover
                .as_ref()
                .map(|r| r.reviewed.target().clone()),
            _ => None,
        };
        if let Some(target) = selected_target {
            let selected = browser.inventory.as_ref().is_some_and(|inventory| {
                browser.host_approved
                    && inventory.capabilities.attach
                    && browser.allows_target(&target)
                    && inventory.sessions.iter().any(|session| {
                        session.target == target && session.attached == reviewed_takeover.is_some()
                    })
                    && !inventory
                        .unknown
                        .iter()
                        .any(|t| t.logical == target.logical)
            });
            if !selected {
                return;
            }
            let label = if browser.discovered {
                browser
                    .inventory
                    .as_ref()
                    .and_then(|inventory| {
                        inventory
                            .sessions
                            .iter()
                            .find(|session| session.target == target)
                    })
                    .map(|session| session.name.clone())
                    .expect("validated selected target")
            } else {
                browser.recipe.name.clone()
            };
            let attachment = browser.context().and_then(|approved| {
                if let Some(review) = reviewed_takeover {
                    if review.host != browser.recipe.host || review.locator != browser.locator {
                        return Err("Takeover host selection changed; review it again.".into());
                    }
                    let scope = Scope {
                        request: review.reviewed.scope().request.clone(),
                        generation: browser.generation,
                        binding: approved.binding().clone(),
                    };
                    review
                        .reviewed
                        .confirm(approved, scope, &target)
                        .map_err(|e| e.message().into())
                } else {
                    let scope = browser.scope(&approved);
                    ApprovedAttachment::new(approved, scope, target)
                        .map_err(|error| error.message().into())
                }
            });
            match attachment {
                Ok(attachment) => {
                    let tab_id = browser.tab;
                    let request = browser.request;
                    crate::screens::host_workspace::set_connection_label(
                        context, tab_id, request, label,
                    );
                    self.state.dispatch(
                        AppCommand::OpenApprovedHostFromProfiles {
                            tab_id,
                            request,
                            attachment: Box::new(attachment),
                        },
                        context,
                    );
                    self.host_browser = None;
                }
                Err(error) => browser.feedback = Some(error),
            }
            return;
        }
        if matches!(action, Action::ConfirmTakeover) {
            return;
        }
        let Ok(permit) = ConnectionPermit::reserve(&self.state.host_client_budgets) else {
            browser.feedback = Some(
                "The aggregate HOST worker budget is busy. No vault or network work started."
                    .into(),
            );
            return;
        };
        let reviewed = if matches!(action, Action::Prepare) {
            if !browser.consent {
                return;
            }
            let candidate_host = if browser.unbound {
                if browser.prerequisite.len() > 4096 {
                    browser.feedback = Some("The host binding is too large.".into());
                    return;
                }
                match serde_json::from_str::<festerm_tunnel_bridge::owner_auth::OwnerBinding>(
                    &browser.prerequisite,
                ) {
                    Ok(binding) => binding.host.host,
                    Err(_) => {
                        browser.feedback =
                            Some("Paste the public owner binding from this host.".into());
                        return;
                    }
                }
            } else {
                browser.recipe.host.id.clone()
            };
            match ReviewedOwner::confirm(
                &browser.prerequisite,
                &candidate_host,
                &format!("github:{}", browser.account.account_id()),
                &browser.fingerprint,
            ) {
                Ok(reviewed) => {
                    browser.recipe.host.id = candidate_host;
                    browser.unbound = false;
                    Some(reviewed)
                }
                Err(error) => {
                    browser.feedback = Some(error.message().into());
                    return;
                }
            }
        } else {
            None
        };
        if matches!(action, Action::Inventory)
            && (!browser.host_approved || browser.receipt.is_none())
        {
            return;
        }
        if matches!(action, Action::Inventory) && service::locator(&browser.locator).is_err() {
            browser.feedback = Some("Enter the selected host's valid Dev Tunnel locator. No vault or network work started.".into());
            return;
        }
        let store = match &self.secret_store {
            Ok(store) => Arc::clone(store),
            Err(_) => {
                browser.feedback =
                    Some("Native secure storage is unavailable. No fallback is allowed.".into());
                return;
            }
        };
        let account = browser.account.clone();
        let host = browser.recipe.host.id.clone();
        let locator = browser.locator.clone();
        let cancel = browser.cancel.clone();
        let wake = context.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        browser.inventory = None;
        browser.resolved = None;
        browser.host_approved = matches!(action, Action::Inventory);
        let Some(generation) = browser.generation.checked_add(1) else {
            browser.feedback = Some(
                "The foreground operation generation is exhausted. Reopen this review.".into(),
            );
            return;
        };
        browser.generation = generation;
        let cancel = cancel.child_token();
        let pending_cancel = cancel.clone();
        let duration = owner_worker_budget(&action);
        let spawned = std::thread::Builder::new().name("festerm-host-approval".into()).spawn(move || {
            let _permit = permit;
            let result = (|| {
                if cancel.is_cancelled() { return Err("Host review cancelled.".into()); }
                let index = ReceiptIndex::native().map_err(|error| error.message().to_owned())?;
                let receipt = match reviewed {
                    Some(reviewed) => index.prepare(reviewed),
                    None => index.load(&host, &format!("github:{}", account.account_id())),
                }.map_err(|error| error.message().to_owned())?;
                if cancel.is_cancelled() { return Err("Host review cancelled; protected preparation may have completed locally. No connection was authorized.".into()); }
                if !matches!(action, Action::Inventory) { return Ok(ResultEvent::Prepared(receipt)); }
                let identity = load_host_identity(&account, store.as_ref(), &cancel, &|| {
                    if cancel.is_cancelled() { Err(festerm_tunnel_client::Error::Cancelled) } else { Ok(()) }
                })?;
                if cancel.is_cancelled() { return Err("Host resolution cancelled.".into()); }
                let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()
                    .map_err(|_| "The selected-host resolver worker could not start.".to_owned())?;
                let resolved = runtime.block_on(async {
                    tokio::select! {
                        biased;
                        _ = cancel.cancelled() => Err("Host resolution cancelled.".into()),
                        value = tokio::time::timeout(HOST_RESOLUTION_BUDGET, resolve_host(&identity, &locator, &cancel)) =>
                            value.map_err(|_| "Host resolution timed out. No session is known to be absent.".to_owned())?,
                    }
                })?;
                Ok(ResultEvent::Resolved(Box::new((receipt, resolved))))
            })();
            if deliver_owner_completion(&sender, &cancel, result) { wake.request_repaint(); }
        });
        match spawned {
            Ok(_) => {
                browser.receiver = Some(receiver);
                browser.pending_deadline = Some((Instant::now() + duration, pending_cancel));
                context.request_repaint_after(duration);
            }
            Err(_) => {
                browser.feedback =
                    Some("The bounded protected owner worker could not start.".into())
            }
        }
    }
}

fn session_shortcut(
    recipe: &PublicRecipe,
    target: &Target,
    name: &str,
    lifetime: Lifetime,
    profile_name: String,
) -> PublicRecipe {
    let mut saved = recipe.clone();
    saved.id = festerm_config::host_recipes::RecipeId::new();
    saved.name = profile_name;
    saved.session_name = Some(name.to_owned());
    saved.logical_session = target.logical.clone();
    saved.lifetime = lifetime;
    saved.launch = Recipe {
        shell: None,
        args: Vec::new(),
        cwd: None,
    };
    saved.behavior = ConnectionBehavior::AttachOnly {
        generation: target.generation,
    };
    saved
}

fn saved_session_profile<'a>(
    recipes: &'a festerm_config::host_recipes::RecipeBook,
    host: &HostReference,
    target: &Target,
) -> Option<&'a PublicRecipe> {
    recipes.recipes().iter().find(|recipe| &recipe.host == host && recipe.logical_session == target.logical && matches!(recipe.behavior, ConnectionBehavior::AttachOnly { generation } if generation == target.generation))
}

/// Shared native privacy-before-vault preparation. Called only by the
/// foreground composition owner; neither profiles nor file tabs carry Identity.
#[allow(clippy::too_many_arguments)]
pub(super) fn prepare_ordinary_account(
    account: &DevTunnelAccount,
    store: &dyn SecretStore,
    account_cancel: CancellationToken,
    permit: Arc<ConnectionPermit>,
    preparation: PrivacyPreparationDiagnostic,
    browser_cancel: CancellationToken,
    wake: egui::Context,
    #[cfg(test)] privacy_loss: Arc<std::sync::atomic::AtomicBool>,
) -> Result<(Identity, host_client::ordinary::OrdinaryAccountGuard), RequestFailure> {
    use host_client::ordinary::OrdinaryAccountGuard;
    #[cfg(test)]
    let _ = (&preparation, &browser_cancel, &wake);
    let on_loss = ordinary_privacy_loss(account_cancel.clone());
    #[cfg(not(test))]
    let privacy = {
        let report = |failure| {
            record_privacy_preparation_failure(&preparation, &browser_cancel, failure, &wake)
        };
        let observed = preparation.clone();
        let observed_cancel = browser_cancel.clone();
        let observed_wake = wake.clone();
        let task = crate::recording_privacy::PrivacyTask::start_with_loss(
            Arc::new(|| {}),
            on_loss,
            permit.clone(),
            Arc::new(move |report| {
                record_privacy_preparation_report(
                    &observed,
                    &observed_cancel,
                    report,
                    &observed_wake,
                );
            }),
        )
        .map_err(|_| {
            report(PrivacyPreparationFailure::Unavailable);
            RequestFailure::from(PrivacyPreparationFailure::Unavailable.notice())
        })?;
        match task.wait(Duration::from_secs(30)) {
            Some(Ok(guard)) => guard,
            Some(Err(_)) => {
                report(PrivacyPreparationFailure::Unavailable);
                return Err(preparation
                    .failure
                    .get()
                    .copied()
                    .unwrap_or(PrivacyPreparationFailure::Unavailable)
                    .notice()
                    .into());
            }
            None => {
                report(PrivacyPreparationFailure::Timeout);
                return Err(PrivacyPreparationFailure::Timeout.notice().into());
            }
        }
    };
    #[cfg(test)]
    let privacy = {
        drop(on_loss);
        crate::recording_privacy::PrivacyGuard::for_test(privacy_loss)
    };
    let loss = privacy.loss_flag();
    let privacy = Arc::new(privacy);
    let check_cancel = account_cancel.clone();
    let guard = OrdinaryAccountGuard::new(
        account_cancel.clone(),
        Arc::new(move || {
            let _retained_monitor = &privacy;
            if check_cancel.is_cancelled() || loss.load(std::sync::atomic::Ordering::Acquire) {
                Err(festerm_host_protocol::ContractError::Stale)
            } else {
                Ok(())
            }
        }),
    );
    guard
        .check()
        .map_err(|_| "OS privacy or account state changed.")?;
    let identity = load_host_identity(account, store, &account_cancel, &|| {
        if browser_cancel.is_cancelled() {
            return Err(festerm_tunnel_client::Error::Cancelled);
        }
        guard
            .check()
            .map_err(|_| festerm_tunnel_client::Error::Cancelled)
    })?;
    drop(permit);
    Ok((identity, guard))
}

fn load_host_identity(
    account: &DevTunnelAccount,
    store: &dyn SecretStore,
    cancel: &CancellationToken,
    check: &impl Fn() -> Result<(), festerm_tunnel_client::Error>,
) -> Result<Identity, RequestFailure> {
    check().map_err(RequestFailure::from)?;
    let _lease =
        super::tunnel_workflow::account_lease(Some(account)).map_err(RequestFailure::from)?;
    check().map_err(RequestFailure::from)?;
    let client = identity::registered_client_id()
        .ok_or("Account sign-in is not configured in this build.")?;
    let secret = store
        .get(account.credential_reference())
        .map_err(RequestFailure::credential_read)?;
    let identity = secret
        .with_bytes(|bytes| Identity::decode_private(bytes, account.account_id(), client))
        .map_err(RequestFailure::from)?;
    if !identity.needs_sign_in() {
        check().map_err(RequestFailure::from)?;
        return Ok(identity);
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| RequestFailure::from("Account renewal could not start."))?;
    let http = festerm_tunnel_client::Https::new().map_err(RequestFailure::from)?;
    runtime
        .block_on(super::tunnel_account::renew(
            identity, account, store, client, &http, cancel, check,
        ))
        .map_err(RequestFailure::renewal)
}

async fn resolve_host(
    identity: &Identity,
    locator: &str,
    cancel: &CancellationToken,
) -> Result<ResolvedTunnel, RequestFailure> {
    service::resolve_host(identity, locator, cancel).await.map_err(|error| {
        if error == festerm_tunnel_client::Error::Tunnel {
            RequestFailure::from("The selected endpoint does not advertise the HOST protocol. No legacy bridge fallback was attempted.")
        } else {
            let mut failure = RequestFailure::from(error);
            failure.message.push_str(" No session absence was inferred.");
            failure
        }
    })
}

#[cfg(test)]
#[path = "host_browser_tests.rs"]
mod tests;
