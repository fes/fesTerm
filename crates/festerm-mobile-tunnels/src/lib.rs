//! UI-agnostic Dev Tunnels client backend for the fesTerm iOS app (ADR 0057).
//!
//! Every call blocks the calling thread (the host runs them on workers), is
//! bounded by a timeout and observes a [`CancelToken`]. Calls must not be made
//! from inside a Tokio runtime. Secrets live only in the secret store (iOS
//! Keychain); this crate never logs or returns tokens.
//!
//! Flow: [`TunnelClient::begin_sign_in`] -> [`TunnelClient::list_tunnels`] ->
//! [`TunnelClient::describe_tunnel`] (host fingerprint + remote sessions) ->
//! profile saved by the UI, host approved with [`TunnelClient::approve_host`] ->
//! [`TunnelClient::attach`] -> an [`Attachment`] hosting a
//! [`festerm_session::Session`].
#![forbid(unsafe_code)]

mod error;
#[cfg(test)]
mod identity_tests;
mod sign_in_activity;
mod sign_in_progress;
pub use sign_in_activity::{SignInActivity, SignInForeground};
#[cfg(any(test, feature = "testing"))]
pub mod testing;

use std::{
    future::Future,
    io,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use festerm_mobile_profiles::{
    AccountProvider, DevTunnelProfile, Profile, ProfileId, ProfileKind, ProfileStore,
    TrustedTunnelHost, TunnelAccount, TunnelSource,
};
use festerm_secret_store::SecretBytes;
use festerm_session::{Session, SessionEventNotifier};
use festerm_tunnel_bridge::{
    mobile::{self, BoxStream},
    relay,
};
use festerm_tunnel_client::{
    identity::{self, Identity},
    service::{self, HostBinding, TunnelSummary},
    Error as ClientError, Https, IdentityRequest, IdentityTransport, ResponseFuture,
};
use tokio_util::sync::CancellationToken;

pub use error::TunnelError;
pub use festerm_tunnel_bridge::mobile::{
    apply_recovery_sync, decode_recovery_sync, ClientId, Displacer, EndReason, Target,
    TunnelSession,
};
pub use festerm_tunnel_bridge::protocol::{
    Sync as RecoverySync, MAX_TERMINAL_COLUMNS, MAX_TERMINAL_ROWS,
};
pub use festerm_tunnel_client::service::ResolvedTunnel;

/// How an attach treats a session another client holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachMode {
    /// A user-initiated attach; takeover follows the profile.
    Manual,
    /// A background reconnect; it only reclaims this tab's own attachment.
    Automatic,
}

const PROMPT_WAIT: Duration = Duration::from_secs(30);
const NETWORK_LIMIT: Duration = Duration::from_secs(45);
const ATTACH_LIMIT: Duration = Duration::from_secs(60);
/// GitHub's device codes live at most this long; the identity layer enforces
/// the actual (`expires_in`) deadline and reports [`TunnelError::Expired`].
pub const DEVICE_CODE_MAX_LIFETIME: Duration = Duration::from_secs(900);

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Tunnel service operations, replaceable in tests.
pub trait TunnelDirectory: Send + Sync {
    fn list<'a>(
        &'a self,
        identity: &'a Identity,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<Vec<TunnelSummary>, ClientError>>;
    fn resolve<'a>(
        &'a self,
        identity: &'a Identity,
        name: &'a str,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<ResolvedTunnel, ClientError>>;
    fn delete<'a>(
        &'a self,
        identity: &'a Identity,
        name: &'a str,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<(), ClientError>>;
    fn update_description<'a>(
        &'a self,
        identity: &'a Identity,
        name: &'a str,
        description: &'a str,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<(), ClientError>>;
}

/// Opens the encrypted byte stream to a resolved bridge, replaceable in tests.
pub trait BridgeConnector: Send + Sync {
    fn connect<'a>(&'a self, resolved: &'a ResolvedTunnel) -> BoxFuture<'a, io::Result<BoxStream>>;

    /// Custom connectors without a host probe fail closed on resume.
    fn connect_retained<'a>(
        &'a self,
        resolved: &'a ResolvedTunnel,
    ) -> BoxFuture<'a, io::Result<RetainedConnection>> {
        Box::pin(async {
            Ok(RetainedConnection {
                stream: self.connect(resolved).await?,
                probe: None,
            })
        })
    }
}

pub use festerm_tunnel_bridge::mobile::HostLiveness;

pub struct RetainedConnection {
    pub stream: BoxStream,
    pub probe: Option<Arc<dyn HostLiveness>>,
}

