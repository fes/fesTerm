//! Explicit Files actions enter the background queue. Preview does not.
use super::{transfer_jobs::*, transfer_owner::TransferOwner};
use std::{path::PathBuf, sync::Arc};

pub(super) fn background_runtime_supported() -> bool {
    cfg!(test)
        || !matches!(
            festerm_ios_window::BackgroundTransferTask::capability(),
            festerm_ios_window::BackgroundTransferCapability::Unsupported
        )
}

pub(super) struct BackgroundQueue {
    pub owner: Arc<TransferOwner>,
    pub connection_label: String,
    pub target: TransferTarget,
    pub documents: PathBuf,
    pub wake: eframe::egui::Context,
}

impl BackgroundQueue {
    pub fn recipe(
        &self,
        direction: festerm_sftp::Direction,
        source: &str,
        destination: &str,
        size: Option<u64>,
        source_label: String,
        destination_label: String,
    ) -> Result<TransferRecipe, String> {
        let direction = TransferDirection::from(direction);
        let relative = if direction == TransferDirection::Upload {
            source
        } else {
            destination
        };
        let binding = super::transfer_local::capture(&self.documents, direction, relative)
            .map_err(|_| "Could not retain the selected local file or folder")?;
        let final_name = if direction == TransferDirection::Download {
            festerm_sftp::path::file_name_remote(source)
        } else {
            festerm_sftp::path::local_components(source).and_then(|parts| {
                parts
                    .last()
                    .map(|name| (*name).to_owned())
                    .ok_or_else(|| festerm_sftp::SftpError::InvalidPath("Missing file name".into()))
            })
        }
        .map_err(|_| "The selected file name is invalid")?;
        Ok(TransferRecipe {
            connection_label: self.connection_label.clone(),
            target: self.target.clone(),
            direction,
            source: source.into(),
            destination: destination.into(),
            source_label,
            destination_label,
            final_name,
            local_root: binding.root,
            local_parent: binding.parent,
            local_source: binding.source,
            source_size: binding.source.map(|source| source.size).or(size),
        })
    }
}

struct Engines {
    sftp: super::transfer_sftp::SftpJobs,
    #[cfg(feature = "host-clients")]
    host: Option<super::host_files::background::HostJobs>,
}

impl super::transfer_owner::JobEngine for Engines {
    fn run(
        &self,
        recipe: &TransferRecipe,
        context: &super::transfer_owner::AttemptContext,
    ) -> Result<(), super::transfer_owner::AttemptFailure> {
        #[cfg(feature = "host-clients")]
        use super::transfer_owner::AttemptFailure;
        match &recipe.target {
            TransferTarget::Sftp { .. } => self.sftp.run(recipe, context),
            #[cfg(feature = "host-clients")]
            TransferTarget::Host { .. } => self
                .host
                .as_ref()
                .ok_or(AttemptFailure::Authority)?
                .run(recipe, context),
        }
    }
}

impl super::MobileApp {
    pub(super) fn ensure_background_owner(
        &mut self,
        ctx: &eframe::egui::Context,
    ) -> Result<Arc<TransferOwner>, String> {
        if let Some(owner) = self.background_transfers.as_ref() {
            return Ok(owner.clone());
        }
        #[cfg(feature = "host-clients")]
        let client = self.tunnel_client();
        let profiles = self
            .profiles
            .as_ref()
            .ok_or("Saved device settings are unavailable")?;
        let documents = super::sftp_link::documents_dir().ok_or("App Documents is unavailable")?;
        if !profiles.durable_credentials() {
            return Err("Background transfers require secure device storage".into());
        }
        #[cfg(feature = "host-clients")]
        let host = if let Some(client) = client {
            use festerm_tunnel_bridge::host_client::ordinary::OrdinaryKeyIndex;
            #[cfg(any(target_os = "ios", target_os = "android"))]
            let index = OrdinaryKeyIndex::in_native_app_sandbox(
                super::host_clients::native_host_approval_root(
                    #[cfg(target_os = "ios")]
                    profiles.transfer_directory(),
                )?,
            );
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            let index = OrdinaryKeyIndex::in_app_sandbox(profiles.transfer_directory())
                .map_err(|_| "Protected storage is unavailable")?;
            Some(super::host_files::background::HostJobs {
                client,
                store: profiles.store_handle(),
                index,
                budgets: self.hosts.background_budgets(),
                documents: documents.clone(),
            })
        } else {
            None
        };
        let engines = Engines {
            sftp: super::transfer_sftp::SftpJobs {
                store: profiles.store_handle(),
                documents: documents.clone(),
            },
            #[cfg(feature = "host-clients")]
            host,
        };
        let (owner, created) = TransferOwner::open_process(
            profiles.transfer_directory(),
            self.sink.live.transfer_time.clone(),
            Arc::new(engines),
            documents,
            ctx,
        )?;
        self.background_transfers = Some(owner.clone());
        if created && self.shell.background_transfers_enabled {
            owner.recover(ctx)?;
        }
        Ok(owner)
    }

