use super::*;
use crate::screens::{settings_note, settings_toggle_row_enabled};
use festerm_ui_egui::{
    controls::{action_button, action_button_enabled, select, ActionButtonRole},
    theme,
};

pub(crate) fn show(
    ui: &mut egui::Ui,
    view: &View,
    share_targets: &[ShareTarget],
) -> Option<Action> {
    ui.spacing_mut().interact_size.y = ui.spacing().interact_size.y.max(24.0);
    let mut action = None;
    // Presentation only: reveal each newly opened installation review once.
    // One fixed entry is not consent or operation state; closing clears it.
    let identity = match (&view.scope, view.review) {
        (Scope::Absent, Some(Operation::Enable)) => Some((Operation::Enable, None)),
        (Scope::Present(snapshot), Some(operation)) => Some((
            operation,
            Some((snapshot.installation.clone(), snapshot.epoch)),
        )),
        (_, Some(Operation::RecoverProfileMetadata)) => Some((
            Operation::RecoverProfileMetadata,
            Some(("profile-metadata".into(), view.metadata_review_generation)),
        )),
        _ => None,
    };
    let reveal_review = ui.data_mut(|data| {
        let key = ui.id().with("host_review_reveal");
        let previous = data
            .get_temp::<Option<(Operation, Option<(String, u64)>)>>(key)
            .flatten();
        let reveal = identity.is_some() && previous != identity;
        data.insert_temp(key, identity);
        reveal
    });
    let mut requested = view
        .access_requested
        .unwrap_or_else(|| view.access_enabled());
    if settings_toggle_row_enabled(
        ui,
        "Allow remote access to this computer",
        "Connect to shared sessions on this computer.",
        requested,
        !view.busy || requested,
    ) {
        requested = !requested;
        action = Some(Action::RequestAccess(requested));
    }
    settings_note(ui, &view.draft.friendly_name);
    ui.add_enabled_ui(
        !view.busy && view.review.is_none() && view.repair_status != Some(RepairStatus::Restarting),
        |ui| {
            if action_button(ui, ActionButtonRole::Accent, "Diagnose & repair").clicked() {
                action = Some(Action::DiagnoseAndRepair);
            }
        },
    );
    if let Some(status) = view.repair_status {
        ui.label(status.label());
    }
    let cleanup_pending =
        matches!(&view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::CleanupPending);
    if cleanup_pending {
        settings_note(ui, "Saved local profiles cannot start while host cleanup is pending. Remote access stays off.");
        if view.can_review_cleanup_restore()
            && view.review.is_none()
            && !view.busy
            && action_button(ui, ActionButtonRole::Accent, "Review restore…").clicked()
        {
            action = Some(Action::Review(Operation::RestoreHost));
        }
        if view.cleanup_verified_for_manual_review {
            settings_note(ui, "Open Cloud cleanup / Recovery below for the last authenticated receipt. Verify the current account and tunnel there before any provider action.");
        }
        if view.review.is_none()
            && !view.busy
            && !view
                .failure
                .is_some_and(|failure| !failure.cleanup_retryable())
            && action_button(ui, ActionButtonRole::Secondary, "Review cleanup…").clicked()
        {
            action = Some(Action::Review(Operation::Uninstall));
        }
    }
    if let Some(failure) = view.failure {
        ui.colored_label(theme::STATUS_ERROR, failure.notice());
        if failure == Failure::Maintenance(MaintenanceIssue::Interrupted) {
            settings_note(
                ui,
                "Signing in again does not clear this request; it is not replayed automatically.",
            );
        }
        if view.repair_status.is_none()
            && !view.busy
            && !cleanup_pending
            && !matches!(failure, Failure::Maintenance(_))
        {
            let (label, next) = match failure {
                Failure::Observation { .. }
                | Failure::NativeObservationUnqualified
                | Failure::RefreshFirst
                | Failure::ScopeChanged
                | Failure::NativeTimeout
                | Failure::Timeout
                | Failure::Reconciliation
                | Failure::CloudUncertain
                | Failure::PrivateStorage
                | Failure::UpdateIncomplete => ("Refresh status", Action::Refresh),
                _ if requested => ("Retry enabling access", Action::RetryAutomatic),
                _ => ("Retry turning off access", Action::RetryAutomatic),
            };
            if action_button(ui, ActionButtonRole::Secondary, label).clicked() {
                action = Some(next);
            }
        }
    } else if view.cancelling {
        ui.label("Stopping remote access…");
    } else if view.busy {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(
                if matches!(
                    view.repair_status,
                    Some(
                        RepairStatus::Checking
                            | RepairStatus::Restarting
                            | RepairStatus::Cleaning
                            | RepairStatus::Restoring
                    )
                ) {
                    match view.repair_status {
                        Some(RepairStatus::Cleaning) => "Retrying cleanup for this exact host…",
                        Some(RepairStatus::Restoring) => "Restoring the Windows task…",
                        _ => "Running repair checks…",
                    }
                } else if requested {
                    "Setting up remote access…"
                } else {
                    "Turning off remote access…"
                },
            );
        });
    } else if requested && view.repair_status.is_none() {
        ui.label(
            if view.accounts.is_empty() && view.bound_account().is_none() {
                "Sign in to finish enabling access"
            } else if matches!(&view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Provisioned) {
                view.enabled_status()
            } else {
                "Setting up remote access…"
            },
        );
    } else if !requested && matches!(view.repair_status, None | Some(RepairStatus::Off)) {
        settings_note(
            ui,
            "Turn on to make chosen sessions available to your GitHub account.",
        );
    }
    if let Some(code) = &view.device_code {
        ui.monospace(code.0.as_str());
        match view.device_copied {
            Some(true) => {
                ui.label("Code copied. Paste it into GitHub.");
            }
            Some(false) => {
                ui.colored_label(
                    theme::STATUS_ERROR,
                    "Could not copy code. Copy it here or try again.",
                );
            }
            None => {
                ui.label("Enter this code on GitHub.");
            }
        }
        if view.device_opened == Some(false) {
            ui.colored_label(theme::STATUS_ERROR, "Could not open browser. Try again.");
        }
        ui.horizontal(|ui| {
            if action_button(ui, ActionButtonRole::Secondary, "Copy again").clicked() {
                action = Some(Action::CopySignInCode);
            }
            if action_button(ui, ActionButtonRole::Secondary, "Open browser").clicked() {
                action = Some(Action::OpenSignInBrowser);
            }
        });
    }
    let mut draft = view.draft.clone();
    ui.add_enabled_ui(!view.busy, |ui| {
        if requested {
            let bound = view.bound_account();
            let selected = view.accounts.iter().find(|account| {
                account.account_id.to_string() == draft.account
            });
            if let Some(account) = selected {
                settings_note(ui, &format!("Signed in as @{}", account.login));
            }
            if bound.is_none() && view.accounts.len() > 1 {
                ui.label("GitHub account");
                let combo = egui::ComboBox::from_id_salt("local_host_github_account")
                    .selected_text(selected.map(|account| format!("@{}", account.login))
                        .unwrap_or_else(|| "Choose an account".into()));
                select(ui, combo, |ui| {
                        for account in &view.accounts {
                            if account.account_id == 0 { continue; }
                            ui.selectable_value(&mut draft.account, account.account_id.to_string(),
                                format!("@{}", account.login));
                        }
                    });
            }
            if view.accounts.is_empty() && view.device_code.is_none()
                && action_button(ui, ActionButtonRole::Secondary, "Sign in with GitHub").clicked() {
                action = Some(Action::SignInAccount);
            }
            ui.add_space(6.0);
            ui.strong("Shared sessions");
            if share_targets.is_empty() {
                settings_note(ui, "Open a running session to manage remote access.");
            } else {
                ui.collapsing("Choose a running session", |ui| {
                    for target in share_targets {
                        if action_button(ui, ActionButtonRole::Secondary,
                            target.profile.as_deref().unwrap_or(&target.identity.name)).clicked()
                        {
                            action = Some(Action::ReviewShare(target.clone()));
                        }
                    }
                });
            }
            ui.collapsing("Remote permissions", |ui| {
            if settings_toggle_row_enabled(
                ui,
                "Allow connections through my GitHub account",
                "Signed-in clients can discover this host and open shared sessions without device pairing.",
                draft.ordinary_access == OrdinaryAccess::ProviderOwner,
                true,
            ) {
                draft.ordinary_access = match draft.ordinary_access {
                    OrdinaryAccess::OwnerOnly => OrdinaryAccess::ProviderOwner,
                    OrdinaryAccess::ProviderOwner => OrdinaryAccess::OwnerOnly,
                };
            }
            if settings_toggle_row_enabled(
                ui,
                "Allow remote clients to create shell sessions",
                "Off by default. Existing shared sessions remain accessible.",
                draft.allow_creation,
                true,
            ) {
                draft.allow_creation = !draft.allow_creation;
            }
            if settings_toggle_row_enabled(
                ui,
                "Allow remote clients to terminate sessions",
                "Off by default. Each termination requires confirmation. Closing a tab only disconnects it.",
                draft.allow_session_termination,
                true,
            ) {
                draft.allow_session_termination = !draft.allow_session_termination;
            }
            ui.add_space(6.0);
            if settings_toggle_row_enabled(ui,
                "Allow remote file access",
                "Off by default. Share files separately from shell sessions.",
                draft.files.enabled,
                draft.ordinary_access == OrdinaryAccess::ProviderOwner || draft.files.enabled,
            ) { draft.files.enabled = !draft.files.enabled; }
            if draft.files.enabled {
                ui.scope(|ui| {
                    ui.label("Allowed locations");
                    let mut roots = draft.files.allowed_locations().to_vec();
                    let mut roots_changed = false;
                    let mut remove = None;
                    let can_remove = roots.len() > 1;
                    for (index, root) in roots.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            let mut text = root.to_string_lossy().into_owned();
                            if ui.add(egui::TextEdit::singleline(&mut text)
                                .char_limit(4096)
                                .hint_text("Absolute folder path")).changed()
                            {
                                *root = text.into();
                                roots_changed = true;
                            }
                            if action_button_enabled(ui, can_remove, ActionButtonRole::Secondary, "Remove").clicked() {
                                remove = Some(index);
                            }
                        });
                    }
                    if let Some(index) = remove {
                        roots.remove(index);
                        roots_changed = true;
                        if draft.files.start_root == Some(index) {
                            draft.files.start_root = None;
                        } else if let Some(start) = draft.files.start_root.as_mut() {
                            if *start > index {
                                *start -= 1;
                            }
                        }
                    }
                    if action_button_enabled(ui, roots.len() < festerm_tunnel_bridge::file_protocol::LOCATION_LIMIT, ActionButtonRole::Secondary, "Add location").clicked() {
                        roots.push(PathBuf::new());
                        roots_changed = true;
                    }
                    let start_label = ui.label("Start in (optional)");
                    ui.add(egui::TextEdit::singleline(&mut draft.files.start_in)
                        .char_limit(4096)
                        .hint_text("Absolute path or ~"))
                        .labelled_by(start_label.id);
                    if roots.len() > 1 {
                        let default = if draft.files.start_in.is_empty() {
                            "Choose a location when opening"
                        } else {
                            "Use the matching allowed location"
                        };
                        let selected = draft.files.start_root
                            .and_then(|index| roots.get(index))
                            .map_or_else(|| default.into(), |root| {
                                festerm_sftp::path::display_name(&root.to_string_lossy())
                            });
                        let combo = egui::ComboBox::from_id_salt("host-files-start-location")
                            .selected_text(selected);
                        select(ui, combo, |ui| {
                                ui.selectable_value(&mut draft.files.start_root, None, default);
                                for (index, root) in roots.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut draft.files.start_root,
                                        Some(index),
                                        festerm_sftp::path::display_name(&root.to_string_lossy()),
                                    );
                                }
                            });
                    }
                    if roots_changed {
                        // Editing Start alone preserves existing singleton read rules.
                        draft.files.root = roots[0].clone();
                        draft.files.locations = Some(roots);
                    }
                    ui.radio_value(&mut draft.files.write, false, "Read only — browse and download");
                    ui.radio_value(&mut draft.files.write, true, "Read and write — upload and create folders");
                    if settings_toggle_row_enabled(ui,
                        "Allow deleting files and empty folders",
                        "Off by default. Permanent deletion requires a fresh client review.",
                        draft.files.delete, draft.files.write || draft.files.delete,
                    ) { draft.files.delete = !draft.files.delete; }
                    if draft.files.delete && !draft.files.write {
                        settings_note(ui, "Turn deleting off before choosing read-only access.");
                    }
                });
                settings_note(ui, "Start in changes where Files opens. Use an absolute path inside an allowed location or ~ for this computer’s account home folder.");
                if draft.ordinary_access != OrdinaryAccess::ProviderOwner {
                    settings_note(ui, "Folder access requires account-based connections. Turn folder access off or enable account-based connections explicitly.");
                } else if !draft.files.root.is_absolute() {
                    settings_note(ui, "Enter an absolute local folder path to apply file access.");
                }
            }
            if matches!(&view.scope, Scope::Present(snapshot)
                if !draft.settings().is_ok_and(|settings| settings == snapshot.settings))
                && action_button_enabled(ui, draft.valid_files(), ActionButtonRole::Accent, "Apply settings").clicked()
            {
                action = Some(Action::ApplySettings);
            }
            });
        }
        ui.collapsing("Details", |ui| {
    if matches!(&view.scope, Scope::Present(snapshot) if snapshot.binding.is_some() && snapshot.phase != Phase::Removed)
    {
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "Host components: {} → {}",
                view.release
                    .as_ref()
                    .map(|release| release.recorded_version.as_str())
                    .unwrap_or("unavailable"),
                festerm_host_setup::VERSION
            ));
            ui.add_enabled_ui(!view.busy && view.update_eligible(), |ui| {
                if action_button(ui, ActionButtonRole::Secondary, "Update host…").clicked() {
                    action = Some(Action::Review(Operation::Update));
                }
            });
        });
        let prerequisite = if !matches!(&view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Disabled)
        {
            view.release
                .as_ref()
                .filter(|release| release.update_available(festerm_host_setup::VERSION))
                .map(|_| "Disable remote access before updating the host.")
        } else if let Some(release) = &view.release {
            match release.replacement.as_ref() {
                Some(update)
                    if matches!(
                        update.state,
                        festerm_host_setup::services::ReplacementState::Prepared
                            | festerm_host_setup::services::ReplacementState::Applying
                    ) =>
                {
                    Some(if update.to_version == festerm_host_setup::VERSION {
                        "Resume the interrupted update with its original signed bundle."
                    } else {
                        "Finish the pending update using its original app version and signed bundle."
                    })
                }
                Some(update)
                    if update.state
                        == festerm_host_setup::services::ReplacementState::Committed =>
                {
                    Some("Remote access is disabled. Enable it separately when ready.")
                }
                _ => None,
            }
        } else {
            Some("Refresh local status or review Recovery before updating.")
        };
        if let Some(prerequisite) = prerequisite {
            settings_note(ui, prerequisite);
        }
    }

        if view.failure.is_some()
            && matches!(&view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Disabled)
        {
            settings_note(ui, "After completing interrupted setup or update recovery, keep access off to discard only the automatic maintenance request. Existing sessions and native recovery records remain intact.");
            if action_button(ui, ActionButtonRole::Secondary, "Keep access off").clicked() {
                action = Some(Action::AbandonMaintenance);
            }
        }
        field(ui, "Name shown on other devices", &mut draft.friendly_name);
        if settings_toggle_row_enabled(
            ui,
            "Start remote access when I sign in",
            "Starts after you sign in to this computer.",
            draft.startup_at_sign_in,
            true,
        ) {
            draft.startup_at_sign_in = !draft.startup_at_sign_in;
        }
        ui.collapsing("Technical details", |ui| {
            if let Some(failure) = view.failure {
                if let Some(detail) = failure.observation_detail() {
                    ui.small(detail);
                }
                settings_note(ui, failure.message());
            }
            diagnostics::show(ui, view.diagnostic, &view.runtime_history);
            ui.label(view.observation_label());
            if let Some(update) = view.release.as_ref().and_then(|release| release.replacement.as_ref()) {
                let state = match update.state {
                    festerm_host_setup::services::ReplacementState::Prepared => "ready to apply",
                    festerm_host_setup::services::ReplacementState::Applying => "incomplete; retry the same update",
                    festerm_host_setup::services::ReplacementState::Committed => "completed",
                    festerm_host_setup::services::ReplacementState::Aborted => "aborted; review Recovery",
                };
                ui.label(format!("Update {} → {}: {state}", update.from_version, update.to_version));
            }
            ui.label(format!(
                "Official host bundle · {} · {} / {}",
                festerm_host_setup::VERSION, std::env::consts::OS, std::env::consts::ARCH
            ));
            settings_note(ui, view.bundle_status.label());
            settings_note(ui, if draft.manual_bundle {
                "Setup verifies the signed bundle selected in Advanced."
            } else {
                "Setup downloads and verifies the signed host bundle for this app version."
            });
            if let Scope::Present(snapshot) = &view.scope {
                ui.monospace(format!("Installation {} · epoch {} · {:?}",
                    snapshot.installation, snapshot.epoch, snapshot.phase));
            }
            if let Some(process) = &view.process {
                settings_note(ui, &format!("Host process: {process}. This does not confirm remote connections work."));
            }
        });
        if view.metadata_recovery_available() {
            ui.collapsing("Advanced · saved profile recovery", |ui| {
                settings_note(ui, "Review saved profile records when first-time setup cannot open protected storage. Recovery keeps remote access off.");
                match view.metadata_recovery {
                    MetadataRecoveryState::Eligible(count) => { ui.label(format!("{count} saved profile records can be recovered.")); }
                    MetadataRecoveryState::Pending(count) => { ui.label(format!("A previous recovery for {count} profile records needs review.")); }
                    MetadataRecoveryState::Checking => { ui.label("Checking saved profile records…"); }
                    MetadataRecoveryState::Incomplete => { ui.label("Recovery is incomplete or unconfirmed. Check again before continuing."); }
                    MetadataRecoveryState::Busy => { ui.label("The saved records are in use. Check again after the current operation finishes."); }
                    MetadataRecoveryState::Refused => { ui.label("Safe profile-only recovery is unavailable. Existing files were kept."); }
                    MetadataRecoveryState::NoEffect => { ui.label("This request made no changes."); }
                    MetadataRecoveryState::Recovered => { ui.label("Profile records recovered. Remote access is off."); }
                    MetadataRecoveryState::AlreadyCompleted => { ui.label("Recovery is already complete. Refresh local status to review this host."); }
                    MetadataRecoveryState::Hidden => {}
                }
                let label = if view.metadata_recovery == MetadataRecoveryState::Hidden { "Review saved profiles…" } else { "Check saved profiles again" };
                if action_button(ui, ActionButtonRole::Secondary, label).clicked() { action = Some(Action::InspectProfileMetadata); }
                if matches!(view.metadata_recovery, MetadataRecoveryState::Eligible(_) | MetadataRecoveryState::Pending(_))
                    && action_button(ui, ActionButtonRole::Secondary, "Review recovery…").clicked()
                { action = Some(Action::ReviewProfileMetadata); }
            });
        }
        ui.collapsing("Advanced · explicit signed local bundle", |ui| {
            ui.checkbox(&mut draft.manual_bundle, "Use manually selected signed files instead of official acquisition");
            settings_note(ui, "An explicit alternative, never a download, sign-in or vault failure fallback.");
            ui.add_enabled_ui(draft.manual_bundle, |ui| {
                field(ui, "Manifest · absolute path", &mut draft.manifest);
                field(ui, "Signature · absolute path", &mut draft.signature);
                field(ui, "Archive · absolute path", &mut draft.archive);
            });
        });
        // Each recovery action gets its own row. At native DPI, a wrapped
        // horizontal row can leave only a few pixels for the final button,
        // turning its label into a column of single characters.
        ui.vertical(|ui| {
            if action_button(ui, ActionButtonRole::Secondary, "Refresh local status").clicked() {
                action = Some(Action::Refresh);
            }
            if view.bound_enable_discard.is_some()
                && action_button(ui, ActionButtonRole::Secondary, "Review interrupted setup…").clicked()
            {
                action = Some(Action::Review(Operation::DiscardBoundEnable));
            }
            for (operation, label) in [
                (Operation::Enable, "Review Enable…"),
                (Operation::ObserveNative, "Observe native process…"),
                (Operation::InspectOwner, "Review native owner context…"),
                (Operation::Reconcile, "Review interrupted setup recovery…"),
                (Operation::Start, "Review Start…"),
                (Operation::Disable, "Review Disable…"),
                (Operation::Uninstall, "Review Uninstall / retry cleanup…"),
            ] {
                let role = if matches!(operation, Operation::Disable | Operation::Uninstall) {
                    ActionButtonRole::DangerOutline
                } else {
                    ActionButtonRole::Secondary
                };
                if action_button(ui, role, label).clicked() {
                    action = Some(Action::Review(operation));
                }
            }
        });
        if matches!(&view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Provisioned) {
            ui.collapsing("Advanced · manually pair an owner device", |ui| {
                settings_note(ui, "Optional administrative pairing. Normal account-based connections do not require these details or a separate device approval.");
                if action_button(ui, ActionButtonRole::Secondary, "Get host approval details…").clicked() {
                    action = Some(Action::Review(Operation::InspectOwner));
                }
                if let Some(binding) = &view.owner_binding {
                    ui.horizontal_wrapped(|ui| {
                        if action_button(ui, ActionButtonRole::Secondary, "Copy host details").clicked() {
                            ui.ctx().copy_text(binding.clone());
                        }
                        if let Ok(owner) = serde_json::from_str::<festerm_tunnel_bridge::owner_auth::OwnerBinding>(binding) {
                            if action_button(ui, ActionButtonRole::Secondary, "Copy host fingerprint").clicked() {
                                ui.ctx().copy_text(owner.host.host_key_fingerprint);
                            }
                        }
                    });
                    ui.collapsing("Public owner binding for independent client review", |ui| {
                        ui.monospace(binding);
                    });
                }
                ui.strong("Approve a client");
                settings_note(ui, "Get the host details first. Then copy the public key and fingerprint shown on the connecting device.");
                field(ui, "Owner public key · 64 hex characters", &mut draft.owner_public_key);
                field(ui, "Independently confirmed owner fingerprint", &mut draft.owner_fingerprint);
                ui.checkbox(&mut draft.approve_creation, "Also approve creation for this owner key");
                if action_button(ui, ActionButtonRole::Secondary, "Review owner approval…").clicked() {
                    action = Some(Action::Review(Operation::ApproveOwner));
                }
            });
        }
        });
        // Retained exact-session recovery remains available even while access is off.
        if view.share_review.is_some() || view.sharing.is_some() {
            if let Some(next) = sharing_review(ui, view) {
                action = Some(next);
            }
        }
        if let Some(operation) = view.review {
            let review = ui.group(|ui| {
                let (title, confirm_label) = if operation == Operation::RecoverProfileMetadata && matches!(view.metadata_recovery, MetadataRecoveryState::Pending(_)) {
                    ("Resume profile recovery?", "Resume recovery")
                } else { confirmation_labels(operation, &draft, cleanup_pending) };
                if matches!(operation, Operation::ApplyAccess(_)) { ui.heading(title); }
                else { ui.strong(title); }
                if operation == Operation::Reconcile {
                    settings_note(ui, "Recovery can retire an unsupported request only after verifying that its cloud host is absent. Review Enable again afterward.");
                }
                if operation == Operation::DiscardBoundEnable {
                    if let Scope::Present(snapshot) = &view.scope {
                        ui.label(format!("Retained host: {}", snapshot.settings.friendly_name));
                        if let Some(binding) = &snapshot.binding {
                            ui.label(format!("Retained account: {}", binding.account));
                        }
                    }
                    settings_note(ui, "Keep remote access off and preserve this host and its sessions. This clears the interrupted setup; it does not stop the host or check its cloud status. Review Disable next, then Enable to sign in again.");
                }
                match operation {
                    Operation::RecoverProfileMetadata => {
                        if let MetadataRecoveryState::Eligible(count) | MetadataRecoveryState::Pending(count) = view.metadata_recovery { ui.label(format!("Keep {count} saved profile records.")); }
                        ui.label("Profile names and commands will be kept. Their sharing will be turned off.");
                        ui.label("Remote access will stay off. Choose On separately when you are ready.");
                        settings_note(ui, "This does not start, stop or replace any session.");
                    }
                    Operation::Enable | Operation::ApplyAccess(true) => {
                        if operation == Operation::ApplyAccess(true) {
                            ui.label("Remote access will pause while fesTerm checks for updates. Your running shells stay open. You may need to sign in again.");
                        }
                        ui.label(format!("Host: {}", draft.friendly_name));
                        let account = view.accounts.iter()
                            .find(|account| account.account_id.to_string() == draft.account)
                            .map(|account| format!("GitHub account: @{}", account.login))
                            .unwrap_or_else(|| {
                                let id = view.bound_account().unwrap_or(draft.account.as_str());
                                if id.is_empty() { "GitHub account: choose an account".into() }
                                else { format!("GitHub account ID: {id}") }
                            });
                        ui.label(account);
                        ui.label(if draft.allow_creation {
                            "Create additional shells: On"
                        } else {
                            "Create additional shells: Off"
                        });
                        ui.label(if draft.allow_session_termination {
                            "Terminate remote sessions: On — confirm each session"
                        } else { "Terminate remote sessions: Off" });
                        if draft.files.enabled {
                            for root in draft.files.allowed_locations() {
                                ui.label(format!("Allowed location: {}", festerm_sftp::path::display_name(&root.to_string_lossy())));
                            }
                            show_files_start_review(ui, &draft.files);
                            ui.label(if draft.files.write {
                                "File permissions: Read and write — upload and create folders"
                            } else { "File permissions: Read only — browse and download" });
                            ui.label(if draft.files.delete {
                                "Delete files and empty folders: On — permanent, reviewed individually"
                            } else { "Delete files and empty folders: Off" });
                            if draft.files.locations.is_some() {
                                settings_note(ui, "Clients authorized through this host’s GitHub account can browse and download supported files this computer’s account can read inside the allowed locations. Write and Delete have stricter folder checks. Shared shells retain this computer’s account permissions.");
                            } else {
                                settings_note(ui, "Clients authorized through this host's GitHub account can access this folder. The folder restriction applies to file transfers, not shared shells.");
                            }
                        } else { ui.label("Remote file access: Off"); }
                        ui.label(if draft.startup_at_sign_in {
                            "Start automatically at sign-in: On"
                        } else {
                            "Start automatically at sign-in: Off"
                        });
                        if operation != Operation::ApplyAccess(true) || draft.manual_bundle {
                        ui.label(if draft.manual_bundle {
                            "Use the signed host component selected in Advanced."
                        } else {
                            "Set up fesTerm's signed host component for your user on this computer."
                        });
                        }
                        if operation == Operation::Enable {
                            ui.label("You may need to sign in. fesTerm may create a Dev Tunnel. You choose which sessions to share after setup.");
                        }
                        match draft.ordinary_access {
                            OrdinaryAccess::ProviderOwner => {
                                if operation == Operation::ApplyAccess(true) {
                                    ui.label("People with access to this GitHub account or a valid tunnel credential can open shared sessions. They can run commands as your user on this computer.");
                                } else {
                                ui.label("Enable and start listening now. Starting automatically at OS sign-in remains a separate preference.");
                                ui.label("Allow clients signed in to this host's GitHub account to list and open shared sessions without device pairing.");
                                ui.label("A shared shell runs as your user on this computer and has that user's file and command permissions. Anyone holding a valid tunnel connection credential can obtain this access. New shells require the separate creation setting.");
                                }
                            }
                            OrdinaryAccess::OwnerOnly => {
                                ui.label("Account-based connections are disabled. Only separately paired owner devices can connect.");
                            }
                        }
                        if operation == Operation::ApplyAccess(true) {
                            repair_review_summary(ui, view, &draft, true);
                        }
                    }
                    Operation::ObserveNative => {
                        ui.label("Check whether the host process is running. This does not start or stop it.");
                        settings_note(ui, "A running process does not guarantee that a remote connection will work.");
                    }
                    Operation::ApproveOwner => {
                        ui.label("Approve this exact public key/fingerprint and selected permissions? Native vault errors never select file storage.");
                        settings_note(ui, "Cancelling in-flight permission work fences this host; persistent shells remain untouched.");
                    }
                    Operation::ApplyAccess(false) => {
                        ui.label("Turn access off and update existing signed components if needed. Access stays off; host identity and existing shells are preserved. Edited permissions are not applied.");
                        repair_review_summary(ui, view, &draft, false);
                    }
                    Operation::Update => {
                        let from = view.release.as_ref().map(|release| release.from_version()).unwrap_or("unavailable");
                        ui.label(format!("Update host components: {from} → {}", festerm_host_setup::VERSION));
                        ui.label("Remote access must be off. The host stays disabled after updating; enable access separately when you are ready.");
                        ui.label("Keep the host identity, account, sharing and existing durable shells. Edited preferences are not applied by this update.");
                        ui.label(if draft.manual_bundle { "Verify the original signed bundle selected in Advanced." } else { "Download and verify the exact signed host bundle for this app version." });
                        settings_note(ui, "An interrupted update keeps its original operation and target; retrying cannot select a replacement intent.");
                    }
                    Operation::Disable => {
                        ui.label("Revoke first, drain host leases and stop remote exposure. Persistent shells are NOT stopped or restarted.");
                    }
                    Operation::RestoreHost => {
                        if let Scope::Present(snapshot) = &view.scope {
                            ui.label(format!("Host: {}", snapshot.settings.friendly_name));
                        }
                        if let Some(context) = &view.cleanup {
                            ui.label(format!("GitHub account ID: {}", context.account_id));
                            ui.label(format!("Dev Tunnel: {} / {}", context.cluster, context.tunnel_id));
                        }
                        ui.label("Cancel pending removal only if fesTerm verifies the original tunnel and can rebuild the missing Windows task using this version's signed host components.");
                        ui.label("The existing tunnel, saved profiles, and running shells are kept. Nothing is deleted or started.");
                        settings_note(ui, "Remote access stays off. Retry your saved local profiles after the restore. Turning access on requires a separate Enable action.");
                    }
                    Operation::Uninstall => {
                        if cleanup_pending {
                            ui.label("Retry cleanup for this exact host. Its native registration may already be removed; retry checks it without reinstalling.");
                            ui.label("If the recorded cloud tunnel still exists, it is not deleted automatically. Review it independently with the provider; only authenticated absence can mark the host removed.");
                            ui.label("Remote access stays off. Saved local profiles cannot start while cleanup is pending; existing shells are not stopped.");
                        } else {
                            ui.label("Fence and remove only this exact native registration. Cloud cleanup can remain pending and require independent manual provider review. No unconditional DELETE is issued.");
                        }
                    }
                    Operation::Share(_) => {
                        ui.label("Use the exact-session sharing review below. This installation review cannot authorize sharing.");
                    }
                    _ => {
                        ui.label("A running process or successful command is not proof of endpoint readiness.");
                    }
                }
                let footer = ui.horizontal(|ui| {
                    let role = if matches!(operation, Operation::Disable | Operation::Uninstall) {
                        ActionButtonRole::DangerOutline
                    } else {
                        ActionButtonRole::Accent
                    };
                    if action_button(ui, role, confirm_label).clicked() {
                        action = Some(Action::Confirm);
                    }
                    let cancel = action_button(ui, ActionButtonRole::Secondary, if operation == Operation::RecoverProfileMetadata { "Cancel" } else { "Not now" });
                    if reveal_review { cancel.request_focus(); }
                    if cancel.clicked() {
                        action = Some(Action::Dismiss);
                    }
                });
                footer.response
            });
            if reveal_review {
                if matches!(operation, Operation::Enable | Operation::ApplyAccess(true)) {
                    // Enable's consent summary can exceed the viewport. Reveal
                    // its explicit actions rather than centering a too-tall group.
                    review.inner.scroll_to_me(Some(egui::Align::Center));
                } else {
                    review.response.scroll_to_me(Some(egui::Align::Center));
                }
            }
        }
    });
    if view.review == Some(Operation::RecoverProfileMetadata)
        && ui.input(|input| input.key_pressed(egui::Key::Escape))
    {
        action = Some(Action::Dismiss);
    }
    if draft != view.draft {
        action = Some(Action::Edit(draft));
    }
    if (view.busy || view.repair_status == Some(RepairStatus::Restarting))
        && action_button(ui, ActionButtonRole::Secondary, "Cancel operation").clicked()
    {
        action = Some(Action::Cancel);
    }
    if view.cancelling {
        ui.label("Canceling. Please wait before starting another operation.");
    }
    if view.cleanup.is_some()
        || matches!(&view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::CleanupPending)
    {
        ui.collapsing("Cloud cleanup / Recovery", |ui| {
            cleanup(ui, view);
        });
    }
    action
}

