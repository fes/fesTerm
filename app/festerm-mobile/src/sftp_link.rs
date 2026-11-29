//! Opens an SFTP channel for the Files screen with `festerm-ssh`, off the UI
//! thread. Host-key trust and password prompts surface as [`LinkEvent`]s so the
//! same sheets as the terminal are used.

use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use festerm_session::TerminalSize;
use festerm_sftp::{ClientConfig, LocalFs, PaneFs, SftpClient, TransferConfig, TransferManager};
use festerm_ssh::{
    connect_gui_sftp_session, GuiSftpSessionConnectError, GuiSftpSessionConnectOutcome,
    HostIdentity, HostTrustDecision, SshAuthentication, SshConnectionProfile,
};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use super::files::{Connector, LinkEvent, ManagerTransfers, Ready};
use super::model::{HostDecision, HostVerification};

const MAX_PASSWORD_ATTEMPTS: usize = 3;

#[cfg(any(target_os = "ios", target_os = "android"))]
struct NativeWriteAdmission(egui::Context);

#[cfg(any(target_os = "ios", target_os = "android"))]
impl std::fmt::Debug for NativeWriteAdmission {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("NativeWriteAdmission")
    }
}

#[cfg(any(target_os = "ios", target_os = "android"))]
impl festerm_sftp::LocalWriteAdmission for NativeWriteAdmission {
    fn acquire(&self) -> festerm_sftp::Result<Box<dyn Send>> {
        let wake = self.0.clone();
        festerm_ios_window::try_local_file_mutation(Arc::new(move || wake.request_repaint()))
            .map(|permit| Box::new(permit) as Box<dyn Send>)
            .map_err(|error| festerm_sftp::SftpError::Io(error.message().to_owned()))
    }
}

pub(crate) struct SftpRequest {
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) username: String,
    pub(crate) authentication: SshAuthentication,
    /// A host key the user already trusted for this host.
    pub(crate) pin: Option<String>,
    pub(crate) start_dir: Option<String>,
    pub(crate) local_root: PathBuf,
}

enum Reply {
    Host(HostDecision),
    Password(String),
}

pub(crate) struct SftpConnector {
    events: mpsc::Receiver<LinkEvent>,
    replies: UnboundedSender<Reply>,
    foreground: Option<festerm_sftp::CancelToken>,
}

/// The app sandbox's Documents directory, which the Files app can show.
pub(crate) fn documents_dir() -> Option<PathBuf> {
    let directory = documents_path()?;
    std::fs::create_dir_all(&directory).ok()?;
    Some(directory)
}

pub(crate) fn documents_path() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    let directory = super::Profiles::default_directory()?.join("Documents");
    #[cfg(not(target_os = "android"))]
    let directory = PathBuf::from(std::env::var_os("HOME")?).join("Documents");
    Some(directory)
}

enum PromptPolicy {
    Interactive,
    #[cfg(unix)]
    ExistingOnly(super::files::FilesViewFolders, festerm_sftp::CancelToken),
}

impl PromptPolicy {
    fn foreground(&self) -> Option<&festerm_sftp::CancelToken> {
        match self {
            Self::Interactive => None,
            #[cfg(unix)]
            Self::ExistingOnly(_, foreground) => Some(foreground),
        }
    }
}

impl SftpConnector {
    pub(crate) fn start(request: SftpRequest, wake: &egui::Context) -> Self {
        Self::start_with(request, PromptPolicy::Interactive, wake)
    }

    #[cfg(unix)]
    pub(crate) fn start_existing(
        request: SftpRequest,
        folders: super::files::FilesViewFolders,
        foreground: festerm_sftp::CancelToken,
        wake: &egui::Context,
    ) -> Self {
        Self::start_with(
            request,
            PromptPolicy::ExistingOnly(folders, foreground),
            wake,
        )
    }