    pub(super) fn prepare_background_queue(&mut self, ctx: &eframe::egui::Context) {
        if !self.shell.background_transfers_enabled
            || !self.files_ctx.background_ready
            || self
                .files
                .as_ref()
                .is_some_and(|files| files.transfer_settings_outdated)
            || !self
                .files
                .as_ref()
                .is_some_and(|files| files.is_ready() && files.background.is_none())
        {
            return;
        }
        let target = self.background_target();
        let Some(target) = target else {
            // Prompted credentials cannot be recovered by a background job.
            // The existing SFTP connection still owns its foreground queue.
            if self.files_ctx.spec.is_some() {
                self.files_ctx.background_ready = false;
                return;
            }
            #[cfg(feature = "host-clients")]
            if self
                .files
                .as_ref()
                .and_then(|files| files.transfers.as_ref())
                .and_then(|transfers| transfers.recovery_scope())
                .is_some_and(|(_, binding)| binding.is_none())
            {
                self.files_ctx.background_ready = false;
                return;
            }
            if let Some(files) = self.files.as_mut() {
                files.transfer_settings_outdated = true;
                files.notice = Some("Background transfers need saved credentials and a trusted host. Save this connection or turn off Background transfers, then reopen Files.".into());
            }
            return;
        };
        let result = self.ensure_background_owner(ctx);
        if let Some(files) = self.files.as_mut() {
            match result {
                Ok(owner) => {
                    if let Some(documents) = super::sftp_link::documents_dir() {
                        files.background = Some(BackgroundQueue {
                            owner,
                            connection_label: festerm_sftp::path::display_name(&files.title),
                            target,
                            documents,
                            wake: ctx.clone(),
                        });
                    }
                }
                Err(error) => {
                    files.notice = Some(error);
                    files.transfer_settings_outdated = true;
                }
            }
        }
    }

    fn background_target(&self) -> Option<TransferTarget> {
        #[cfg(feature = "host-clients")]
        if let Some(target) = self.files_ctx.host.as_ref() {
            let (scope, recovery_binding) =
                self.files.as_ref()?.transfers.as_ref()?.recovery_scope()?;
            let recovery_binding = Some(recovery_binding?);
            return Some(TransferTarget::Host {
                account: target.account.clone(),
                destination: festerm_mobile_profiles::DevTunnelFilesProfile {
                    account: target.account.id.clone(),
                    locator: target.locator.clone(),
                    host_id: target.expected.host.host.to_string(),
                    host_key_fingerprint: target.expected.host.host_key_fingerprint.clone(),
                    installation: target.expected.installation.to_string(),
                    principal: target.expected.principal.to_string(),
                },
                scope,
                recovery_binding,
            });
        }
        let spec = self.files_ctx.spec.as_ref()?;
        if matches!(spec.auth, festerm_mobile_profiles::SshAuth::Ask) {
            return None;
        }
        let identity = festerm_ssh::HostIdentity::new(&spec.host, spec.port).ok()?;
        let pin = self.profiles.as_ref()?.pinned_fingerprint(&identity)?;
        Some(TransferTarget::Sftp {
            profile: spec.profile.clone(),
            host: spec.host.clone(),
            port: spec.port,
            username: spec.username.clone(),
            auth: spec.auth.clone(),
            pin,
        })
    }