fn show_files_start_review(ui: &mut egui::Ui, files: &FileAccessDraft) {
    if !files.start_in.is_empty() {
        ui.label(format!(
            "Start in: {}",
            festerm_sftp::path::display_name(&files.start_in)
        ));
    }
    match files.start_location_index() {
        Ok(Some(index)) => {
            let root = festerm_sftp::path::display_name(
                &files.allowed_locations()[index].to_string_lossy(),
            );
            if files.start_in.is_empty() {
                ui.label(format!("Start in: {root}"));
            }
            ui.label(format!("Up stops at: {root}"));
        }
        Ok(None) => {
            ui.label("Start in: Choose a location when opening");
            ui.label("Up stops at the location you choose.");
        }
        Err(_) if files.uses_account_home() => {
            ui.label("Up stops at the allowed location containing the resolved home path.");
        }
        Err(_) => {
            ui.label("Choose the allowed location for this starting path.");
        }
    }
}

pub(crate) fn show_session_sharing(
    ui: &mut egui::Ui,
    view: &View,
    target: Option<&ShareTarget>,
) -> Option<Action> {
    let mut scoped = view.clone();
    scoped.share_review = view
        .share_review
        .clone()
        .filter(|review| Some(review) == target);
    scoped.sharing = view
        .sharing
        .clone()
        .filter(|sharing| Some(&sharing.target) == target);
    // A private catalog preference does not suppress errors from an explicit
    // exact-session operation. Keep them scoped to the matching review/status.
    if scoped.share_review.is_some() || scoped.sharing.is_some() {
        if let Some(failure) = scoped.failure {
            ui.colored_label(theme::STATUS_ERROR, failure.notice());
        }
    }
    let mut action = None;
    ui.add_enabled_ui(!view.busy, |ui| action = sharing_review(ui, &scoped));
    action
}