struct Microsoft;
impl TunnelDirectory for Microsoft {
    fn list<'a>(
        &'a self,
        identity: &'a Identity,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<Vec<TunnelSummary>, ClientError>> {
        Box::pin(service::list(identity, cancel))
    }
    fn resolve<'a>(
        &'a self,
        identity: &'a Identity,
        name: &'a str,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<ResolvedTunnel, ClientError>> {
        Box::pin(service::resolve(identity, name, cancel))
    }
    fn delete<'a>(
        &'a self,
        identity: &'a Identity,
        name: &'a str,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<(), ClientError>> {
        Box::pin(service::delete(identity, name, cancel))
    }
    fn update_description<'a>(
        &'a self,
        identity: &'a Identity,
        name: &'a str,
        description: &'a str,
        cancel: &'a CancellationToken,
    ) -> BoxFuture<'a, Result<(), ClientError>> {
        Box::pin(service::update_description(
            identity,
            name,
            description,
            cancel,
        ))
    }
}
impl BridgeConnector for Microsoft {
    fn connect_retained<'a>(
        &'a self,
        resolved: &'a ResolvedTunnel,
    ) -> BoxFuture<'a, io::Result<RetainedConnection>> {
        Box::pin(async move {
            let connection = relay::connect_endpoint(
                &resolved.endpoint,
                resolved.binding.port,
                &resolved.connect_token,
            )
            .await?;
            let probe = Some(connection.host_liveness());
            Ok(RetainedConnection {
                stream: Box::new(connection),
                probe,
            })
        })
    }

    fn connect<'a>(&'a self, resolved: &'a ResolvedTunnel) -> BoxFuture<'a, io::Result<BoxStream>> {
        Box::pin(async move {
            let connection = relay::connect_endpoint(
                &resolved.endpoint,
                resolved.binding.port,
                &resolved.connect_token,
            )
            .await?;
            Ok(Box::new(connection) as BoxStream)
        })
    }
}

struct DynIdentity(Arc<dyn IdentityTransport>);
impl IdentityTransport for DynIdentity {
    fn request<'a>(
        &'a self,
        operation: IdentityRequest<'a>,
        cancel: &'a CancellationToken,
    ) -> ResponseFuture<'a> {
        self.0.request(operation, cancel)
    }
}

/// Cloneable cancellation handle for one blocking call or sign-in.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(CancellationToken);
impl CancelToken {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.cancel();
    }
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }
}

/// A signed-in GitHub account as stored.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AccountInfo {
    /// Stable id profiles refer to.
    pub id: String,
    pub login: String,
}

/// What the sign-in sheet shows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SignInPrompt {
    pub user_code: String,
    pub verification_url: String,
    /// Upper bound of the code's lifetime; sign-in fails with `Expired` at the
    /// service's real deadline.
    pub expires_in: Duration,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SignInState {
    Waiting,
    Done(AccountInfo),
    Failed(TunnelError),
}