    pub(super) fn show_background_transfers(
        &mut self,
        ctx: &eframe::egui::Context,
        bounds: eframe::egui::Rect,
    ) {
        if !self.shell.background_transfers_open {
            return;
        }
        let owner = match self.ensure_background_owner(ctx) {
            Ok(owner) => owner,
            Err(error) => {
                self.notice = Some(error);
                self.shell.background_transfers_open = false;
                return;
            }
        };
        let mut close = false;
        let mut resume = None;
        let action_error_id = eframe::egui::Id::new("background-transfer-action-error");
        let mut action_error = ctx.data(|data| data.get_temp::<String>(action_error_id));
        let outcome = super::widgets::bottom_sheet(ctx, "background-transfers", bounds, |ui| {
            use super::widgets::{button, card, footnote, sheet_title, ButtonKind};
            close |= sheet_title(ui, "Background transfers", Some("Done"));
            let rows = owner.rows();
            if rows.is_empty() {
                action_error = None;
            }
            if let Some(error) = action_error.as_deref() {
                footnote(ui, error);
            }
            if let Some(status) = owner.clear_status().message() {
                footnote(ui, status);
            }
            if rows.is_empty() {
                footnote(ui, "Background uploads and downloads appear here.");
            }
            for row in rows.into_iter().rev() {
                card(ui, |ui| {
                    eframe::egui::Frame::new()
                        .inner_margin(eframe::egui::Margin::same(super::theme::space::MD as i8))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = super::theme::space::SM;
                            ui.label(&row.name);
                            ui.add(
                                eframe::egui::Label::new(
                                    eframe::egui::RichText::new(&row.target).weak(),
                                )
                                .truncate(),
                            );
                            ui.weak(match row.state {
                                super::files::RowState::Queued => "Queued",
                                super::files::RowState::Active => "Transferring",
                                super::files::RowState::Done => "Done",
                                super::files::RowState::Cancelled => "Cancelled",
                                _ => "Needs attention",
                            });
                            if let Some(error) = row.error.as_ref() {
                                footnote(ui, error);
                            }
                            let (can_resume, can_cancel) = owner.row_actions(row.id);
                            let recovery_label = owner.recovery_action_label(row.id);
                            if row.state == super::files::RowState::Active
                                || (can_resume && recovery_label == "Resume")
                            {
                                let bar = match row.total {
                                    Some(total) => eframe::egui::ProgressBar::new(if total == 0 {
                                        0.0
                                    } else {
                                        (row.done as f32 / total as f32).clamp(0.0, 1.0)
                                    })
                                    .text(format!(
                                        "{} of {}",
                                        super::files::format_size(row.done),
                                        super::files::format_size(total)
                                    )),
                                    None => eframe::egui::ProgressBar::new(0.0).animate(true).text(
                                        format!(
                                            "{} transferred",
                                            super::files::format_size(row.done)
                                        ),
                                    ),
                                };
                                ui.add(bar);
                            }
                            let buttons = usize::from(can_resume) + usize::from(can_cancel);
                            let gap = super::theme::space::SM;
                            let width = ((ui.available_width()
                                - gap * buttons.saturating_sub(1) as f32)
                                / buttons.max(1) as f32)
                                .max(1.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                if can_resume
                                    && super::widgets::button_sized(
                                        ui,
                                        ButtonKind::Secondary,
                                        recovery_label,
                                        self.shell.background_transfers_enabled,
                                        eframe::egui::vec2(width, 44.0),
                                    )
                                    .clicked()
                                {
                                    resume = Some(row.id);
                                }
                                if can_cancel
                                    && super::widgets::button_sized(
                                        ui,
                                        ButtonKind::Secondary,
                                        "Cancel",
                                        true,
                                        eframe::egui::vec2(width, 44.0),
                                    )
                                    .clicked()
                                {
                                    owner.cancel_row(row.id);
                                }
                            });
                        });
                });
            }
            if button(ui, ButtonKind::Secondary, "Clear finished", true).clicked() {
                action_error = None;
                let _ = owner.clear_finished();
            }
        });
        if let Some(row) = resume {
            action_error = owner.resume_row(row, ctx).err();
            if action_error.is_some() {
                super::widgets::reset_bottom_sheet_scroll(ctx, "background-transfers");
            }
        }
        ctx.data_mut(|data| {
            if let Some(error) = action_error {
                data.insert_temp(action_error_id, error);
            } else {
                data.remove::<String>(action_error_id);
            }
        });
        if close || outcome.dismissed {
            self.shell.background_transfers_open = false;
            ctx.data_mut(|data| data.remove::<String>(action_error_id));
        }
    }
}