    fn start_with(request: SftpRequest, policy: PromptPolicy, wake: &egui::Context) -> Self {
        let foreground = policy.foreground().cloned();
        let (sender, events) = mpsc::channel();
        let failed = sender.clone();
        let (replies, receiver) = unbounded_channel();
        let wake = wake.clone();
        if std::thread::Builder::new()
            .name("festerm-sftp-connect".to_owned())
            .spawn(move || {
                let outcome = run(request, policy, &sender, receiver, &wake);
                let event = match outcome {
                    Ok(ready) => LinkEvent::Ready(Box::new(ready)),
                    Err(message) => LinkEvent::Failed(message),
                };
                let _ = sender.send(event);
                wake.request_repaint();
            })
            .is_err()
        {
            let _ = failed.send(LinkEvent::Failed("Files worker unavailable".into()));
        }
        Self {
            events,
            replies,
            foreground,
        }
    }
}

impl Connector for SftpConnector {
    fn poll(&mut self) -> Vec<LinkEvent> {
        if let Some(message) = self.installation_error() {
            return vec![LinkEvent::Failed(message)];
        }
        self.events.try_iter().collect()
    }

    fn installation_error(&self) -> Option<String> {
        self.foreground
            .as_ref()
            .is_some_and(festerm_sftp::CancelToken::is_cancelled)
            .then(|| "SFTP reconnect was cancelled".into())
    }

    fn resolve_host(&mut self, decision: HostDecision) {
        let _ = self.replies.send(Reply::Host(decision));
    }

    fn submit_password(&mut self, password: String) {
        let _ = self.replies.send(Reply::Password(password));
    }

    fn cancel(&mut self) {
        if let Some(foreground) = &self.foreground {
            foreground.cancel();
        }
        // Closing the reply channel ends a worker that is waiting on the user.
        let (closed, _) = unbounded_channel();
        self.replies = closed;
    }
}

fn describe(error: &GuiSftpSessionConnectError) -> String {
    match error {
        GuiSftpSessionConnectError::HostKeyRejected => "Host key rejected".to_owned(),
        GuiSftpSessionConnectError::Cancelled => "Cancelled".to_owned(),
        GuiSftpSessionConnectError::InteractiveAuthenticationUnsupported => {
            "Interactive authentication is not available for files".to_owned()
        }
        GuiSftpSessionConnectError::TransportUnavailable(detail)
        | GuiSftpSessionConnectError::ConnectionFailed(detail) => {
            let mut chars = detail.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_else(|| "Connection failed".to_owned())
        }
    }
}

fn send(sender: &mpsc::Sender<LinkEvent>, wake: &egui::Context, event: LinkEvent) {
    let _ = sender.send(event);
    wake.request_repaint();
}

/// Dropping a runtime waits for its blocking tasks, and the SSH layer leaves
/// one parked for the life of the session, so release it without waiting.
struct BackgroundRuntime(Option<tokio::runtime::Runtime>);

impl BackgroundRuntime {
    fn block_on<F: std::future::Future>(&self, future: F) -> F::Output {
        self.0
            .as_ref()
            .expect("runtime is present")
            .block_on(future)
    }
}

impl Drop for BackgroundRuntime {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}

