//! Glue between the shell (tabs, profiles, sheets) and the Files screen.

#[cfg(feature = "live-ssh")]
use super::files::FilesSession;
use super::files::{FilesEvent, Link};
use super::profiles::SftpSpec;
use super::*;

#[cfg(all(feature = "live-ssh", unix))]
#[derive(Default)]
pub(super) struct SftpForeground {
    state: std::sync::Mutex<SftpForegroundState>,
}

#[cfg(all(feature = "live-ssh", unix))]
#[derive(Default)]
struct SftpForegroundState {
    epoch: u64,
    opening: Option<festerm_sftp::CancelToken>,
}

#[cfg(all(feature = "live-ssh", unix))]
impl SftpForeground {
    pub(super) fn epoch(&self) -> Option<u64> {
        self.state.lock().ok().map(|state| state.epoch)
    }

    pub(super) fn begin(&self, epoch: u64) -> Option<festerm_sftp::CancelToken> {
        let mut state = self.state.lock().ok()?;
        if epoch == u64::MAX || state.epoch != epoch {
            return None;
        }
        let token = festerm_sftp::CancelToken::new();
        if let Some(previous) = state.opening.replace(token.clone()) {
            previous.cancel();
        }
        Some(token)
    }

    pub(super) fn invalidate(&self) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.epoch = state.epoch.saturating_add(1);
        if let Some(token) = state.opening.take() {
            token.cancel();
        }
    }
}

/// What the Files screen was opened for, so "Try again" can reconnect.
#[derive(Default)]
pub(super) struct FilesContext {
    #[cfg(all(feature = "live-ssh", unix))]
    pub(super) background_ready: bool,
    pub(super) spec: Option<SftpSpec>,
    #[cfg(feature = "host-clients")]
    pub(super) host: Option<HostFilesTarget>,
    #[cfg(feature = "host-clients")]
    pub(super) host_cancel: Option<std::sync::Arc<tokio_util::sync::CancellationToken>>,
    #[cfg(feature = "host-clients")]
    pub(super) host_idle: Option<std::sync::Arc<super::host_files::idle::Idle>>,
    #[cfg(all(feature = "host-clients", unix))]
    pub(super) host_auto_attempted: bool,
    #[cfg(all(feature = "host-clients", unix))]
    pub(super) host_restore: Option<HostFilesRestore>,
    #[cfg(all(feature = "live-ssh", unix))]
    sftp_pin: Option<String>,
    #[cfg(all(feature = "live-ssh", unix))]
    sftp_resume: u64,
    #[cfg(all(feature = "live-ssh", unix))]
    sftp_reopening: bool,
    /// Opened from a saved SFTP profile rather than from a terminal tab.
    pub(super) only: bool,
}