fn sharing_review(ui: &mut egui::Ui, view: &View) -> Option<Action> {
    let mut action = None;
    if let Some(target) = &view.share_review {
        ui.group(|ui| {
                ui.label(format!(
                    "Exact local session {} · created {} · generation {}",
                    target.identity.name,
                    target.identity.created_at_unix_ms,
                    target.lifecycle_generation
                ));
                if target.source.is_none() {
                    ui.label(Failure::ShareCapability.notice());
                } else {
                    let retained = view.sharing.as_ref().filter(|sharing| &sharing.target == target);
                    if !retained.is_some_and(|sharing| matches!(sharing.phase, SharePhase::Active | SharePhase::Revoked)) {
                        let label = if retained.is_some_and(|sharing| matches!(sharing.phase, SharePhase::Prepared | SharePhase::Uncertain)) {
                            settings_note(ui, "Retry only the original Bind. This does not revoke any prior Switch or create a replacement operation.");
                            "Resume original Bind · no new Switch"
                        } else {
                            settings_note(ui, "Bind prepares this exact generation privately. A separate explicit Switch authorizes exposure. The local shell and frontend stay untouched.");
                            "Confirm Bind privately · no exposure"
                        };
                        if action_button(ui, ActionButtonRole::Accent, label).clicked() {
                            action = Some(Action::Share(target.clone()));
                        }
                    }
                    if action_button(ui, ActionButtonRole::Secondary, "Cancel review").clicked() {
                        action = Some(Action::Dismiss);
                    }
                }
                ui.collapsing("Reviewed session / Recovery", |ui| {
                let mut original = view.share_operation_input.clone();
                field(ui, "Recover ORIGINAL sharing operation · optional", &mut original);
                if original != view.share_operation_input {
                    action = Some(Action::RecoverShare(original));
                }
                if !view.share_operation_input.is_empty() {
                    settings_note(ui, "These recovery controls use this reviewed session and the typed ORIGINAL operation, not the status group below.");
                    for (step, label) in [
                        (ShareStep::Resume, "Resume original protected status · no switch"),
                        (ShareStep::Release, "Release reviewed original operation · keep shell"),
                        (ShareStep::Rollback, "Rollback reviewed original operation · irreversible unshare"),
                    ] {
                        if action_button(ui, ActionButtonRole::Secondary, label).clicked() {
                            action = Some(Action::RecoverReviewedShare(step));
                        }
                    }
                }
                if view.share_operation_input.is_empty()
                    && view.sharing.as_ref().is_some_and(|sharing| &sharing.target == target)
                    && action_button(ui, ActionButtonRole::DangerOutline, "Release this reviewed generation · keep shell").clicked()
                {
                    action = Some(Action::Unshare(target.clone()));
                }
                if action_button(ui, ActionButtonRole::Secondary, "Set up host first · still private…").clicked() {
                    action = Some(Action::Review(Operation::Enable));
                }
                });
            });
    }
    if let Some(sharing) = &view.sharing {
        ui.group(|ui| {
                ui.label(format!(
                    "Last protected response: {:?}. Not endpoint readiness or cached permission.",
                    sharing.phase
                ));
                if sharing.phase == SharePhase::Prepared {
                    settings_note(ui, "PRIVATE: explicitly review the same session and current owner context before Switch.");
                    if action_button(ui, ActionButtonRole::Accent, "Confirm Switch · expose this exact generation").clicked() {
                        action = Some(Action::SwitchShare);
                    }
                }
                if sharing.phase == SharePhase::Uncertain {
                    settings_note(ui, "Outcome uncertain. Keep this ORIGINAL operation. Do not retry with a replacement session or operation.");
                }
                ui.collapsing("Sharing operation / Recovery", |ui| {
                ui.monospace(format!(
                    "Original sharing operation {}\nSession {} · PID {} · created {}",
                    sharing.operation,
                    sharing.target.identity.name,
                    sharing.target.identity.pid,
                    sharing.target.identity.created_at_unix_ms,
                ));
                ui.horizontal_wrapped(|ui| {
                    if action_button(ui, ActionButtonRole::Secondary, "Resume original status · no switch").clicked() {
                        action = Some(Action::ResumeShare);
                    }
                    if action_button(ui, ActionButtonRole::DangerOutline, "Confirm Release · keep shell/frontend").clicked() {
                        action = Some(Action::ReleaseShare);
                    }
                    if action_button(ui, ActionButtonRole::DangerOutline, "Confirm Rollback · irreversible unshare only").clicked() {
                        action = Some(Action::RollbackShare);
                    }
                });
                });
            });
    }
    action
}