fn run(
    request: SftpRequest,
    policy: PromptPolicy,
    sender: &mpsc::Sender<LinkEvent>,
    mut replies: UnboundedReceiver<Reply>,
    wake: &egui::Context,
) -> Result<Ready, String> {
    let foreground = policy.foreground();
    let existing_only = foreground.is_some();
    #[cfg(unix)]
    let restore = match &policy {
        PromptPolicy::ExistingOnly(folders, _) => Some(folders),
        PromptPolicy::Interactive => None,
    };
    #[cfg(unix)]
    if let Some(folders) = restore {
        folders.validate_local()?;
    }
    let SftpRequest {
        host,
        port,
        username,
        authentication,
        pin,
        start_dir,
        local_root,
    } = request;
    if existing_only
        && (pin.is_none()
            || !matches!(
                &authentication,
                SshAuthentication::StoredPassword(_) | SshAuthentication::StoredPrivateKey(_)
            ))
    {
        return Err(
            "SFTP reconnect requires saved credentials and the original trusted host key".into(),
        );
    }
    let identity = HostIdentity::new(&host, port).map_err(|_| "Invalid SSH host or port")?;
    let runtime = BackgroundRuntime(Some(
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| format!("Could not start networking: {error}"))?,
    ));
    let size = TerminalSize::new(80, 24).map_err(|_| "Invalid terminal dimensions")?;
    let target = format!("{username}@{host}");
    let mut authentication = Some(authentication);
    let mut attempt = 0;
    let session = loop {
        attempt += 1;
        let credential = match authentication.take() {
            Some(SshAuthentication::Interactive) | None => {
                send(
                    sender,
                    wake,
                    LinkEvent::NeedPassword {
                        target: target.clone(),
                        retry: attempt > 1,
                    },
                );
                match runtime.block_on(replies.recv()) {
                    Some(Reply::Password(password)) => SshAuthentication::password(password),
                    _ => return Err("Cancelled".to_owned()),
                }
            }
            Some(other) => other,
        };
        let interactive = matches!(credential, SshAuthentication::Password(_));
        let profile = SshConnectionProfile::new(
            identity.clone(),
            &username,
            SshConnectionProfile::DEFAULT_TERMINAL_TYPE,
            size,
        )
        .map_err(|_| "Invalid SSH username".to_owned())?;
        let pin = pin.clone();
        let result = if let Some(foreground) = foreground {
            runtime.block_on(connect_before_cut(
                foreground,
                &mut replies,
                connect_existing(profile, credential, pin),
            ))
        } else {
            runtime.block_on(connect_once(
                profile,
                credential,
                pin,
                &identity,
                sender,
                wake,
                &mut replies,
            ))
        };
        match result {
            Ok(session) => break session,
            Err(GuiSftpSessionConnectError::ConnectionFailed(detail))
                if interactive
                    && !existing_only
                    && attempt < MAX_PASSWORD_ATTEMPTS
                    && detail.to_lowercase().contains("authentication") =>
            {
                authentication = None;
            }
            Err(error) => return Err(describe(&error)),
        }
    };
    send(sender, wake, LinkEvent::Status("Opening files".to_owned()));
    let (client, keepalive) = session.into_transport();
    let client = SftpClient::from_russh_with_cancel(
        client,
        keepalive,
        ClientConfig {
            request_timeout: Duration::from_secs(30),
            operation_timeout: Duration::from_secs(60),
        },
        foreground,
    )
    .map_err(|error| super::files::describe_error(&error))?;
    let local = LocalFs::new(&local_root).map_err(|error| super::files::describe_error(&error))?;
    #[cfg(any(target_os = "ios", target_os = "android"))]
    let local = local.with_write_admission(Arc::new(NativeWriteAdmission(wake.clone())));
    let manager = TransferManager::new(client.clone(), local.clone(), TransferConfig::default());
    let wake_transfers = wake.clone();
    manager.set_event_callback(move |_| wake_transfers.request_repaint());
    let start_dir = start_dir.map(|dir| expand_home(&dir, &client.home()));
    #[cfg(unix)]
    let (start_dir, initial_remote_listing) = if let Some(folders) = restore {
        let cancelled = || {
            replies.is_closed() || foreground.is_some_and(festerm_sftp::CancelToken::is_cancelled)
        };
        if cancelled() {
            return Err("SFTP reconnect was cancelled".into());
        }
        let listing = client
            .list(
                &folders.remote,
                &festerm_sftp::ListOptions {
                    cancel: foreground.cloned(),
                    ..festerm_sftp::ListOptions::default()
                },
            )
            .map_err(|error| super::files::describe_error(&error))?;
        if cancelled() {
            return Err("SFTP reconnect was cancelled".into());
        }
        folders.validate_local()?;
        (Some(folders.remote.clone()), Some(listing))
    } else {
        (start_dir, None)
    };
    #[cfg(not(unix))]
    let initial_remote_listing = None;
    let remote: Arc<dyn PaneFs> = Arc::new(client);
    let local: Arc<dyn PaneFs> = Arc::new(local);
    Ok(Ready {
        remote_write: true,
        remote,
        local,
        local_root,
        transfers: Arc::new(ManagerTransfers::new(manager)),
        start_dir,
        initial_remote_listing,
    })
}