/// A running device-flow sign-in. Dropping it cancels the flow.
pub struct SignIn {
    prompt: SignInPrompt,
    state: Arc<Mutex<SignInState>>,
    cancel: CancellationToken,
    privacy_cancel: Option<CancellationToken>,
}
impl SignIn {
    #[must_use]
    pub fn prompt(&self) -> &SignInPrompt {
        &self.prompt
    }
    /// Non-blocking; poll from the UI timer.
    #[must_use]
    pub fn state(&self) -> SignInState {
        let state = lock(&self.state).clone();
        // A completed worker result is not permission to consume it after lock
        // or explicit cancellation. Sample cancellation after copying the state.
        if self.cancel.is_cancelled()
            || self
                .privacy_cancel
                .as_ref()
                .is_some_and(CancellationToken::is_cancelled)
        {
            SignInState::Failed(TunnelError::Cancelled)
        } else {
            state
        }
    }
    /// Blocks until the flow finishes or `timeout` elapses.
    #[must_use]
    pub fn wait(&self, timeout: Duration) -> SignInState {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let state = self.state();
            if state != SignInState::Waiting || std::time::Instant::now() >= deadline {
                return state;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    pub fn cancel(&self) {
        self.cancel.cancel();
    }
}
impl Drop for SignIn {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TunnelInfo {
    /// `id.cluster`, accepted as a profile's tunnel name.
    pub locator: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub active: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HostTrust {
    /// Never approved: show the fingerprint ("Verified host - fesTerm bridge").
    New,
    Trusted,
    Changed {
        approved_fingerprint: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SessionState {
    Unattached,
    /// Held by a client; `by` says whether it is local to the host.
    Attached {
        by: Option<Displacer>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionInfo {
    pub name: String,
    pub state: SessionState,
    /// Whether the host lets a remote client displace the holder.
    pub takeover_allowed: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TunnelDescription {
    pub locator: String,
    pub host: TrustedTunnelHost,
    pub fingerprint: String,
    pub trust: HostTrust,
    pub sessions: Vec<SessionInfo>,
}

/// A live attachment. Hand [`Self::session`] to the terminal view.
#[derive(Clone)]
pub struct Attachment {
    probe: Option<Arc<dyn HostLiveness>>,
    runtime: tokio::runtime::Handle,
    session: Arc<TunnelSession>,
    /// Set when this attach displaced a holder (`Some(None)`: holder unknown).
    pub took_over: Option<Option<Displacer>>,
    pub session_name: String,
    target: mobile::Target,
}
/// Maximum foreground host-ping wait, separate from the existing 60s attach bound.
pub const RESUME_PROBE_TIMEOUT: Duration = Duration::from_secs(8);

impl Attachment {
    pub fn target(&self) -> mobile::Target {
        self.target.clone()
    }

    /// Blocking worker API; never call on the UI thread or from a runtime.
    pub fn check_liveness(&self, cancel: &CancelToken) -> Result<(), TunnelError> {
        self.runtime
            .block_on(self.check_liveness_async(cancel, RESUME_PROBE_TIMEOUT))
    }

    async fn check_liveness_async(
        &self,
        cancel: &CancelToken,
        timeout: Duration,
    ) -> Result<(), TunnelError> {
        let check_open = || match self.session.end_reason() {
            None => Ok(()),
            Some(reason) => {
                Err(TunnelError::from_end(reason).unwrap_or(TunnelError::ConnectionLost))
            }
        };
        check_open()?;
        let probe = self.probe.as_ref().ok_or(TunnelError::ProbeUnsupported)?;
        tokio::select! {
            biased;
            () = cancel.0.cancelled() => return Err(TunnelError::Cancelled),
            result = tokio::time::timeout(timeout, probe.check()) => {
                result.map_err(|_| TunnelError::Timeout)?.map_err(|_| TunnelError::ConnectionLost)?;
            }
        }
        check_open()
    }

    #[must_use]
    pub fn session(&self) -> Arc<dyn Session> {
        self.session.clone()
    }
    #[must_use]
    pub fn tunnel_session(&self) -> &Arc<TunnelSession> {
        &self.session
    }
    /// Applies the host's recovered screen and releases live output. Call once.
    pub fn take_recovered_terminal(&self) -> Option<festerm_core::Terminal> {
        self.session.take_recovered_terminal()
    }
    /// Why the attachment ended, once it has (including `Displaced`). The
    /// session is never re-established automatically.
    #[must_use]
    pub fn end_error(&self) -> Option<TunnelError> {
        self.session.end_reason().and_then(TunnelError::from_end)
    }
    /// Detaches without ending the remote shell.
    pub fn detach(&self, timeout: Duration) -> Result<(), TunnelError> {
        self.session
            .shutdown(timeout)
            .map(|_| ())
            .map_err(|_| TunnelError::Timeout)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

pub struct TunnelClient {
    runtime: tokio::runtime::Runtime,
    store: Arc<Mutex<ProfileStore>>,
    transport: Arc<DynIdentity>,
    directory: Arc<dyn TunnelDirectory>,
    connector: Arc<dyn BridgeConnector>,
    client_id: String,
    refresh: tokio::sync::Mutex<()>,
}

impl TunnelClient {
    /// Production client against GitHub and the Dev Tunnels service.
    pub fn new(store: Arc<Mutex<ProfileStore>>) -> Result<Self, TunnelError> {
        let client_id = identity::registered_client_id().ok_or(TunnelError::NotConfigured)?;
        let transport: Arc<dyn IdentityTransport> = Arc::new(Https::new()?);
        Self::with_parts(
            store,
            transport,
            Arc::new(Microsoft),
            Arc::new(Microsoft),
            client_id.to_owned(),
        )
    }

    /// Injects the network seams (tests, previews).
    pub fn with_parts(
        store: Arc<Mutex<ProfileStore>>,
        transport: Arc<dyn IdentityTransport>,
        directory: Arc<dyn TunnelDirectory>,
        connector: Arc<dyn BridgeConnector>,
        client_id: String,
    ) -> Result<Self, TunnelError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("festerm-tunnels")
            .enable_all()
            .build()
            .map_err(|_| TunnelError::Network)?;
        Ok(Self {
            runtime,
            store,
            transport: Arc::new(DynIdentity(transport)),
            directory,
            connector,
            client_id,
            refresh: tokio::sync::Mutex::new(()),
        })
    }

    fn run<T>(
        &self,
        cancel: &CancelToken,
        limit: Duration,
        work: impl Future<Output = Result<T, TunnelError>>,
    ) -> Result<T, TunnelError> {
        self.runtime.block_on(async {
            tokio::select! {
                () = cancel.0.cancelled() => Err(TunnelError::Cancelled),
                result = tokio::time::timeout(limit, work) => result.unwrap_or(Err(TunnelError::Timeout)),
            }
        })
    }

    #[must_use]
    pub fn accounts(&self) -> Vec<AccountInfo> {
        lock(&self.store)
            .accounts()
            .iter()
            .map(|account| AccountInfo {
                id: account.id.clone(),
                login: account.login.clone(),
            })
            .collect()
    }

    /// Removes the account and its stored credential.
    pub fn sign_out(&self, account: &str) -> Result<(), TunnelError> {
        Ok(lock(&self.store).remove_account(account)?)
    }

    /// Starts the GitHub device flow and returns once the code is available.
    /// `expected_account` re-signs an existing account in (it must be the same
    /// GitHub user, bound by numeric id).
    pub fn begin_sign_in(
        &self,
        expected_account: Option<&str>,
        cancel: &CancelToken,
    ) -> Result<SignIn, TunnelError> {
        self.begin_sign_in_with_activity(expected_account, cancel, None)
    }

    /// Native mobile device flow with foreground-aware poll admission.
    pub fn begin_sign_in_with_activity(
        &self,
        expected_account: Option<&str>,
        cancel: &CancelToken,
        activity: Option<SignInForeground>,
    ) -> Result<SignIn, TunnelError> {
        let expected = match expected_account {
            Some(id) => Some(
                lock(&self.store)
                    .account(id)
                    .map(|account| account.account_id)
                    .ok_or(TunnelError::SignInRequired)?,
            ),
            None => None,
        };
        let flow = cancel.0.child_token();
        let state = Arc::new(Mutex::new(SignInState::Waiting));
        let (early, ready) = std::sync::mpsc::channel::<Result<String, TunnelError>>();
        let (transport, store, client_id) = (
            self.transport.clone(),
            self.store.clone(),
            self.client_id.clone(),
        );
        let privacy_cancel = activity.as_ref().map(SignInForeground::cancellation_token);
        let (task_state, task_cancel) = (state.clone(), flow.clone());
        self.runtime.spawn(async move {
            let announce = early.clone();
            let transport = sign_in_activity::ForegroundIdentity {
                transport: DynIdentity(transport.0.clone()),
                activity,
            };
            let result = identity::sign_in(&transport, &client_id, expected, &task_cancel, |p| {
                let _ = announce.send(Ok(p.user_code.clone()));
            })
            .await;
            let outcome = match result {
                Ok(identity) => {
                    sign_in_progress::emit(sign_in_progress::Event::IdentityReady);
                    transport
                        .commit(&task_cancel, || {
                            persist(&store, &identity, || transport.cancelled(&task_cancel))
                        })
                        .map_err(TunnelError::from)
                        .and_then(|result| result)
                }
                Err(error) => Err(TunnelError::from(error)),
            };
            // Reaches the caller only when the flow failed before a code existed.
            if let Err(error) = &outcome {
                let _ = early.send(Err(error.clone()));
            }
            let (state, event) = match outcome {
                Ok(account) => (
                    SignInState::Done(account),
                    sign_in_progress::Event::StateDone,
                ),
                Err(error) => (
                    SignInState::Failed(error),
                    sign_in_progress::Event::StateFailed,
                ),
            };
            *lock(&task_state) = state;
            sign_in_progress::emit(event);
        });
        match ready.recv_timeout(PROMPT_WAIT) {
            Ok(Ok(user_code)) => Ok(SignIn {
                prompt: SignInPrompt {
                    user_code,
                    verification_url: identity::VERIFICATION_URI.to_owned(),
                    expires_in: DEVICE_CODE_MAX_LIFETIME,
                },
                state,
                cancel: flow,
                privacy_cancel,
            }),
            Ok(Err(error)) => Err(error),
            Err(_) => {
                flow.cancel();
                Err(TunnelError::Timeout)
            }
        }
    }

    /// Confirms with GitHub that the stored credential still belongs to the
    /// bound account, refreshing it first when it expired.
    pub fn verify_account(
        &self,
        account: &str,
        cancel: &CancelToken,
    ) -> Result<AccountInfo, TunnelError> {
        self.run(cancel, NETWORK_LIMIT, async {
            let identity = self.identity(account, &cancel.0).await?;
            identity
                .confirm_account(&*self.transport, &cancel.0)
                .await?;
            Ok(AccountInfo {
                id: account.to_owned(),
                login: identity.account.login.clone(),
            })
        })
    }

    pub fn list_tunnels(
        &self,
        account: &str,
        cancel: &CancelToken,
    ) -> Result<Vec<TunnelInfo>, TunnelError> {
        self.run(cancel, NETWORK_LIMIT, async {
            let identity = self.identity(account, &cancel.0).await?;
            let tunnels = self.directory.list(&identity, &cancel.0).await?;
            Ok(tunnels
                .into_iter()
                .map(|t| TunnelInfo {
                    locator: t.locator,
                    name: t.name,
                    description: t.description,
                    active: t.active,
                })
                .collect())
        })
    }

    /// Permanently deletes one of the account's tunnels.
    pub fn delete_tunnel(
        &self,
        account: &str,
        tunnel: &str,
        cancel: &CancelToken,
    ) -> Result<(), TunnelError> {
        self.run(cancel, NETWORK_LIMIT, async {
            let identity = self.identity(account, &cancel.0).await?;
            Ok(self.directory.delete(&identity, tunnel, &cancel.0).await?)
        })
    }

    /// Updates the user-visible description of one of the account's tunnels.
    pub fn update_tunnel_description(
        &self,
        account: &str,
        tunnel: &str,
        description: &str,
        cancel: &CancelToken,
    ) -> Result<(), TunnelError> {
        self.run(cancel, NETWORK_LIMIT, async {
            let identity = self.identity(account, &cancel.0).await?;
            Ok(self
                .directory
                .update_description(&identity, tunnel, description, &cancel.0)
                .await?)
        })
    }

    /// Resolves a tunnel, reads its bridge host identity and remote sessions.
    /// `trusted` is the host the profile approved, if any.
    pub fn describe_tunnel(
        &self,
        account: &str,
        tunnel: &str,
        trusted: Option<&TrustedTunnelHost>,
        cancel: &CancelToken,
    ) -> Result<TunnelDescription, TunnelError> {
        self.run(cancel, NETWORK_LIMIT, async {
            let identity = self.identity(account, &cancel.0).await?;
            let resolved = self.directory.resolve(&identity, tunnel, &cancel.0).await?;
            let description = self.describe(&resolved, &cancel.0).await?;
            let host = trusted_host(&resolved.binding);
            let fingerprint = fingerprint(&host)?;
            let trust = match trusted {
                None => HostTrust::New,
                Some(approved) if *approved == host => HostTrust::Trusted,
                Some(approved) => HostTrust::Changed {
                    approved_fingerprint: fingerprint_or_empty(approved),
                },
            };
            Ok(TunnelDescription {
                locator: format!("{}.{}", host.tunnel_id, host.cluster),
                host,
                fingerprint,
                trust,
                sessions: vec![session_info(&description)],
            })
        })
    }

    /// The host pinned by `profile`, for the UI to show or re-approve.
    pub fn trusted_host_for(&self, profile: &ProfileId) -> Option<TrustedTunnelHost> {
        match lock(&self.store).get(profile).map(|p| &p.kind) {
            Some(ProfileKind::DevTunnel(DevTunnelProfile {
                source: TunnelSource::Named { trusted_host, .. },
                ..
            })) => trusted_host.clone(),
            _ => None,
        }
    }

    /// Records the user's approval of `host` for a Named-source profile.
    pub fn approve_host(
        &self,
        profile: &ProfileId,
        host: TrustedTunnelHost,
    ) -> Result<(), TunnelError> {
        let mut store = lock(&self.store);
        let current = store.get(profile).cloned().ok_or_else(missing_profile)?;
        let ProfileKind::DevTunnel(mut dev) = current.kind else {
            return Err(missing_profile());
        };
        let TunnelSource::Named { trusted_host, .. } = &mut dev.source else {
            return Err(TunnelError::Profile(
                "imported destinations are pre-approved".into(),
            ));
        };
        *trusted_host = Some(host);
        Ok(store.update(profile, &current.name, ProfileKind::DevTunnel(dev))?)
    }

    /// The profile's remote session(s) and who holds them.
    pub fn list_sessions(
        &self,
        profile: &ProfileId,
        cancel: &CancelToken,
    ) -> Result<Vec<SessionInfo>, TunnelError> {
        self.run(cancel, NETWORK_LIMIT, async {
            let prepared = self.prepare(profile, &cancel.0).await?;
            Ok(vec![session_info(&prepared.description)])
        })
    }

    /// Attaches to the profile's session. Takeover follows the profile's
    /// `take_over_if_attached`; without it a held session fails with
    /// [`TunnelError::SessionInUse`].
    pub fn attach(
        &self,
        profile: &ProfileId,
        notifier: Arc<dyn SessionEventNotifier>,
        cancel: &CancelToken,
    ) -> Result<Attachment, TunnelError> {
        self.attach_inner(profile, None, AttachMode::Manual, None, notifier, cancel)
    }

    /// Attaches on behalf of one terminal tab identified by `client`, so the
    /// host can recognise that tab's own stale attachment later.
    /// [`AttachMode::Automatic`] never displaces another client: it succeeds
    /// on a free session or by reclaiming this tab's own lingering attachment,
    /// and otherwise fails with [`TunnelError::SessionInUse`].
    pub fn attach_as(
        &self,
        profile: &ProfileId,
        client: &ClientId,
        mode: AttachMode,
        notifier: Arc<dyn SessionEventNotifier>,
        cancel: &CancelToken,
    ) -> Result<Attachment, TunnelError> {
        self.attach_inner(profile, Some(client), mode, None, notifier, cancel)
    }

    /// Recover this tab only to its original durable generation. Never create a shell.
    pub fn resume_as(
        &self,
        profile: &ProfileId,
        client: &ClientId,
        target: &mobile::Target,
        notifier: Arc<dyn SessionEventNotifier>,
        cancel: &CancelToken,
    ) -> Result<Attachment, TunnelError> {
        self.attach_inner(
            profile,
            Some(client),
            AttachMode::Automatic,
            Some(target),
            notifier,
            cancel,
        )
    }

    fn attach_inner(
        &self,
        profile: &ProfileId,
        client: Option<&ClientId>,
        mode: AttachMode,
        expected_target: Option<&mobile::Target>,
        notifier: Arc<dyn SessionEventNotifier>,
        cancel: &CancelToken,
    ) -> Result<Attachment, TunnelError> {
        let attachment = self.run(cancel, ATTACH_LIMIT, async {
            let prepared = self.prepare(profile, &cancel.0).await?;
            if expected_target.is_some_and(|target| target != &prepared.description.target) {
                return Err(TunnelError::SessionNotFound);
            }
            let takeover = mode == AttachMode::Manual && prepared.profile.take_over_if_attached;
            let reclaim = prepared.description.reclaim;
            let held = prepared.description.attached_by;
            if held.is_some() && !takeover && !(reclaim && client.is_some()) {
                return Err(TunnelError::SessionInUse { by: held });
            }
            let target = prepared.description.target.clone();
            let name = target.name.clone();
            // Hosts that do not advertise reclaim reject unknown hello fields.
            let client = client.filter(|_| reclaim).cloned();
            let resolved = &prepared.resolved;
            let (probe, handshake) = mobile::establish_negotiated(
                || async {
                    let stream =
                        self.connector
                            .connect_retained(resolved)
                            .await
                            .map_err(|error| {
                                eprintln!(
                                    "festerm-tunnels: attach relay connect failed: {:?}: {error}",
                                    error.kind()
                                );
                                mobile::AttachError::Connection
                            })?;
                    Ok((stream.probe, stream.stream))
                },
                prepared.description.target,
                takeover,
                client,
                &cancel.0,
            )
            .await
            .map_err(|error| match error {
                // A refused reclaim of a session the host reported as held
                // without takeover is still occupancy; other refusals do not
                // say why, so they must not claim takeover is off.
                mobile::AttachError::Refused if held.is_some() && !takeover => {
                    TunnelError::SessionInUse { by: held }
                }
                other => other.into(),
            })?;
            let session = TunnelSession::spawn(self.runtime.handle(), handshake, notifier);
            Ok(Attachment {
                probe,
                runtime: self.runtime.handle().clone(),
                session: Arc::new(session),
                took_over: if takeover { held.map(Some) } else { None },
                session_name: name,
                target,
            })
        })?;
        let _ = lock(&self.store).mark_used(profile);
        Ok(attachment)
    }

    async fn describe(
        &self,
        resolved: &ResolvedTunnel,
        cancel: &CancellationToken,
    ) -> Result<mobile::Description, TunnelError> {
        let mut stream = tokio::select! {
            () = cancel.cancelled() => return Err(TunnelError::Cancelled),
            stream = self.connector.connect(resolved) => stream.map_err(|error| {
                eprintln!("festerm-tunnels: describe relay connect failed: {:?}: {error}", error.kind());
                TunnelError::Network
            })?,
        };
        tokio::select! {
            () = cancel.cancelled() => Err(TunnelError::Cancelled),
            description = mobile::describe(&mut stream) => description.map_err(|error| {
                eprintln!("festerm-tunnels: describe failed: {:?}: {error}", error.kind());
                if error.kind() == io::ErrorKind::InvalidData { TunnelError::Protocol } else { TunnelError::Network }
            }),
        }
    }

    async fn prepare(
        &self,
        profile: &ProfileId,
        cancel: &CancellationToken,
    ) -> Result<Prepared, TunnelError> {
        let profile: Profile = lock(&self.store)
            .get(profile)
            .cloned()
            .ok_or_else(missing_profile)?;
        let ProfileKind::DevTunnel(dev) = profile.kind else {
            return Err(missing_profile());
        };
        let account = dev.account.clone().ok_or(TunnelError::SignInRequired)?;
        let (name, trusted) = match &dev.source {
            TunnelSource::Named {
                tunnel_name,
                trusted_host,
                ..
            } => (tunnel_name.clone(), trusted_host.clone()),
            TunnelSource::Imported { destination } => (
                format!("{}.{}", destination.tunnel_id, destination.cluster),
                destination
                    .endpoint
                    .host_public_keys
                    .first()
                    .map(|key| TrustedTunnelHost {
                        tunnel_id: destination.tunnel_id.clone(),
                        cluster: destination.cluster.clone(),
                        host_id: destination.endpoint.host_id.clone(),
                        public_key: key.clone(),
                        port: destination.port,
                    }),
            ),
        };
        let identity = self.identity(&account, cancel).await?;
        let resolved = self.directory.resolve(&identity, &name, cancel).await?;
        let host = trusted_host(&resolved.binding);
        match trusted {
            None => {
                return Err(TunnelError::HostNotTrusted {
                    fingerprint: fingerprint(&host)?,
                })
            }
            Some(approved) if approved != host => {
                return Err(TunnelError::HostChanged {
                    approved: fingerprint_or_empty(&approved),
                    presented: fingerprint(&host)?,
                })
            }
            Some(_) => {}
        }
        let description = self.describe(&resolved, cancel).await?;
        if dev
            .session
            .as_deref()
            .is_some_and(|wanted| wanted != description.target.name)
        {
            return Err(TunnelError::SessionNotFound);
        }
        Ok(Prepared {
            profile: dev,
            resolved,
            description,
        })
    }

    /// Prepares only the caller's selected account snapshot on this client's
    /// existing runtime and refresh lease. Call on an owned worker, after the
    /// foreground privacy check; `check` fences later cancellation/scope changes.
    pub fn prepare_account_identity(
        &self,
        snapshot: &TunnelAccount,
        cancel: &CancellationToken,
        check: &impl Fn() -> Result<(), TunnelError>,
    ) -> Result<Identity, TunnelError> {
        self.run(
            &CancelToken(cancel.clone()),
            NETWORK_LIMIT,
            self.account_identity(snapshot, cancel, check),
        )
    }

    async fn identity(
        &self,
        account: &str,
        cancel: &CancellationToken,
    ) -> Result<Identity, TunnelError> {
        let record = lock(&self.store)
            .account(account)
            .cloned()
            .ok_or(TunnelError::SignInRequired)?;
        self.account_identity(&record, cancel, &|| Ok(())).await
    }

    fn check_identity_scope(
        &self,
        snapshot: &TunnelAccount,
        cancel: &CancellationToken,
        check: &impl Fn() -> Result<(), TunnelError>,
    ) -> Result<(), TunnelError> {
        if cancel.is_cancelled() {
            return Err(TunnelError::Cancelled);
        }
        let checked = check();
        if cancel.is_cancelled() {
            return Err(TunnelError::Cancelled);
        }
        checked?;
        {
            let store = lock(&self.store);
            if cancel.is_cancelled() {
                return Err(TunnelError::Cancelled);
            }
            if store.account(&snapshot.id) != Some(snapshot) {
                return Err(TunnelError::AccountChanged);
            }
        }
        let checked = check();
        if cancel.is_cancelled() {
            return Err(TunnelError::Cancelled);
        }
        checked
    }

    fn publish_identity(
        &self,
        snapshot: &TunnelAccount,
        expected: &[u8],
        replacement: &[u8],
        cancel: &CancellationToken,
        check: &impl Fn() -> Result<(), TunnelError>,
    ) -> Result<(), TunnelError> {
        self.check_identity_scope(snapshot, cancel, check)?;
        {
            let store = lock(&self.store);
            if cancel.is_cancelled() {
                return Err(TunnelError::Cancelled);
            }
            if store.account(&snapshot.id) != Some(snapshot) {
                return Err(TunnelError::AccountChanged);
            }
            let reference = snapshot.credential.to_reference();
            let current = store
                .secrets()
                .get(&reference)
                .map_err(|_| TunnelError::SecureStorage)?;
            if !current.with_bytes(|bytes| bytes == expected) {
                return Err(TunnelError::SecureStorage);
            }
            if cancel.is_cancelled() {
                return Err(TunnelError::Cancelled);
            }
            store
                .secrets()
                .update(&reference, &SecretBytes::copy_from_slice(replacement))
                .map_err(|_| TunnelError::SecureStorage)?;
            let saved = store
                .secrets()
                .get(&reference)
                .map_err(|_| TunnelError::SecureStorage)?;
            if !saved.with_bytes(|bytes| bytes == replacement) {
                return Err(TunnelError::SecureStorage);
            }
        }
        self.check_identity_scope(snapshot, cancel, check)
    }

    async fn account_identity(
        &self,
        snapshot: &TunnelAccount,
        cancel: &CancellationToken,
        check: &impl Fn() -> Result<(), TunnelError>,
    ) -> Result<Identity, TunnelError> {
        let _guard = self.refresh.lock().await;
        self.check_identity_scope(snapshot, cancel, check)?;
        let native = {
            let store = lock(&self.store);
            if cancel.is_cancelled() {
                return Err(TunnelError::Cancelled);
            }
            if store.account(&snapshot.id) != Some(snapshot) {
                return Err(TunnelError::AccountChanged);
            }
            store
                .secrets()
                .get(&snapshot.credential.to_reference())
                .map_err(|_| TunnelError::SecureStorage)?
        };
        self.check_identity_scope(snapshot, cancel, check)?;
        let identity = native
            .with_bytes(|bytes| {
                Identity::decode_private(bytes, snapshot.account_id, &self.client_id)
            })
            .map_err(TunnelError::from)?;
        self.check_identity_scope(snapshot, cancel, check)?;
        if !identity.needs_sign_in() {
            return Ok(identity);
        }
        if !identity.can_refresh() {
            return Err(TunnelError::SignInRequired);
        }
        // Persist the same private encoding with refresh authority removed BEFORE
        // any consuming exchange. An uncertain outcome cannot replay the old pair.
        let fenced = identity.encode_refresh_attempt()?;
        native.with_bytes(|expected| {
            self.publish_identity(snapshot, expected, &fenced, cancel, check)
        })?;
        let refreshed = identity
            .refresh(&*self.transport, &self.client_id, cancel)
            .await
            .map_err(|error| match TunnelError::from(error) {
                TunnelError::Denied | TunnelError::Expired => TunnelError::SignInRequired,
                other => other,
            })?;
        self.check_identity_scope(snapshot, cancel, check)?;
        let encoded = refreshed.encode_private()?;
        self.publish_identity(snapshot, &fenced, &encoded, cancel, check)?;
        Ok(refreshed)
    }
}

struct Prepared {
    profile: DevTunnelProfile,
    resolved: ResolvedTunnel,
    description: mobile::Description,
}

fn missing_profile() -> TunnelError {
    TunnelError::Profile("not a Dev Tunnel profile".into())
}

fn trusted_host(binding: &HostBinding) -> TrustedTunnelHost {
    TrustedTunnelHost {
        tunnel_id: binding.tunnel_id.clone(),
        cluster: binding.cluster.clone(),
        host_id: binding.host_id.clone(),
        public_key: binding.public_key.clone(),
        port: binding.port,
    }
}

fn fingerprint(host: &TrustedTunnelHost) -> Result<String, TunnelError> {
    relay::host_fingerprint(&host.public_key).map_err(|_| TunnelError::Protocol)
}

fn fingerprint_or_empty(host: &TrustedTunnelHost) -> String {
    fingerprint(host).unwrap_or_default()
}

fn session_info(description: &mobile::Description) -> SessionInfo {
    SessionInfo {
        name: description.target.name.clone(),
        state: match description.attached_by {
            None => SessionState::Unattached,
            by => SessionState::Attached { by },
        },
        takeover_allowed: description.takeover_allowed,
    }
}

fn persist(
    store: &Mutex<ProfileStore>,
    identity: &Identity,
    cancelled: impl FnOnce() -> bool,
) -> Result<AccountInfo, TunnelError> {
    sign_in_progress::emit(sign_in_progress::Event::PersistEnter);
    let encoded = identity.encode_private()?;
    let mut store = lock(store);
    sign_in_progress::emit(sign_in_progress::Event::StoreAcquired);
    // Another operation may have held this mutex in native vault IO. Recheck
    // after admission so cancelled queued work cannot start a fresh write.
    if cancelled() {
        return Err(TunnelError::Cancelled);
    }
    let secret = store.store_secret(&SecretBytes::copy_from_slice(&encoded))?;
    sign_in_progress::emit(sign_in_progress::Event::VaultStored);
    let id = store.upsert_account(
        AccountProvider::Github,
        identity.account.id,
        &identity.account.login,
        secret,
    )?;
    sign_in_progress::emit(sign_in_progress::Event::AccountStored);
    sign_in_progress::emit(sign_in_progress::Event::PersistExit);
    Ok(AccountInfo {
        id,
        login: identity.account.login.clone(),
    })
}