fn cleanup(ui: &mut egui::Ui, view: &View) {
    if matches!(&view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::CleanupPending)
        && view.cleanup.is_none()
    {
        ui.label("The cleanup receipt is missing, foreign, unreadable or uncertain. There is no verified removal target. Do not remove anything from journal metadata; retry authenticated cleanup or review the protected evidence locally.");
    }
    if let Some(context) = &view.cleanup {
        ui.separator();
        if view.cleanup_verified_for_manual_review {
            ui.label("Last authenticated receipt-bound guidance, NOT continuous verification. Independently verify the CURRENT account, cluster, tunnel ID, ownership label and incarnation below before deciding to remove it in the provider's own UI. Stop on any mismatch or ambiguity.");
        } else {
            ui.label("Stored receipt ONLY — unverified. Do NOT remove a resource from this context. Retry authenticated Uninstall / cleanup to obtain current owner-bound guidance.");
        }
        ui.monospace(format!(
            "installation {} · epoch {}\naccount {} · cluster {} · tunnel {}\nownership {} · incarnation {}",
            context.installation, context.epoch, context.account_id, context.cluster,
            context.tunnel_id, context.ownership_label, context.incarnation
        ));
        settings_note(ui, "Only an authenticated verified-absence cleanup retry marks the host removed. Nothing opens or deletes automatically.");
    }
}

