//! Glue between the shell (tabs, profiles, sheets) and the Files screen.

#[cfg(feature = "live-ssh")]
use super::files::FilesSession;
use super::files::{FilesEvent, Link};
use super::profiles::SftpSpec;
use super::*;

/// What the Files screen was opened for, so "Try again" can reconnect.
#[derive(Default)]
pub(super) struct FilesContext {
    spec: Option<SftpSpec>,
    #[cfg(feature = "host-clients")]
    pub(super) host: Option<HostFilesTarget>,
    #[cfg(feature = "host-clients")]
    pub(super) host_cancel: Option<std::sync::Arc<tokio_util::sync::CancellationToken>>,
    /// Opened from a saved SFTP profile rather than from a terminal tab.
    pub(super) only: bool,
}

#[cfg(feature = "host-clients")]
#[derive(Clone)]
pub(super) struct HostFilesTarget {
    pub(super) account: festerm_mobile_profiles::TunnelAccount,
    pub(super) locator: String,
    pub(super) label: String,
    pub(super) expected: super::host_files_profiles::FilesHostIdentity,
    pub(super) profile: Option<String>,
    pub(super) profile_name_hint: Option<String>,
}

impl MobileApp {
    /// Files for the active terminal's host.
    pub(super) fn open_files_for_active(&mut self, ctx: &egui::Context) {
        let Some(spec) = self.active_spec().map(SftpSpec::from_session) else {
            return;
        };
        self.open_files(spec, false, ctx);
    }

    pub(super) fn open_files(&mut self, spec: SftpSpec, only: bool, ctx: &egui::Context) {
        let same = self.files.as_ref().is_some_and(|session| {
            !matches!(session.link, Link::Failed(_))
                && self
                    .files_ctx
                    .spec
                    .as_ref()
                    .is_some_and(|open| same_target(open, &spec))
        });
        if !same {
            self.files = None;
            if let Err(error) = self.start_files(&spec, ctx) {
                self.notice = Some(error);
                return;
            }
        }
        self.files_ctx.only = only;
        if only {
            self.park_active();
            self.surface = Surface::Terminal;
        }
        self.switch_workspace(workspaces::Workspace::Files);
    }

    #[cfg(feature = "live-ssh")]
    fn start_files(&mut self, spec: &SftpSpec, ctx: &egui::Context) -> Result<(), String> {
        let profiles = self
            .profiles
            .as_mut()
            .ok_or_else(|| "Saved profiles are unavailable".to_owned())?;
        let identity = festerm_ssh::HostIdentity::new(&spec.host, spec.port)
            .map_err(|_| "Invalid SSH host or port".to_owned())?;
        let local_root =
            sftp_link::documents_dir().ok_or_else(|| "App storage is unavailable".to_owned())?;
        let request = sftp_link::SftpRequest {
            host: spec.host.clone(),
            port: spec.port,
            username: spec.username.clone(),
            authentication: profiles.authentication(&spec.auth),
            pin: profiles.pinned_fingerprint(&identity),
            start_dir: spec.start_dir.clone(),
            local_root,
        };
        if let Some(id) = spec.profile.as_ref() {
            profiles.mark_used(id.as_str());
        }
        let connector = sftp_link::SftpConnector::start(request, ctx);
        self.files = Some(Box::new(FilesSession::connecting(
            spec.name.clone(),
            format!("SFTP · {}@{}", spec.username, spec.host),
            Box::new(connector),
        )));
        self.files_ctx.spec = Some(spec.clone());
        #[cfg(feature = "host-clients")]
        {
            self.files_ctx.host = None;
        }
        Ok(())
    }

    #[cfg(not(feature = "live-ssh"))]
    fn start_files(&mut self, _spec: &SftpSpec, _ctx: &egui::Context) -> Result<(), String> {
        Err("Files are not available in this build".to_owned())
    }

    pub(super) fn close_files(&mut self) {
        #[cfg(feature = "host-clients")]
        if let Some(cancel) = self.files_ctx.host_cancel.take() {
            cancel.cancel();
        }
        self.files = None;
        self.files_ctx = FilesContext::default();
        self.markdown = None;
    }

    pub(super) fn retry_files(&mut self, ctx: &egui::Context) {
        #[cfg(feature = "host-clients")]
        if let Some(target) = self.files_ctx.host.clone() {
            if let Err(error) = self.open_host_files_target(target, ctx) {
                self.files_recovery_error(error);
            }
            return;
        }
        let Some(spec) = self.files_ctx.spec.clone() else {
            return;
        };
        self.files = None;
        if let Err(error) = self.start_files(&spec, ctx) {
            self.notice = Some(error);
        }
    }