async fn connect_before_cut<T>(
    foreground: &festerm_sftp::CancelToken,
    replies: &mut UnboundedReceiver<Reply>,
    connect: impl std::future::Future<Output = Result<T, GuiSftpSessionConnectError>>,
) -> Result<T, GuiSftpSessionConnectError> {
    tokio::select! {
        biased;
        _ = foreground.cancelled() => Err(GuiSftpSessionConnectError::Cancelled),
        _ = replies.recv() => Err(GuiSftpSessionConnectError::Cancelled),
        result = connect => result,
    }
}

async fn connect_existing(
    profile: SshConnectionProfile,
    credential: SshAuthentication,
    pin: Option<String>,
) -> Result<festerm_ssh::SftpSession, GuiSftpSessionConnectError> {
    match connect_gui_sftp_session(profile, credential, None, pin).await? {
        GuiSftpSessionConnectOutcome::Connected(session) => Ok(session),
        GuiSftpSessionConnectOutcome::NeedsHostKeyDecision {
            prompt, resolver, ..
        } => {
            let _ = resolver.resolve(&prompt, HostTrustDecision::Reject);
            Err(GuiSftpSessionConnectError::HostKeyRejected)
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sftp_automatic_connect_is_cancelled_by_native_privacy_without_a_frame() {
        let live = crate::SuspensionHandle::default();
        let epoch = live.sftp_view.epoch().unwrap();
        let foreground = live.sftp_view.begin(epoch).unwrap();
        let (_view, mut replies) = unbounded_channel();
        let (arrived, started) = tokio::sync::oneshot::channel();
        let connect = async {
            arrived.send(()).unwrap();
            std::future::pending::<Result<(), GuiSftpSessionConnectError>>().await
        };
        let mut opening = std::pin::pin!(connect_before_cut(&foreground, &mut replies, connect));
        tokio::select! {
            result = &mut opening => panic!("connection settled before privacy cut: {result:?}"),
            result = started => result.unwrap(),
        }
        live.content_lock_callback()();
        assert!(matches!(
            tokio::time::timeout(Duration::from_secs(1), opening)
                .await
                .unwrap(),
            Err(GuiSftpSessionConnectError::Cancelled)
        ));
        assert!(live.sftp_view.begin(epoch).is_none());
    }
}

fn expand_home(dir: &str, home: &str) -> String {
    match dir.strip_prefix('~') {
        Some("") => home.to_owned(),
        Some(rest) if rest.starts_with('/') => format!("{}{rest}", home.trim_end_matches('/')),
        _ => dir.to_owned(),
    }
}

async fn connect_once(
    profile: SshConnectionProfile,
    credential: SshAuthentication,
    pin: Option<String>,
    identity: &HostIdentity,
    sender: &mpsc::Sender<LinkEvent>,
    wake: &egui::Context,
    replies: &mut UnboundedReceiver<Reply>,
) -> Result<festerm_ssh::SftpSession, GuiSftpSessionConnectError> {
    send(sender, wake, LinkEvent::Status("Connecting".to_owned()));
    match connect_gui_sftp_session(profile, credential, None, pin).await? {
        GuiSftpSessionConnectOutcome::Connected(session) => Ok(session),
        GuiSftpSessionConnectOutcome::NeedsHostKeyDecision {
            prompt,
            resolver,
            completion,
        } => {
            send(
                sender,
                wake,
                LinkEvent::HostKey(HostVerification {
                    name: prompt.host().to_owned(),
                    target: format!("{}:{}", prompt.host(), prompt.port()),
                    algorithm: "SHA-256".to_owned(),
                    fingerprint: prompt.sha256_fingerprint().to_owned(),
                    changed_from: prompt.previously_trusted_fingerprint().map(str::to_owned),
                }),
            );
            let trusted = matches!(replies.recv().await, Some(Reply::Host(HostDecision::Trust)))
                && !prompt.is_key_change();
            let decision = if trusted {
                HostTrustDecision::AcceptOnce
            } else {
                HostTrustDecision::Reject
            };
            if resolver.resolve(&prompt, decision).is_err() || !trusted {
                return Err(GuiSftpSessionConnectError::HostKeyRejected);
            }
            send(
                sender,
                wake,
                LinkEvent::Trust(identity.clone(), prompt.sha256_fingerprint().to_owned()),
            );
            completion.wait().await
        }
    }
}