fn repair_review_summary(ui: &mut egui::Ui, view: &View, draft: &Draft, desired: bool) {
    let mut changed = Vec::new();
    if desired {
        match draft.settings() {
            Ok(settings) => {
                if let Scope::Present(snapshot) = &view.scope {
                    let current = &snapshot.settings;
                    for (name, differs) in [
                        ("host name", current.friendly_name != settings.friendly_name),
                        (
                            "shell creation",
                            current.allow_creation != settings.allow_creation,
                        ),
                        (
                            "session termination",
                            current.allow_session_termination != settings.allow_session_termination,
                        ),
                        (
                            "connection access",
                            current.ordinary_access != settings.ordinary_access,
                        ),
                        ("file access", current.filesystem != settings.filesystem),
                        ("sign-in startup", current.startup != settings.startup),
                    ] {
                        if differs {
                            changed.push(name);
                        }
                    }
                }
            }
            Err(failure) => {
                ui.colored_label(
                    theme::STATUS_ERROR,
                    format!("Invalid host settings: {failure}"),
                );
                return;
            }
        }
    }
    if !changed.is_empty() {
        ui.label(format!("Requested changes: {}", changed.join(", ")));
    }
    ui.collapsing("Repair details", |ui| {
        if let Some(release) = &view.release {
            ui.label(format!("Recorded host version: {}", release.from_version()));
        }
        ui.label(format!("Target host version: {}", festerm_host_setup::VERSION));
        ui.label(if view.release.as_ref().is_some_and(|release| release.update_available(festerm_host_setup::VERSION)) {
        "Reason: Recorded components are older than this app."
    } else if !desired && matches!(&view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Provisioned) {
        "Reason: Finish turning remote access off."
    } else if !changed.is_empty() {
        "Reason: Requested settings differ from the protected host settings."
    } else {
        "Reason: An unfinished maintenance request needs confirmation."
        });
    });
}