#[cfg(feature = "host-clients")]
impl Drop for FilesContext {
    fn drop(&mut self) {
        if let Some(idle) = &self.host_idle {
            idle.retire();
        }
    }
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

#[cfg(all(feature = "host-clients", unix))]
#[derive(Clone)]
pub(super) struct HostFilesRestore {
    pub scope: festerm_tunnel_bridge::file_protocol::HostScope,
    pub binding: festerm_tunnel_bridge::file_protocol::RecoveryBinding,
    pub folders: super::files::FilesViewFolders,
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
        #[cfg(unix)]
        {
            self.files_ctx.sftp_pin = request.pin.clone();
            self.files_ctx.sftp_resume = self.lifecycle.get().resumes;
            self.files_ctx.sftp_reopening = false;
        }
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
        #[cfg(unix)]
        {
            self.files_ctx.background_ready = self.shell.background_transfers_enabled
                && super::transfer_queue::background_runtime_supported()
                && spec.profile.is_some()
                && !matches!(spec.auth, festerm_mobile_profiles::SshAuth::Ask)
                && self
                    .profiles
                    .as_ref()
                    .is_some_and(|profiles| self.original_sftp_pin(spec, profiles).is_ok());
        }
        #[cfg(feature = "host-clients")]
        {
            if let Some(cancel) = self.files_ctx.host_cancel.take() {
                cancel.cancel();
            }
            self.files_ctx.host = None;
            self.files_ctx.host_idle = None;
            #[cfg(unix)]
            {
                self.files_ctx.host_restore = None;
            }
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
        if self.files.as_ref().is_some_and(|files| {
            files.transfer_settings_outdated && !files.transfer_settings_reconnect_allowed()
        }) {
            if let Some(files) = self.files.as_mut() {
                files.reconnect_error = Some(
                    "Finish or cancel current transfers and close mutation reviews before reconnecting. Unobserved deletion results must remain visible.".into(),
                );
            }
            return;
        }
        #[cfg(feature = "host-clients")]
        if let Some(target) = self.files_ctx.host.clone() {
            #[cfg(unix)]
            let restore = self.manual_host_files_restore();
            #[cfg(unix)]
            let result = match restore {
                Some(restore) => self.reopen_host_files(target, restore, ctx),
                None => self.open_host_files_target(target, ctx),
            };
            #[cfg(not(unix))]
            let result = self.open_host_files_target(target, ctx);
            if let Err(error) = result {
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
        if self.files.as_ref().is_some_and(|files| {
            files.transfer_settings_outdated && !files.transfer_settings_reconnect_allowed()
        }) {
            return;
        }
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
        #[cfg(all(feature = "host-clients", unix))]
        if self.idle_host_files_awaits_foreground(ctx) || self.poll_idle_host_files(ctx) {
            return;
        }
        #[cfg(all(feature = "live-ssh", unix))]
        self.poll_automatic_files_reconnect(ctx);
        #[cfg(all(feature = "host-clients", unix))]
        let was_ready = self.files.as_ref().is_some_and(|files| files.is_ready());
        let events = match self.files.as_mut() {
            Some(session) => session.poll(ctx),
            None => return,
        };
        self.apply_files_events(events);
        #[cfg(all(feature = "host-clients", unix))]
        if !was_ready && self.files.as_ref().is_some_and(|files| files.is_ready()) {
            self.files_ctx.host_auto_attempted = false;
            self.files_ctx.host_restore = None;
        }
        #[cfg(all(feature = "live-ssh", unix))]
        if self
            .files
            .as_ref()
            .is_some_and(|files| !matches!(files.link, Link::Connecting(_)))
        {
            self.files_ctx.sftp_reopening = false;
        }
        #[cfg(all(feature = "live-ssh", unix))]
        self.prepare_background_queue(ctx);
    }

    #[cfg(all(feature = "host-clients", unix))]
    pub(super) fn native_host_files_foreground(&self, ctx: &egui::Context) -> bool {
        self.lifecycle.get().active
            && ctx.input(|input| input.focused)
            && self
                .lock
                .as_ref()
                .is_some_and(|lock| lock.recording_privacy_generation().is_ok())
    }

    #[cfg(all(feature = "host-clients", unix))]
    pub(super) fn idle_host_files_awaits_foreground(&self, ctx: &egui::Context) -> bool {
        self.files_ctx.host_idle.is_some() && !self.native_host_files_foreground(ctx)
    }

    #[cfg(all(feature = "host-clients", unix))]
    fn idle_host_files_grace(&self, ctx: &egui::Context) -> Option<Option<std::time::Duration>> {
        if !self.native_host_files_foreground(ctx)
            || !self.automatic_files_foreground(ctx)
            || !self.shell.background_transfers_enabled
            || !self.files_ctx.background_ready
            || self.workspace != workspaces::Workspace::Files
            || self.editor.open
            || self.surface != Surface::Terminal
        {
            return None;
        }
        let target = self.files_ctx.host.as_ref()?;
        self.check_saved_host_files_target(target).ok()?;
        let files = self.files.as_ref()?;
        if !files.is_ready()
            || !files.has_background_transfers()
            || !files.automatic_reconnect_allowed()
            || [&files.remote, &files.local]
                .into_iter()
                .any(|pane| pane.as_ref().is_none_or(|pane| pane.loading()))
        {
            return None;
        }
        let (_, binding) = files.transfers.as_ref()?.recovery_scope()?;
        binding?;
        let settings = self.lock.as_ref()?.view().settings;
        Some(if settings.enabled {
            settings.background_grace.duration()
        } else {
            None
        })
    }

    #[cfg(all(feature = "host-clients", unix))]
    pub(super) fn arm_idle_host_files(&self, ctx: &egui::Context) {
        if let Some(idle) = &self.files_ctx.host_idle {
            if let Some(grace) = self.idle_host_files_grace(ctx) {
                idle.arm(grace);
            }
        }
    }

    #[cfg(all(feature = "host-clients", unix))]
    fn poll_idle_host_files(&self, ctx: &egui::Context) -> bool {
        let Some(idle) = &self.files_ctx.host_idle else {
            return false;
        };
        let privacy = &self.sink.live.host;
        let epoch = privacy.epoch();
        // The renderer and the native privacy observer can resume separately.
        // A missing half of the foreground transition leaves the original
        // deadline in force. Only current foreground may validate the view.
        if idle.parked()
            && self.native_host_files_foreground(ctx)
            && self.automatic_files_foreground(ctx)
        {
            let same_root = self
                .files
                .as_ref()
                .and_then(|files| files.view_folders())
                .is_some_and(|folders| {
                    super::sftp_link::documents_path().as_ref() == Some(&folders.local_root)
                        && folders.validate_local().is_ok()
                });
            if same_root
                && self
                    .idle_host_files_grace(ctx)
                    .is_some_and(|grace| grace.is_none_or(|value| !value.is_zero()))
            {
                privacy.validate_idle_files(epoch, idle);
            } else {
                idle.retire();
            }
        }
        idle.waiting()
    }

    #[cfg(all(feature = "live-ssh", unix))]
    fn files_auto_foreground(&self, ctx: &egui::Context) -> bool {
        #[cfg(feature = "host-clients")]
        return self.automatic_files_foreground(ctx);
        #[cfg(not(feature = "host-clients"))]
        {
            self.lifecycle.get().active
                && ctx.input(|input| input.focused)
                && self
                    .lock
                    .as_ref()
                    .is_none_or(|lock| lock.content_available())
        }
    }

    #[cfg(all(feature = "live-ssh", unix))]
    fn poll_automatic_files_reconnect(&mut self, ctx: &egui::Context) {
        let foreground_epoch = self.sink.live.sftp_view.epoch();
        let lifecycle = self.lifecycle.get();
        if self.files_ctx.sftp_reopening {
            if lifecycle.resumes != self.files_ctx.sftp_resume
                || self.workspace != workspaces::Workspace::Files
                || !self.files_auto_foreground(ctx)
                || !self
                    .files_ctx
                    .spec
                    .as_ref()
                    .zip(self.profiles.as_ref())
                    .is_some_and(|(spec, profiles)| self.original_sftp_pin(spec, profiles).is_ok())
            {
                if let Some(files) = self.files.as_mut() {
                    files.cancel_automatic_reconnect();
                }
                self.files_ctx.sftp_reopening = false;
                self.files_ctx.sftp_resume = lifecycle.resumes;
            }
            return;
        }
        if !self.shell.background_transfers_enabled
            || !self.files_ctx.background_ready
            || self.workspace != workspaces::Workspace::Files
        {
            return;
        }
        #[cfg(feature = "host-clients")]
        if let Some(target) = self.files_ctx.host.clone() {
            self.poll_automatic_host_files(target, ctx);
            return;
        }
        if lifecycle.resumes == self.files_ctx.sftp_resume {
            return;
        }
        let Some(spec) = self.files_ctx.spec.clone() else {
            return;
        };
        let Some(files) = self.files.as_ref() else {
            return;
        };
        if !files.automatic_reconnect_allowed() {
            self.files_ctx.sftp_resume = lifecycle.resumes;
            return;
        }
        let Some(folders) = files.view_folders() else {
            return;
        };
        if !self.files_auto_foreground(ctx) {
            return;
        }
        self.files_ctx.sftp_resume = lifecycle.resumes;
        let result = foreground_epoch
            .ok_or_else(|| "SFTP foreground access is unavailable".to_owned())
            .and_then(|epoch| self.reopen_saved_sftp(&spec, folders, epoch, ctx));
        if let Err(error) = result {
            if let Some(files) = self.files.as_mut() {
                files.link = Link::Failed(error);
            }
        }
    }

    #[cfg(all(feature = "host-clients", unix))]
    fn poll_automatic_host_files(&mut self, target: HostFilesTarget, ctx: &egui::Context) {
        if self.files_ctx.host_auto_attempted
            || !self
                .files_ctx
                .host_cancel
                .as_ref()
                .is_some_and(|token| token.is_cancelled())
        {
            return;
        }
        let Some(files) = self.files.as_ref() else {
            return;
        };
        // A cut while a mutation or preview is pending cannot become safe just
        // because the old view later clears its draft during retirement.
        if !files.automatic_reconnect_allowed() {
            self.files_ctx.host_auto_attempted = true;
            return;
        }
        let Some(folders) = files.view_folders() else {
            return;
        };
        let Some((scope, binding)) = files
            .transfers
            .as_ref()
            .and_then(|transfers| transfers.recovery_scope())
        else {
            return;
        };
        if !self.files_auto_foreground(ctx)
            || ((cfg!(any(target_os = "android", target_os = "ios"))
                || self.files_ctx.host_idle.is_some())
                && !self.native_host_files_foreground(ctx))
        {
            return;
        }
        self.files_ctx.host_auto_attempted = true;
        let Some(binding) = binding else {
            self.files_recovery_error(
                "This host requires an explicit Reconnect to reopen Files.".into(),
            );
            return;
        };
        if let Err(error) = self.reopen_host_files(
            target,
            HostFilesRestore {
                scope,
                binding,
                folders,
            },
            ctx,
        ) {
            self.files_recovery_error(error);
        }
    }

    #[cfg(all(feature = "host-clients", unix))]
    fn manual_host_files_restore(&self) -> Option<HostFilesRestore> {
        let files = self.files.as_ref()?;
        // Reconnect after a settings change must open the newly selected
        // transfer mode instead of restoring the previous transport.
        if files.transfer_settings_outdated {
            return None;
        }
        self.files_ctx.host_restore.clone()
    }

    #[cfg(all(feature = "host-clients", unix))]
    pub(super) fn install_host_files_restore(
        &mut self,
        label: String,
        folders: super::files::FilesViewFolders,
        connector: Box<dyn super::files::Connector>,
    ) -> Result<(), String> {
        let old = self.files.as_mut().ok_or("Files view closed")?;
        let mut session = FilesSession::connecting(label, "Dev Tunnels Files".into(), connector);
        session.restoring_view(old, folders);
        self.files = Some(Box::new(session));
        Ok(())
    }

    #[cfg(all(feature = "live-ssh", unix))]
    fn original_sftp_pin(
        &self,
        spec: &SftpSpec,
        profiles: &super::profiles::Profiles,
    ) -> Result<String, String> {
        let id = spec
            .profile
            .as_ref()
            .ok_or("SFTP reconnect requires a saved profile")?;
        let saved = profiles.sftp_spec(id.as_str()).or_else(|| {
            profiles
                .spec(id.as_str())
                .as_ref()
                .map(SftpSpec::from_session)
        });
        if !profiles.durable_credentials()
            || matches!(&spec.auth, festerm_mobile_profiles::SshAuth::Ask)
            || !saved
                .is_some_and(|current| same_target(&current, spec) && current.auth == spec.auth)
        {
            return Err(
                "SFTP credentials or the saved destination changed. Reconnect explicitly.".into(),
            );
        }
        let pin = self
            .files_ctx
            .sftp_pin
            .clone()
            .ok_or("SFTP reconnect requires the original trusted host key")?;
        let identity = festerm_ssh::HostIdentity::new(&spec.host, spec.port)
            .map_err(|_| "Invalid SSH host or port")?;
        if profiles.pinned_fingerprint(&identity).as_ref() != Some(&pin) {
            return Err(
                "The original SFTP host key is no longer trusted. Reconnect explicitly.".into(),
            );
        }
        Ok(pin)
    }

    #[cfg(all(feature = "live-ssh", unix))]
    fn reopen_saved_sftp(
        &mut self,
        spec: &SftpSpec,
        folders: super::files::FilesViewFolders,
        foreground_epoch: u64,
        ctx: &egui::Context,
    ) -> Result<(), String> {
        let profiles = self
            .profiles
            .as_ref()
            .ok_or("Saved profiles are unavailable")?;
        let pin = self.original_sftp_pin(spec, profiles)?;
        let local_root = sftp_link::documents_path().ok_or("App Documents unavailable")?;
        if local_root.as_os_str() != folders.local_root.as_os_str() {
            return Err("The original local Files folder changed".into());
        }
        let request = sftp_link::SftpRequest {
            host: spec.host.clone(),
            port: spec.port,
            username: spec.username.clone(),
            authentication: profiles.authentication(&spec.auth),
            pin: Some(pin),
            start_dir: None,
            local_root,
        };
        let opening = self
            .sink
            .live
            .sftp_view
            .begin(foreground_epoch)
            .ok_or("SFTP reconnect was cancelled")?;
        let old = self.files.as_mut().ok_or("Files view closed")?;
        let connector =
            sftp_link::SftpConnector::start_existing(request, folders.clone(), opening, ctx);
        let mut session =
            FilesSession::connecting(old.title.clone(), old.subtitle.clone(), Box::new(connector));
        session.restoring_view(old, folders);
        self.files = Some(Box::new(session));
        self.files_ctx.sftp_reopening = true;
        Ok(())
    }

    pub(super) fn apply_files_events(&mut self, events: Vec<FilesEvent>) {
        for event in events {
            match event {
                FilesEvent::Trust(identity, fingerprint) => {
                    if let Some(profiles) = self.profiles.as_mut() {
                        if let Err(error) = profiles.trust_host(&identity, &fingerprint) {
                            self.notice = Some(format!("Could not save the host key: {error}"));
                        } else {
                            #[cfg(all(feature = "live-ssh", unix))]
                            if self.files_ctx.spec.as_ref().is_some_and(|spec| {
                                festerm_ssh::HostIdentity::new(&spec.host, spec.port)
                                    .is_ok_and(|expected| expected == identity)
                            }) {
                                self.files_ctx.sftp_pin = Some(fingerprint);
                            }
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
        #[cfg(feature = "host-clients")]
        if self
            .files_ctx
            .host_idle
            .as_ref()
            .is_some_and(|idle| idle.waiting())
        {
            ui.weak("Checking Files connection…");
            return;
        }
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
        #[cfg(all(feature = "host-clients", unix))]
        if self.idle_host_files_awaits_foreground(ctx) {
            return;
        }
        #[cfg(feature = "host-clients")]
        if self
            .files_ctx
            .host_idle
            .as_ref()
            .is_some_and(|idle| idle.waiting())
        {
            return;
        }
        if self.workspace != workspaces::Workspace::Files {
            return;
        }
        #[cfg(all(feature = "live-ssh", unix))]
        if self.files.as_ref().is_some_and(|session| {
            session.transfers_sheet
                && session.has_background_transfers()
                && session.rows.iter().all(|row| row.id >= (1 << 63))
        }) {
            // Background rows already have their own durable actions. Open
            // those directly instead of a second read-only copy of the queue.
            self.files.as_mut().unwrap().transfers_sheet = false;
            self.shell.background_transfers_open = true;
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
                match forms::password_sheet(
                    ctx,
                    bounds,
                    &target,
                    retry,
                    false,
                    &mut session.password,
                ) {
                    forms::PasswordDecision::Submit => session.submit_password(),
                    forms::PasswordDecision::Cancel => session.cancel_connect(),
                    forms::PasswordDecision::None => {}
                }
            }
            Link::Ready if session.conflict().is_some() => {
                files_ui::conflict_sheet(ctx, bounds, session);
            }
            Link::Ready | Link::Connecting(_) | Link::Failed(_)
                if session.transfers_sheet
                    && (session.is_ready() || session.has_background_transfers()) =>
            {
                let _open_background_queue = files_ui::transfers_sheet(ctx, bounds, session);
                #[cfg(all(feature = "live-ssh", unix))]
                if _open_background_queue {
                    self.apply_shell_actions(
                        ctx,
                        vec![shell::ShellAction::OpenBackgroundTransfers],
                    );
                }
            }
            _ => {}
        }
    }
}

fn same_target(left: &SftpSpec, right: &SftpSpec) -> bool {
    left.host == right.host
        && left.port == right.port
        && left.username == right.username
        && left.start_dir == right.start_dir
}

#[cfg(all(test, feature = "live-ssh", unix))]
mod tests {
    use super::*;
    use crate::files_fixture::{FixtureFs, FixtureTransfers};
    use festerm_sftp::PaneKind;
    use std::{cell::Cell, rc::Rc, sync::Arc};

    #[test]
    fn prompted_sftp_keeps_its_foreground_queue_when_background_is_default() {
        let ctx = egui::Context::default();
        let lifecycle = Rc::new(Cell::new(Lifecycle {
            active: true,
            resumes: 1,
            ..Default::default()
        }));
        let mut app = MobileApp::new_terminal(lifecycle);
        app.workspace = workspaces::Workspace::Files;
        app.shell.background_transfers_enabled = true;
        app.files_ctx.background_ready = true;
        app.files_ctx.spec = Some(SftpSpec {
            profile: None,
            name: "Prompted connection".into(),
            host: "example.test".into(),
            port: 22,
            username: "fixture".into(),
            auth: festerm_mobile_profiles::SshAuth::Ask,
            start_dir: None,
        });
        let local = tempfile::tempdir().unwrap();
        let fs = |kind| {
            Arc::new(FixtureFs {
                kind,
                home: "/",
                entries: Vec::new(),
            })
        };
        app.files = Some(Box::new(FilesSession::ready(
            "Prompted connection".into(),
            "SFTP".into(),
            super::super::files::Ready {
                remote: fs(PaneKind::Remote),
                local: fs(PaneKind::Local),
                local_root: local.path().to_owned(),
                transfers: Arc::new(FixtureTransfers::new(Vec::new())),
                start_dir: None,
                initial_remote_listing: None,
                remote_write: true,
            },
            &ctx,
        )));
        app.prepare_background_queue(&ctx);
        app.poll_automatic_files_reconnect(&ctx);
        let files = app.files.as_ref().unwrap();
        assert!(files.is_ready());
        assert!(files.transfers.is_some());
        assert!(files.background.is_none());
        assert!(!files.transfer_settings_outdated);
        assert!(!app.files_ctx.background_ready);
    }

    #[test]
    fn files_transfers_reaches_shared_resume_with_foreground_rows_and_a_retired_link() {
        use crate::transfer_jobs::{
            DownloadCheckpoint, JobUpdate, LocalIdentity, LocalStage, PauseReason,
            TransferDirection, TransferJobs, TransferTarget,
        };
        use crate::transfer_owner::{AttemptContext, AttemptFailure, JobEngine, TransferOwner};
        use egui_kittest::{kittest::Queryable, Harness};

        struct IdleEngine;
        impl JobEngine for IdleEngine {
            fn run(
                &self,
                _: &crate::transfer_jobs::TransferRecipe,
                _: &AttemptContext,
            ) -> Result<(), AttemptFailure> {
                panic!("Opening the queue must not start a transfer");
            }
        }

        let ctx = egui::Context::default();
        let directory = tempfile::tempdir().unwrap();
        let documents = directory.path().join("Documents");
        std::fs::create_dir(&documents).unwrap();
        let mut app = MobileApp::new_terminal(Rc::new(Cell::new(Lifecycle::default())));
        app.workspace = workspaces::Workspace::Files;
        app.shell.background_transfers_enabled = true;
        let mut jobs = TransferJobs::open(directory.path()).unwrap();
        let target = TransferTarget::Sftp {
            profile: None,
            host: "example.test".into(),
            port: 22,
            username: "fixture".into(),
            auth: festerm_mobile_profiles::SshAuth::Ask,
            pin: format!("SHA256:{}", "A".repeat(43)),
        };
        let binding =
            crate::transfer_local::capture(&documents, TransferDirection::Download, "").unwrap();
        let paused = crate::transfer_jobs::TransferRecipe {
            connection_label: "SFTP".into(),
            target: target.clone(),
            direction: TransferDirection::Download,
            source: "/paused.txt".into(),
            destination: String::new(),
            source_label: "/paused.txt".into(),
            destination_label: "Documents".into(),
            final_name: "paused.txt".into(),
            source_size: Some(4),
            local_root: binding.root,
            local_parent: binding.parent,
            local_source: binding.source,
        };
        let queued = crate::transfer_jobs::TransferRecipe {
            source: "/queued.txt".into(),
            source_label: "/queued.txt".into(),
            final_name: "queued.txt".into(),
            ..paused.clone()
        };
        let ids = jobs.admit(vec![paused, queued]).unwrap();
        let attempt = jobs.start(&ids[0]).unwrap();
        jobs.update(&attempt, JobUpdate::BeginStage).unwrap();
        let name = format!(
            ".festerm-{}.part",
            festerm_mobile_profiles::ProfileId::generate()
        );
        let partial = documents.join(&name);
        std::fs::write(&partial, b"ab").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o600)).unwrap();
        let file = std::fs::File::open(&partial).unwrap();
        let stage = LocalStage {
            name,
            identity: LocalIdentity::capture(&file).unwrap(),
        };
        jobs.update(&attempt, JobUpdate::LocalStage(stage.clone()))
            .unwrap();
        jobs.update(&attempt, JobUpdate::Streaming).unwrap();
        use sha2::Digest;
        jobs.update(
            &attempt,
            JobUpdate::DownloadPrefix(DownloadCheckpoint {
                stage,
                offset: 2,
                total: 4,
                modified: None,
                prefix_sha256: sha2::Sha256::digest(b"ab").into(),
            }),
        )
        .unwrap();
        jobs.update(&attempt, JobUpdate::Pause(PauseReason::SystemStopped))
            .unwrap();
        let owner = Arc::new(TransferOwner::new(
            jobs,
            app.sink.live.transfer_time.clone(),
            Arc::new(IdleEngine),
            documents.clone(),
        ));
        app.background_transfers = Some(owner.clone());
        let fs = |kind, home| {
            Arc::new(FixtureFs {
                kind,
                home,
                entries: Vec::new(),
            })
        };
        let mut foreground = crate::files_fixture::transfer_rows(false).remove(0);
        foreground.name = "foreground.txt".into();
        foreground.state = crate::files::RowState::Active;
        foreground.conflict = None;
        let mut session = FilesSession::ready(
            "Files".into(),
            "SFTP".into(),
            crate::files::Ready {
                remote: fs(PaneKind::Remote, "/"),
                local: fs(PaneKind::Local, "."),
                local_root: documents.clone(),
                transfers: Arc::new(FixtureTransfers::new(vec![foreground])),
                start_dir: Some("/selected-folder".into()),
                initial_remote_listing: None,
                remote_write: true,
            },
            &ctx,
        );
        session.background = Some(crate::transfer_queue::BackgroundQueue {
            owner,
            connection_label: "SFTP".into(),
            target,
            documents,
            wake: ctx.clone(),
        });
        app.files = Some(Box::new(session));
        let mut harness = Harness::builder()
            .with_size(egui::vec2(375.0, 853.0))
            .build_ui_state(
                |ui, app: &mut MobileApp| {
                    ui.set_style(crate::mobile_style(ui.style()));
                    let bounds = ui.max_rect();
                    app.files.as_mut().unwrap().poll(ui.ctx());
                    app.show_files_body(ui);
                    app.show_files_sheets(ui.ctx(), bounds);
                    app.show_background_transfers(ui.ctx(), bounds);
                },
                app,
            );
        let last_step = if cfg!(feature = "host-clients") { 3 } else { 2 };
        for reconnect_step in 0..=last_step {
            if reconnect_step == 1 {
                #[cfg(feature = "host-clients")]
                {
                    use festerm_tunnel_bridge::file_protocol::{HostScope, RecoveryBinding};
                    let app = harness.state_mut();
                    let folders = app.files.as_ref().unwrap().view_folders().unwrap();
                    assert_eq!(folders.remote, "/selected-folder");
                    app.files_ctx.host_restore = Some(HostFilesRestore {
                        scope: HostScope {
                            host: Default::default(),
                            installation: Default::default(),
                            epoch: "1".into(),
                        },
                        binding: RecoveryBinding::try_from(
                            "0123456789ab4def8123456789abcdef".to_owned(),
                        )
                        .unwrap(),
                        folders: folders.clone(),
                    });
                    app.install_host_files_restore(
                        "Files".into(),
                        folders,
                        Box::new(crate::files::NoConnector),
                    )
                    .unwrap();
                    assert!(app.files.as_ref().unwrap().transfers.is_none());
                }
                #[cfg(not(feature = "host-clients"))]
                {
                    let slot = &mut harness.state_mut().files;
                    let old = slot.as_mut().unwrap();
                    let folders = old.view_folders().unwrap();
                    let mut restoring = FilesSession::connecting(
                        old.title.clone(),
                        old.subtitle.clone(),
                        Box::new(crate::files::NoConnector),
                    );
                    restoring.restoring_view(old, folders);
                    assert!(restoring.transfers.is_none());
                    *slot = Some(Box::new(restoring));
                }
            } else if reconnect_step == 2 {
                harness
                    .state_mut()
                    .files
                    .as_mut()
                    .unwrap()
                    .cancel_automatic_reconnect();
            }
            #[cfg(feature = "host-clients")]
            if reconnect_step == 3 {
                let app = harness.state_mut();
                assert!(matches!(app.files.as_ref().unwrap().link, Link::Failed(_)));
                let old = app.files_ctx.host_restore.as_ref().unwrap();
                let restore = app.manual_host_files_restore().unwrap();
                assert_eq!(restore.folders.remote, "/selected-folder");
                assert_eq!(restore.folders.local, old.folders.local);
                assert_eq!(restore.folders.local_root, old.folders.local_root);
                assert_eq!(restore.scope, old.scope);
                assert_eq!(restore.binding, old.binding);
                app.install_host_files_restore(
                    "Files".into(),
                    restore.folders,
                    Box::new(crate::files::NoConnector),
                )
                .unwrap();
            }
            harness.run_steps(5);
            harness.get_by_label("Transfers").click();
            harness.run_steps(5);
            if reconnect_step == 0 {
                harness.get_by_label("foreground.txt");
                assert_eq!(harness.get_all_by_label("Cancel transfer").count(), 2);
            }
            if reconnect_step == 1 {
                let owner = harness.state().background_transfers.clone().unwrap();
                assert!(harness.state().shell.background_transfers_open);
                harness.get_all_by_label("Cancel").next().unwrap().click();
                harness.run_steps(5);
                assert!(owner.rows().iter().any(|row| {
                    row.name == "queued.txt" && row.state == crate::files::RowState::Cancelled
                }));
                harness.get_by_label("Clear finished").click();
                harness.run_steps(5);
                assert!(owner.rows().iter().all(|row| row.name != "queued.txt"));
            }
            harness.get_by_label("paused.txt");
            if !harness.state().shell.background_transfers_open {
                harness.get_by_label("Background transfers").click();
                harness.run_steps(5);
            }
            assert!(harness.state().shell.background_transfers_open);
            assert!(!harness.state().files.as_ref().unwrap().transfers_sheet);
            harness.get_by_label("Resume");
            harness.get_by_label("2 B of 4 B");
            assert!(harness.query_by_label("foreground.txt").is_none());
            harness.get_by_label("Done").click();
            harness.run_steps(5);
        }
        // A background-only queue must expose Resume on the first Transfers
        // tap, including after a failed reconnect. A rejected local authority
        // check must explain itself in that same sheet, never behind it.
        {
            let app = harness.state_mut();
            let files = app.files.as_mut().unwrap();
            files.transfers = None;
            files.rows.retain(|row| row.id >= (1 << 63));
        }
        harness.get_by_label("Transfers").click();
        harness.run_steps(5);
        assert!(harness.state().shell.background_transfers_open);
        assert!(!harness.state().files.as_ref().unwrap().transfers_sheet);
        harness.get_by_label("Resume");
        std::fs::rename(
            directory.path().join("Documents"),
            directory.path().join("old-Documents"),
        )
        .unwrap();
        std::fs::create_dir(directory.path().join("Documents")).unwrap();
        harness.get_by_label("Resume").click();
        harness.run_steps(5);
        harness
            .get_by_label("The source or folder changed. Start a new transfer after reviewing it.");
        assert!(harness.state().notice.is_none());
        harness.get_by_label("Resume");
        harness.get_by_label("Done").click();
        harness.run_steps(5);
        harness.get_by_label("Transfers").click();
        harness.run_steps(5);
        assert!(harness
            .query_by_label(
                "The source or folder changed. Start a new transfer after reviewing it."
            )
            .is_none());
        harness.get_by_label("Resume");
        harness.get_by_label("Done").click();
        harness.run_steps(5);
        #[cfg(feature = "host-clients")]
        {
            use festerm_mobile_profiles::{AccountProvider, ProfileId, SecretRef, TunnelAccount};
            use festerm_tunnel_bridge::owner_auth::PinnedHost;
            let app = harness.state_mut();
            assert!(app.files_ctx.host_restore.is_some());
            // The explicit open clears the old folders even when the new
            // target cannot pass local preflight. No connector is started.
            assert!(app
                .open_host_files_target(
                    HostFilesTarget {
                        account: TunnelAccount {
                            id: "different-account".into(),
                            provider: AccountProvider::Github,
                            account_id: 1,
                            login: "fixture".into(),
                            credential: SecretRef::parse(ProfileId::generate().as_str()).unwrap(),
                        },
                        locator: "different-host".into(),
                        label: "Different host".into(),
                        expected: crate::host_files_profiles::FilesHostIdentity {
                            host: PinnedHost {
                                host: Default::default(),
                                host_key_fingerprint: format!("SHA256:{}", "a".repeat(43)),
                            },
                            installation: Default::default(),
                            principal: Default::default(),
                        },
                        profile: None,
                        profile_name_hint: None,
                    },
                    &ctx,
                )
                .is_err());
            assert!(app.files_ctx.host_restore.is_none());
        }
    }

    #[test]
    fn sftp_automatic_reconnect_preserves_manual_path_after_one_resume_refusal() {
        let ctx = egui::Context::default();
        ctx.begin_pass(egui::RawInput {
            focused: true,
            ..Default::default()
        });
        let lifecycle = Rc::new(Cell::new(Lifecycle {
            active: true,
            resumes: 1,
            ..Default::default()
        }));
        let mut app = MobileApp::new_terminal(lifecycle);
        app.lock = None;
        app.profiles = None;
        app.workspace = workspaces::Workspace::Files;
        app.shell.background_transfers_enabled = true;
        app.files_ctx.background_ready = true;
        app.files_ctx.spec = Some(SftpSpec {
            profile: None,
            name: "Original SFTP".into(),
            host: "example.test".into(),
            port: 22,
            username: "fixture".into(),
            auth: festerm_mobile_profiles::SshAuth::Ask,
            start_dir: None,
        });
        let local = tempfile::tempdir().unwrap();
        let fs = |kind, home| {
            Arc::new(FixtureFs {
                kind,
                home,
                entries: Vec::new(),
            })
        };
        app.files = Some(Box::new(FilesSession::ready(
            "Original SFTP".into(),
            "SFTP".into(),
            super::super::files::Ready {
                remote: fs(PaneKind::Remote, "/existing"),
                local: fs(PaneKind::Local, "."),
                local_root: local.path().to_owned(),
                transfers: Arc::new(FixtureTransfers::new(Vec::new())),
                start_dir: None,
                initial_remote_listing: None,
                remote_write: true,
            },
            &ctx,
        )));
        app.poll_files(&ctx);
        let session = app.files.as_mut().unwrap();
        assert_eq!(
            session.link,
            Link::Failed("Saved profiles are unavailable".into())
        );
        assert_eq!(session.view_folders().unwrap().remote, "/existing");
        assert_eq!(app.files_ctx.sftp_resume, 1);
        session.link = Link::Failed("Retained failure".into());
        app.poll_files(&ctx);
        assert_eq!(
            app.files.as_ref().unwrap().link,
            Link::Failed("Retained failure".into())
        );
        ctx.end_pass().textures_delta.clear();
    }
}