    #[cfg(feature = "host-clients")]
    fn choose_files_location(&mut self, ctx: &egui::Context) {
        let Some(target) = self.files_ctx.host.clone() else {
            return;
        };
        if let Err(error) = self.open_host_files_target_with_navigation(
            target,
            festerm_tunnel_bridge::file_client::NavigationPreference::ChooseLocation,
            ctx,
        ) {
            self.files_recovery_error(error);
        }
    }

    #[cfg(feature = "host-clients")]
    fn files_recovery_error(&mut self, error: String) {
        if let Some(session) = self.files.as_mut() {
            // The Files workspace does not render the Profiles notice. Keep
            // its target and uncertain operations, and show the refusal here.
            session.reconnect_error = Some(error);
        } else {
            self.notice = Some(error);
        }
    }

    #[cfg(not(feature = "host-clients"))]
    fn choose_files_location(&mut self, _: &egui::Context) {}

    /// Pumps the Files session once per frame and applies what it reports.
    pub(super) fn poll_files(&mut self, ctx: &egui::Context) {
        let events = match self.files.as_mut() {
            Some(session) => session.poll(ctx),
            None => return,
        };
        self.apply_files_events(events);
    }

    pub(super) fn apply_files_events(&mut self, events: Vec<FilesEvent>) {
        for event in events {
            match event {
                FilesEvent::Trust(identity, fingerprint) => {
                    if let Some(profiles) = self.profiles.as_mut() {
                        if let Err(error) = profiles.trust_host(&identity, &fingerprint) {
                            self.notice = Some(format!("Could not save the host key: {error}"));
                        }
                    }
                }
                FilesEvent::OpenMarkdown {
                    name,
                    location,
                    text,
                } => match workspaces::MarkdownWorkspace::from_text(&name, &location, &text) {
                    Ok(markdown) => {
                        self.markdown = Some(markdown);
                        self.switch_workspace(workspaces::Workspace::Markdown);
                    }
                    Err(error) => {
                        if let Some(session) = self.files.as_mut() {
                            session.notice = Some(error);
                        }
                    }
                },
            }
        }
    }

    pub(super) fn show_files_body(&mut self, ui: &mut egui::Ui) {
        let Some(session) = self.files.as_mut() else {
            ui.add_space(theme::space::XL);
            ui.vertical_centered(|ui| ui.weak("No file session is open"));
            return;
        };
        #[cfg(feature = "host-clients")]
        let can_choose_location = self.files_ctx.host.is_some();
        #[cfg(not(feature = "host-clients"))]
        let can_choose_location = false;
        let outcome = files_ui::show_with_location_choice(ui, session, can_choose_location);
        let ctx = ui.ctx().clone();
        if outcome.retry {
            self.retry_files(&ctx);
        }
        if outcome.choose_location {
            self.choose_files_location(&ctx);
        }
        self.apply_files_events(outcome.events);
    }

    pub(super) fn files_heading(&self) -> (String, String) {
        match (self.workspace, &self.files, &self.markdown) {
            (workspaces::Workspace::Markdown, _, Some(markdown)) => {
                (markdown.name().to_owned(), "Markdown preview".to_owned())
            }
            (_, Some(session), _) => (session.title.clone(), session.subtitle.clone()),
            _ => ("Files".to_owned(), String::new()),
        }
    }

    /// Link and transfer sheets for the Files screen.
    pub(super) fn show_files_sheets(&mut self, ctx: &egui::Context, bounds: egui::Rect) {
        if self.workspace != workspaces::Workspace::Files {
            return;
        }
        let Some(session) = self.files.as_mut() else {
            return;
        };
        #[cfg(feature = "host-clients")]
        if session.deletion.is_some() {
            return;
        }
        match session.link.clone() {
            Link::HostKey(model) => {
                if let Some(decision) = forms::host_verification_sheet(ctx, bounds, &model) {
                    session.resolve_host(decision);
                }
            }
            Link::Password { target, retry } => {
                match forms::password_sheet(ctx, bounds, &target, retry, &mut session.password) {
                    forms::PasswordDecision::Submit => session.submit_password(),
                    forms::PasswordDecision::Cancel => session.cancel_connect(),
                    forms::PasswordDecision::None => {}
                }
            }
            Link::Ready => {
                if session.conflict().is_some() {
                    files_ui::conflict_sheet(ctx, bounds, session);
                } else if session.transfers_sheet {
                    files_ui::transfers_sheet(ctx, bounds, session);
                }
            }
            Link::Connecting(_) | Link::Failed(_) => {}
        }
    }
}

fn same_target(left: &SftpSpec, right: &SftpSpec) -> bool {
    left.host == right.host
        && left.port == right.port
        && left.username == right.username
        && left.start_dir == right.start_dir
}