fn field(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.label(label);
    ui.add(egui::TextEdit::singleline(value).char_limit(4096));
}

// Presentation labels only. The reviewed operation and protected backend scope
// are carried unchanged by the existing Review/Confirm command path.
fn confirmation_labels(
    operation: Operation,
    draft: &Draft,
    cleanup_pending: bool,
) -> (&'static str, &'static str) {
    match operation {
        Operation::InspectProfileMetadata => ("Review saved profiles?", "Review profiles"),
        Operation::RecoverProfileMetadata => ("Recover saved profiles?", "Recover profiles"),
        Operation::Enable if draft.ordinary_access == OrdinaryAccess::ProviderOwner => {
            ("Enable remote access?", "Enable and start")
        }
        Operation::Enable => ("Enable remote access?", "Enable"),
        Operation::ObserveNative => ("Check host process?", "Check process"),
        Operation::Refresh => ("Refresh local status?", "Refresh status"),
        Operation::InspectOwner => ("Review device access?", "Review access"),
        Operation::Reconcile => ("Recover host setup?", "Recover setup"),
        Operation::DiscardBoundEnable => {
            ("Discard interrupted setup?", "Discard interrupted setup")
        }
        Operation::ApproveOwner => ("Approve this device?", "Approve device"),
        Operation::Start => ("Start remote access?", "Start host"),
        Operation::Update => ("Update host components?", "Update host"),
        Operation::Disable => ("Disable remote access?", "Disable access"),
        Operation::Uninstall if cleanup_pending => ("Retry host cleanup?", "Retry cleanup"),
        Operation::Uninstall => ("Remove this host?", "Remove host"),
        Operation::RestoreHost => ("Restore this host?", "Restore with access off"),
        Operation::Share(_) => ("Review session sharing?", "Continue"),
        Operation::ApplyAccess(_) | Operation::ApplyReviewedAccess(_) => {
            ("Repair remote access?", "Apply repairs")
        }
        Operation::AbandonMaintenance => ("Keep remote access off?", "Keep access off"),
    }
}
