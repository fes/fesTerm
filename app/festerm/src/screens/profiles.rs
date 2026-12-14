//! Profiles application-surface presentation, split out of `screens.rs`.

use super::destination::{
    labeled_text_edit, pad_to_label_lane, DestinationFields, DestinationPane, FieldOptions,
    FieldStyle,
};
use super::path_autocomplete::{local_executable_field, local_working_directory_field};
use super::*;
use crate::secret_input::{clear_secret_widget, new_secret_widget_id, SecretText};
use festerm_ui_egui::controls::{action_button, action_button_enabled, ActionButtonRole};

mod host_files;
#[cfg(feature = "experimental-dev-tunnels")]
pub(crate) use host_files::select_discovered_files_host;
use host_files::HostFilesDraft;
#[cfg(feature = "experimental-dev-tunnels")]
mod host_recipes;
#[cfg(all(test, feature = "experimental-dev-tunnels"))]
pub(crate) use host_recipes::install_host_recipe_request_for_test;
#[cfg(feature = "experimental-dev-tunnels")]
pub(crate) use host_recipes::select_host_for_profile;
#[cfg(feature = "experimental-dev-tunnels")]
pub(crate) use host_recipes::{
    host_recipe_request_is_current, report_host_connection_started, report_host_recipe_outcome,
};

/// Which staged view the Profiles surface is currently showing. Multi-field
/// edits are staged behind Save; Cancel discards them
/// (`docs/gui-design.md` "Profile editing").
#[derive(Clone, Default)]
enum ProfilesScreenMode {
    #[default]
    List,
    #[cfg(feature = "experimental-dev-tunnels")]
    HostRecipes(Box<host_recipes::HostRecipesState>),
    EditLocal(LocalProfileDraft),
    EditSsh(Box<SshProfileDraft>),
    EditSerial(SerialProfileDraft),
    EditDevTunnel(DevTunnelProfileDraft),
    EditHostFiles(HostFilesDraft),
    #[cfg(feature = "experimental-dev-tunnels")]
    ImportPublicDevTunnel(PublicTunnelImportDraft),
    HostSetup(HostSetupDraft),
    EditPowerShell(Box<PowerShellProfileDraft>),
    ConfirmDelete {
        identifier: String,
        references: usize,
        focus_cancel: bool,
    },
}

#[derive(Clone, Default)]
struct ProfilesScreenState {
    mode: ProfilesScreenMode,
    profile_search: String,
}

#[derive(Clone, Default)]
#[cfg(feature = "experimental-dev-tunnels")]
pub(crate) struct LocalHostView {
    pub enabled: bool,
    pub legacy: bool,
    pub message: String,
    pub share: Option<String>,
    pub busy: bool,
    pub login_busy: bool,
    pub sign_in: bool,
    pub recreate: bool,
    pub new_shell: bool,
    pub takeover: bool,
    pub unreferenced: bool,
}

#[derive(Clone, Default)]
#[cfg(not(feature = "experimental-dev-tunnels"))]
struct LocalHostView {
    enabled: bool,
}

#[cfg(feature = "experimental-dev-tunnels")]
pub(crate) fn set_local_host_views(
    context: &egui::Context,
    views: std::collections::BTreeMap<String, LocalHostView>,
    cleanup: std::collections::BTreeMap<String, LocalHostView>,
) {
    context.data_mut(|data| {
        data.insert_temp(egui::Id::new("local_host_views"), views);
        data.insert_temp(egui::Id::new("local_host_cleanup"), cleanup);
    });
}

fn local_host_view(context: &egui::Context, identifier: &str) -> LocalHostView {
    context
        .data(|data| {
            data.get_temp::<std::collections::BTreeMap<String, LocalHostView>>(egui::Id::new(
                "local_host_views",
            ))
        })
        .and_then(|views| views.get(identifier).cloned())
        .unwrap_or_default()
}

#[cfg(feature = "local-host-settings")]
#[derive(Clone, Default)]
pub(crate) struct LocalRemoteAccessView {
    pub host: crate::app::desktop_remote_access::View,
    pub targets: Vec<crate::app::desktop_remote_access::ShareTarget>,
}

#[cfg(feature = "local-host-settings")]
pub(crate) fn set_local_remote_access_view(context: &egui::Context, view: LocalRemoteAccessView) {
    context.data_mut(|data| {
        data.insert_temp(egui::Id::new("local_remote_access_view"), view);
    });
}

#[cfg(feature = "local-host-settings")]
fn local_remote_access_controls(
    ui: &mut egui::Ui,
    draft: &mut LocalProfileDraft,
) -> Option<AppCommand> {
    use crate::app::desktop_remote_access::{self, Action, Failure, Scope};
    let view = ui
        .ctx()
        .data(|data| {
            data.get_temp::<LocalRemoteAccessView>(egui::Id::new("local_remote_access_view"))
        })
        .unwrap_or_default();
    let eligible = draft
        .durable_session
        .persistence()
        .ok()
        .flatten()
        .is_some_and(|persistence| {
            persistence.provider() == PersistenceProviderKind::FestermSessiond
        });
    if !eligible {
        draft.expose = false;
        draft.explicit_enable = false;
        return None;
    }
    let enabled = matches!(&view.host.scope, Scope::Present(snapshot)
        if snapshot.phase == festerm_host_setup::lifecycle::Phase::Provisioned);
    let mut command = None;
    ui.add_space(10.0);
    ssh_section_heading(ui, "Remote access");
    if enabled {
        if ui
            .checkbox(&mut draft.expose, "Allow remote access to this session")
            .changed()
        {
            draft.explicit_enable = draft.expose;
            draft.account_selection = None;
        }
        ui.add(egui::Label::new("Share the existing shell when one is running.").wrap());
    } else if action_button(
        ui,
        ActionButtonRole::Secondary,
        "Enable remote access in Settings to share this session.",
    )
    .clicked()
    {
        command = Some(AppCommand::OpenSettings);
    }
    if let Some(failure) = view.host.failure.filter(|_| draft.expose) {
        let notice = match failure {
            Failure::SignIn => "GitHub sign-in required. Sign in again in Settings.",
            Failure::NativeVault => "Unlock the credential store, then retry in Settings.",
            Failure::OwnerApproval => "Review owner approval in Settings before sharing.",
            _ => "Remote access needs attention in Settings. Your draft is retained.",
        };
        ui.colored_label(theme::STATUS_ERROR, notice);
        if action_button(
            ui,
            ActionButtonRole::Secondary,
            "Open remote access Settings",
        )
        .clicked()
        {
            command = Some(AppCommand::OpenSettings);
        }
    }
    // Exact-generation sharing is a separate advanced action. The ordinary
    // checkbox saves only the protected profile catalog opt-in.
    let target = draft.original_id.as_deref().and_then(|profile| {
        let mut targets = view
            .targets
            .iter()
            .filter(|target| target.profile.as_deref() == Some(profile));
        let first = targets.next()?;
        targets.next().is_none().then_some(first)
    });
    if enabled && target.is_some() {
        ui.collapsing("Advanced · running session access", |ui| {
            if let Some(target) = target {
                if action_button(
                    ui,
                    ActionButtonRole::Secondary,
                    "Review this running session…",
                )
                .clicked()
                {
                    command = Some(AppCommand::LocalRemoteAccess(Action::ReviewShare(
                        target.clone(),
                    )));
                }
            }
            if let Some(action) =
                desktop_remote_access::show_session_sharing(ui, &view.host, target)
            {
                command = Some(AppCommand::LocalRemoteAccess(action));
            }
        });
    }
    command
}

#[cfg(feature = "local-host-settings")]
pub(crate) fn local_profile_save_request_is_current(
    context: &egui::Context,
    tab_id: TabId,
    request: egui::Id,
) -> bool {
    context.data(|data| data.get_temp::<ProfilesScreenState>(profiles_state_id(tab_id)).is_some_and(|state| matches!(state.mode, ProfilesScreenMode::EditLocal(ref draft) if draft.pending_save == Some(request))))
}

/// Exact editor episode. Cloned UI state retains its generation; opening a
/// different editor creates a new one even in the same tab/frame.
#[cfg(feature = "local-host-settings")]
#[derive(Clone)]
pub(crate) struct LocalProfileSaveOwner {
    tab: TabId,
    request: egui::Id,
    generation: u64,
    original_id: Option<String>,
    inputs: LocalProfileDraft,
}

#[cfg(feature = "local-host-settings")]
pub(crate) fn local_profile_save_owner(
    context: &egui::Context,
    tab: TabId,
    request: egui::Id,
) -> Option<LocalProfileSaveOwner> {
    context.data(|data| {
        let state = data.get_temp::<ProfilesScreenState>(profiles_state_id(tab))?;
        let ProfilesScreenMode::EditLocal(draft) = state.mode else {
            return None;
        };
        (draft.pending_save == Some(request)).then_some(LocalProfileSaveOwner {
            tab,
            request,
            generation: draft.generation,
            original_id: draft.original_id.clone(),
            inputs: draft,
        })
    })
}

#[cfg(feature = "local-host-settings")]
pub(crate) fn local_profile_save_owner_is_current(
    context: &egui::Context,
    owner: &LocalProfileSaveOwner,
) -> bool {
    local_profile_save_owner(context, owner.tab, owner.request).is_some_and(|current| {
        current.generation == owner.generation && current.original_id == owner.original_id
    })
}

/// Acknowledge only a known saved fact. Preserve every typed command/name/path
/// edit; return whether those inputs still match the saved request. A stale or
/// replaced editor is never changed. Reconciliation can require fresh opt-in.
#[cfg(feature = "local-host-settings")]
pub(crate) fn acknowledge_local_profile_catalog_fact(
    context: &egui::Context,
    owner: &LocalProfileSaveOwner,
    saved: &Profile,
    require_fresh_opt_in: bool,
) -> Option<bool> {
    context.data_mut(|data| {
        let id = profiles_state_id(owner.tab);
        let mut state = data.get_temp::<ProfilesScreenState>(id)?;
        let ProfilesScreenMode::EditLocal(draft) = &mut state.mode else {
            return None;
        };
        if draft.generation != owner.generation
            || draft.pending_save != Some(owner.request)
            || draft.original_id != owner.original_id
        {
            return None;
        }
        let local = saved.as_local()?;
        let plain = saved.clone().with_local_tunnel_hosting(None).ok()?;
        let unchanged = draft.build().ok().as_ref() == Some(&plain)
            && draft.name == owner.inputs.name
            && draft.executable == owner.inputs.executable
            && draft.arguments == owner.inputs.arguments
            && draft.working_directory == owner.inputs.working_directory
            && draft.durable_session == owner.inputs.durable_session
            && draft.expose == owner.inputs.expose
            && draft.explicit_enable == owner.inputs.explicit_enable
            && draft.expose
                == local
                    .tunnel_hosting()
                    .is_some_and(|hosting| hosting.enabled());
        draft.original_id = Some(saved.identifier().into());
        draft.original_hosting = local.tunnel_hosting().cloned();
        if require_fresh_opt_in {
            draft.expose = false;
            draft.explicit_enable = false;
        }
        data.insert_temp(id, state);
        Some(unchanged && !require_fresh_opt_in)
    })
}

#[cfg(all(test, feature = "local-host-settings"))]
pub(crate) fn install_local_profile_request_for_test(
    context: &egui::Context,
    tab: TabId,
    request: egui::Id,
    profile: &Profile,
) {
    let mut draft = LocalProfileDraft::from_profile(profile.as_local().expect("local profile"));
    draft.pending_save = Some(request);
    context.data_mut(|data| {
        data.insert_temp(
            profiles_state_id(tab),
            ProfilesScreenState {
                mode: ProfilesScreenMode::EditLocal(draft),
                ..Default::default()
            },
        )
    });
}

#[cfg(all(test, feature = "local-host-settings"))]
pub(crate) fn install_local_profile_catalog_request_for_test(
    context: &egui::Context,
    tab: TabId,
    request: egui::Id,
    original_id: Option<&str>,
    submitted: &Profile,
    latest_name: Option<&str>,
) {
    let mut draft = LocalProfileDraft::from_profile(submitted.as_local().unwrap());
    draft.original_id = original_id.map(str::to_owned);
    if original_id.is_none() {
        draft.original_hosting = None;
    }
    draft.hosting_initialized = true;
    draft.expose = submitted
        .as_local()
        .unwrap()
        .tunnel_hosting()
        .is_some_and(|hosting| hosting.enabled());
    draft.explicit_enable = draft.expose;
    if let Some(name) = latest_name {
        draft.name = name.into();
    }
    draft.pending_save = Some(request);
    context.data_mut(|data| {
        data.insert_temp(
            profiles_state_id(tab),
            ProfilesScreenState {
                mode: ProfilesScreenMode::EditLocal(draft),
                ..Default::default()
            },
        )
    });
}

#[cfg(all(test, feature = "local-host-settings"))]
pub(crate) fn request_local_profile_catalog_save_for_test(
    context: &egui::Context,
    tab: TabId,
    request: egui::Id,
    changed_opt_in: Option<bool>,
) -> (Option<String>, Profile, bool, bool) {
    context.data_mut(|data| {
        let id = profiles_state_id(tab);
        let mut state = data.get_temp::<ProfilesScreenState>(id).unwrap();
        let ProfilesScreenMode::EditLocal(draft) = &mut state.mode else {
            panic!("local editor");
        };
        if let Some(enabled) = changed_opt_in {
            draft.expose = enabled;
            draft.explicit_enable = enabled;
        }
        draft.pending_save = Some(request);
        let edit = (
            draft.original_id.clone(),
            draft.build().unwrap(),
            draft.expose,
            draft.explicit_enable,
        );
        data.insert_temp(id, state);
        edit
    })
}

pub(crate) fn report_local_profile_save_outcome(
    context: &egui::Context,
    tab_id: TabId,
    request: egui::Id,
    outcome: Result<(), String>,
) {
    context.data_mut(|data| {
        let id = profiles_state_id(tab_id);
        let Some(mut state) = data.get_temp::<ProfilesScreenState>(id) else {
            return;
        };
        let ProfilesScreenMode::EditLocal(draft) = &mut state.mode else {
            return;
        };
        if draft.pending_save != Some(request) {
            return;
        }
        draft.pending_save = None;
        match outcome {
            Ok(()) => state.mode = ProfilesScreenMode::List,
            Err(error) => {
                draft.account_verified = false;
                draft.error = Some(error);
            }
        }
        data.insert_temp(id, state);
    });
    context.request_repaint();
}

#[cfg(feature = "experimental-dev-tunnels")]
pub(crate) fn local_host_account_request(
    context: &egui::Context,
    tab: TabId,
    request: egui::Id,
) -> Option<Option<String>> {
    let state =
        context.data(|data| data.get_temp::<ProfilesScreenState>(profiles_state_id(tab)))?;
    let ProfilesScreenMode::EditLocal(draft) = state.mode else {
        return None;
    };
    (draft.expose && draft.account_selection == Some(request)).then_some(draft.original_id)
}

#[cfg(all(test, feature = "experimental-dev-tunnels"))]
impl crate::tabs::AppState {
    pub(crate) fn gallery_install_account_request(
        context: &egui::Context,
        tab: TabId,
        request: egui::Id,
    ) {
        let draft = LocalProfileDraft {
            expose: true,
            account_selection: Some(request),
            ..LocalProfileDraft::default()
        };
        let state = ProfilesScreenState {
            mode: ProfilesScreenMode::EditLocal(draft),
            ..ProfilesScreenState::default()
        };
        context.data_mut(|data| data.insert_temp(profiles_state_id(tab), state));
    }
}

#[cfg(feature = "experimental-dev-tunnels")]
pub(crate) fn report_local_host_account(
    context: &egui::Context,
    tab: TabId,
    request: egui::Id,
    outcome: Result<bool, String>,
) {
    context.data_mut(|data| {
        let id = profiles_state_id(tab);
        let Some(mut state) = data.get_temp::<ProfilesScreenState>(id) else {
            return;
        };
        let ProfilesScreenMode::EditLocal(draft) = &mut state.mode else {
            return;
        };
        if draft.account_selection != Some(request) || !draft.expose {
            return;
        }
        match outcome {
            Ok(true) => {
                draft.account_verified = true;
                draft.error = None;
            }
            Ok(false) => {
                draft.expose = false;
                draft.explicit_enable = false;
                draft.account_selection = None;
                draft.account_verified = false;
            }
            Err(error) => {
                draft.account_verified = false;
                draft.error = Some(error);
            }
        }
        data.insert_temp(id, state);
    });
    context.request_repaint();
}

#[cfg(test)]
impl crate::tabs::AppState {
    #[cfg(feature = "local-host-settings")]
    pub(crate) fn gallery_install_hosting_profile(
        context: &egui::Context,
        tab: TabId,
        host: crate::app::desktop_remote_access::View,
        scene: &str,
    ) -> Configuration {
        use crate::app::desktop_remote_access::{Failure, ShareTarget};
        let name = "Synthetic durable shell";
        let mut profile = Profile::local(name, "sh", Vec::new(), None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "synthetic-build")
            .unwrap();
        let legacy = scene.starts_with("legacy-");
        if legacy {
            profile = profile
                .with_local_tunnel_hosting(Some(
                    festerm_config::LocalTunnelHosting::new(
                        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
                        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
                        true,
                    )
                    .unwrap(),
                ))
                .unwrap();
        }
        let mut draft = LocalProfileDraft::from_profile(profile.as_local().unwrap());
        draft.hosting_initialized = true;
        draft.expose = matches!(scene, "shared" | "saving" | "reauth" | "save-error") || legacy;
        match scene {
            "saving" => draft.pending_save = Some(egui::Id::new("gallery-hosting-save")),
            "save-error" => {
                draft.error = Some(
                    "Remote access could not be saved. The profile and sharing draft are retained."
                        .into(),
                )
            }
            _ => {}
        }
        if legacy {
            let view = LocalHostView {
                enabled: true,
                legacy: true,
                message: match scene {
                    "legacy-exposed" => "Exposed. Closing the tab or app does not disable this service.",
                    "legacy-signin" => "Sign in with the recorded GitHub account before retrying.",
                    "legacy-signin-working" => "Checking sign-in for the recorded GitHub account.",
                    "legacy-missing" => "The recorded cloud tunnel is missing. Recreate requires separate approval and never starts another shell.",
                    _ => unreachable!("unknown legacy hosting scene"),
                }
                .into(),
                share: (scene == "legacy-exposed").then(|| "review-build.use".into()),
                sign_in: scene == "legacy-signin",
                login_busy: scene == "legacy-signin-working",
                busy: scene == "legacy-signin-working",
                recreate: scene == "legacy-missing",
                ..Default::default()
            };
            set_local_host_views(
                context,
                std::collections::BTreeMap::from([(name.into(), view)]),
                Default::default(),
            );
        }
        let mut host = host;
        if scene == "reauth" {
            host.failure = Some(Failure::SignIn);
        }
        let targets = if scene == "running-review" {
            let target = ShareTarget {
                source: None,
                tab,
                profile: Some(name.into()),
                lifecycle_generation: 7,
                identity: festerm_sessiond::NativeSessionIdentity {
                    name: "synthetic-build".into(),
                    pid: 4200,
                    created_at_unix_ms: 1_700_000_000_000,
                    endpoint: "synthetic-connected-local-endpoint".into(),
                },
            };
            host.share_review = Some(target.clone());
            vec![target]
        } else {
            Vec::new()
        };
        set_local_remote_access_view(context, LocalRemoteAccessView { host, targets });
        context.data_mut(|data| {
            data.insert_temp(
                profiles_state_id(tab),
                ProfilesScreenState {
                    mode: ProfilesScreenMode::EditLocal(draft),
                    ..Default::default()
                },
            );
        });
        Configuration::new(vec![profile]).unwrap()
    }

    pub(crate) fn gallery_install_remote_profile(
        context: &egui::Context,
        tab: TabId,
        scene: &str,
    ) -> festerm_config::Configuration {
        let mut configuration = festerm_config::Configuration::empty();
        let mode = if scene.starts_with("host-setup-") {
            let mut draft = HostSetupDraft {
                platform: match scene {
                    "host-setup-windows" => festerm_host_setup::HostPlatform::Windows,
                    "host-setup-macos" => festerm_host_setup::HostPlatform::MacOs,
                    "host-setup-linux" | "host-setup-upgrade" => {
                        festerm_host_setup::HostPlatform::Linux
                    }
                    _ => unreachable!("unknown host setup fixture"),
                },
                ..HostSetupDraft::default()
            };
            draft.options.friendly_name = "Synthetic review host".into();
            if scene == "host-setup-upgrade" {
                draft.options.upgrade = true;
                draft.options.takeover = false;
            }
            ProfilesScreenMode::HostSetup(draft)
        } else if scene.starts_with("profile-dev-tunnel-") {
            let profile = if scene == "profile-dev-tunnel-legacy" {
                Profile::dev_tunnel("build-box", "/review-fixtures/host-public.json").unwrap()
            } else {
                Profile::named_dev_tunnel("build-box", "abc123.use").unwrap()
            };
            let mut draft = if matches!(
                scene,
                "profile-dev-tunnel-edit" | "profile-dev-tunnel-legacy"
            ) {
                configuration = festerm_config::Configuration::new(vec![profile.clone()]).unwrap();
                DevTunnelProfileDraft::from_profile(profile.as_dev_tunnel().unwrap())
            } else {
                DevTunnelProfileDraft {
                    name: "build-box".into(),
                    tunnel: "abc123.use".into(),
                    ..DevTunnelProfileDraft::default()
                }
            };
            match scene {
                "profile-dev-tunnel-new" => draft = DevTunnelProfileDraft::default(),
                "profile-dev-tunnel-validation" => {
                    draft.tunnel = "invalid tunnel locator".into();
                    draft.error = Some(draft.build().unwrap_err().to_string());
                }
                "profile-dev-tunnel-saving" => draft.pending_save = Some(egui::Id::new("synthetic-profile-save")),
                "profile-dev-tunnel-save-error" => draft.error = Some("Synthetic configuration write was refused. The existing profile is unchanged; retry Save or Cancel.".into()),
                "profile-dev-tunnel-edit" | "profile-dev-tunnel-advanced" | "profile-dev-tunnel-legacy" => {}
                _ => unreachable!("unknown Dev Tunnel profile fixture"),
            }
            ProfilesScreenMode::EditDevTunnel(draft)
        } else {
            let profile =
                Profile::powershell("ps-build", "ps.example.com", 5986, "builder").unwrap();
            let mut draft = PowerShellProfileDraft::from_profile(profile.as_powershell().unwrap());
            configuration = festerm_config::Configuration::new(vec![profile]).unwrap();
            match scene {
                "profile-powershell-new" => {
                    draft = PowerShellProfileDraft::default();
                    configuration = festerm_config::Configuration::empty();
                }
                "profile-powershell-https-edit" => {
                    draft.domain = "EXAMPLE".into();
                    draft.configuration_name = "PowerShell.7".into();
                    draft.trusted_ca_file = "/review-fixtures/approved-ca.pem".into();
                    draft.local_bind = LocalBindDraft::from_policy(LocalBindPolicy::Ask);
                }
                "profile-powershell-ssh-edit" | "profile-powershell-ssh-validation" => {
                    draft.transport = festerm_config::PowerShellTransport::Ssh;
                    draft.port = "22".into();
                    draft.ssh_host_key_fingerprint =
                        "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".into();
                    if scene == "profile-powershell-ssh-validation" {
                        draft.ssh_host_key_fingerprint.clear();
                        draft.error = Some(draft.build().unwrap_err());
                    }
                }
                "profile-powershell-validation" => {
                    draft.port = "invalid".into();
                    draft.error = Some(draft.build().unwrap_err());
                }
                "profile-powershell-endpoint-changed" => {
                    draft.error = Some("Endpoint changed; enter the password again.".into());
                }
                _ => unreachable!("unknown PowerShell profile fixture"),
            }
            ProfilesScreenMode::EditPowerShell(Box::new(draft))
        };
        context.data_mut(|data| {
            data.insert_temp(
                profiles_state_id(tab),
                ProfilesScreenState {
                    mode,
                    ..ProfilesScreenState::default()
                },
            )
        });
        configuration
    }

    pub(crate) fn gallery_show_remote_profile(
        ui: &mut Ui,
        tab: TabId,
        configuration: &festerm_config::Configuration,
    ) {
        let _ = show_profiles(
            ui,
            tab,
            configuration,
            None,
            None,
            PersistenceProviderKind::FestermSessiond,
        );
    }
}

/// Applies a persistence result only to the editor that submitted that save.
pub(crate) fn report_dev_tunnel_save_outcome(
    context: &egui::Context,
    tab_id: TabId,
    request: egui::Id,
    outcome: Result<(), String>,
) {
    let updated = context.data_mut(|data| {
        let id = profiles_state_id(tab_id);
        let Some(mut state) = data.get_temp::<ProfilesScreenState>(id) else {
            return false;
        };
        if let ProfilesScreenMode::EditHostFiles(draft) = &mut state.mode {
            if draft.pending_save != Some(request) {
                return false;
            }
            draft.pending_save = None;
            match outcome {
                Ok(()) => state.mode = ProfilesScreenMode::List,
                Err(message) => draft.error = Some(message),
            }
            data.insert_temp(id, state);
            return true;
        }
        let ProfilesScreenMode::EditDevTunnel(draft) = &mut state.mode else {
            return false;
        };
        if draft.pending_save != Some(request) {
            return false;
        }
        draft.pending_save = None;
        match outcome {
            Ok(()) => state.mode = ProfilesScreenMode::List,
            Err(message) => draft.error = Some(message),
        }
        data.insert_temp(id, state);
        true
    });
    if updated {
        context.request_repaint();
    }
}

/// Choices for the one-line Dev Tunnel host installer. Nothing here is a
/// secret and nothing is persisted.
#[derive(Clone, Debug, PartialEq, Eq)]
struct HostSetupDraft {
    platform: festerm_host_setup::HostPlatform,
    options: festerm_host_setup::InstallOptions,
}

impl Default for HostSetupDraft {
    fn default() -> Self {
        use festerm_host_setup::HostPlatform;
        Self {
            platform: if cfg!(target_os = "macos") {
                HostPlatform::MacOs
            } else if cfg!(windows) {
                HostPlatform::Windows
            } else {
                HostPlatform::Linux
            },
            options: festerm_host_setup::InstallOptions::default(),
        }
    }
}

impl HostSetupDraft {
    fn command(&self) -> String {
        festerm_host_setup::install_command(self.platform, self.options.clone())
    }
}

#[cfg(feature = "experimental-dev-tunnels")]
#[derive(Clone, Default)]
struct PublicTunnelImportDraft {
    text: zeroize::Zeroizing<String>,
    preview: Option<crate::tunnel_profile_import::PublicProfileImport>,
    confirmed: bool,
    focus_cancel: bool,
    error: Option<&'static str>,
}

#[derive(Clone, Default)]
struct DevTunnelProfileDraft {
    original_id: Option<String>,
    pending_save: Option<egui::Id>,
    name: String,
    destination_file: String,
    tunnel: String,
    legacy: bool,
    /// Key of the shared account selected for this profile.
    account: Option<String>,
    /// Inverted so a new draft reconnects automatically, like a new profile.
    manual_reconnect_only: bool,
    saved: Option<Profile>,
    credential: Option<Arc<festerm_secret_store::SecretReference>>,
    token: zeroize::Zeroizing<String>,
    error: Option<String>,
}

impl DevTunnelProfileDraft {
    fn from_profile(profile: &festerm_config::DevTunnelProfileConfiguration) -> Self {
        Self {
            original_id: Some(profile.identifier().to_owned()),
            name: profile.identifier().to_owned(),
            destination_file: profile.destination_file().to_owned(),
            tunnel: profile.tunnel_name().unwrap_or_default().to_owned(),
            legacy: profile.tunnel_name().is_none(),
            account: profile.account().map(str::to_owned),
            manual_reconnect_only: !profile.auto_reconnect(),
            saved: Some(Profile::DevTunnel(profile.clone())),
            credential: profile
                .credential_reference()
                .map(|reference| Arc::new(reference.duplicate_for_transport())),
            ..Self::default()
        }
    }

    fn build(&self) -> Result<Profile, festerm_config::ConfigError> {
        self.build_connection()?
            .with_tunnel_auto_reconnect(!self.manual_reconnect_only)
    }

    fn build_connection(&self) -> Result<Profile, festerm_config::ConfigError> {
        if !self.legacy {
            if let Some(saved) = &self.saved {
                if saved
                    .as_dev_tunnel()
                    .is_some_and(|profile| profile.tunnel_name() == Some(self.tunnel.trim()))
                {
                    return saved
                        .clone()
                        .with_tunnel_account_selection(self.account.clone());
                }
            }
            return Profile::named_dev_tunnel(
                self.original_id.as_deref().unwrap_or(self.name.trim()),
                self.tunnel.trim(),
            )?
            .with_tunnel_account_selection(self.account.clone());
        }
        let profile = Profile::dev_tunnel(
            self.original_id.as_deref().unwrap_or(self.name.trim()),
            self.destination_file.trim(),
        )?;
        match &self.credential {
            Some(reference) => {
                profile.with_tunnel_connect_credential(reference.duplicate_for_transport())
            }
            None => Ok(profile),
        }
    }
}

fn profiles_state_id(tab_id: TabId) -> egui::Id {
    egui::Id::new(("profiles_state", tab_id))
}

#[cfg(feature = "experimental-dev-tunnels")]
pub(crate) fn profiles_has_open_editor(context: &egui::Context, tab_id: TabId) -> bool {
    context
        .data(|data| data.get_temp::<ProfilesScreenState>(profiles_state_id(tab_id)))
        .is_some_and(|state| !matches!(state.mode, ProfilesScreenMode::List))
}

fn clear_powershell_editor_secret(context: &egui::Context, mode: &mut ProfilesScreenMode) {
    if let ProfilesScreenMode::EditPowerShell(draft) = mode {
        draft.password.clear();
        clear_secret_widget(context, draft.password_widget_id);
    }
}

pub(crate) fn clear_profiles_screen_state(context: &egui::Context, tab_id: TabId) {
    let mut state =
        context.data_mut(|data| data.remove_temp::<ProfilesScreenState>(profiles_state_id(tab_id)));
    if let Some(state) = &mut state {
        clear_powershell_editor_secret(context, &mut state.mode);
    }
}

#[cfg(test)]
pub(crate) fn install_profile_secret_for_test(context: &egui::Context, tab_id: TabId) -> egui::Id {
    let draft = PowerShellProfileDraft {
        password: SecretText::new("secondary-window-sentinel"),
        ..PowerShellProfileDraft::default()
    };
    let widget_id = draft.password_widget_id;
    context.data_mut(|data| {
        data.insert_temp(
            profiles_state_id(tab_id),
            ProfilesScreenState {
                mode: ProfilesScreenMode::EditPowerShell(Box::new(draft)),
                ..ProfilesScreenState::default()
            },
        );
    });
    egui::text_edit::TextEditState::default().store(context, widget_id);
    widget_id
}

#[cfg(test)]
pub(crate) fn has_profile_screen_state_for_test(context: &egui::Context, tab_id: TabId) -> bool {
    context.data(|data| {
        data.get_temp::<ProfilesScreenState>(profiles_state_id(tab_id))
            .is_some()
    })
}

fn profile_table_item(profile: &Profile, configuration: &Configuration) -> ProfileTableItem {
    let (kind, location, subtitle) = match profile {
        Profile::DevTunnelFiles(files) => (
            ProfileTableKind::DevTunnelFiles,
            files.host().into(),
            files
                .account()
                .and_then(|key| configuration.account(key))
                .map(|account| format!("GitHub · {}", account.login()))
                .unwrap_or_else(|| "Sign in to connect".into()),
        ),
        Profile::DevTunnel(tunnel) => (
            ProfileTableKind::DevTunnel,
            tunnel
                .tunnel_name()
                .unwrap_or(tunnel.destination_file())
                .to_owned(),
            tunnel
                .account()
                .and_then(|key| configuration.account(key))
                .map(|account| format!("GitHub · {}", account.login()))
                .unwrap_or_else(|| "Dev Tunnel".to_owned()),
        ),
        Profile::Local(local) => (
            ProfileTableKind::Local,
            local.executable().to_owned(),
            local
                .working_directory()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "Default working directory".to_owned()),
        ),
        Profile::Ssh(ssh) => (
            match ssh.profile_kind() {
                RemoteProfileKind::Ssh => ProfileTableKind::Ssh,
                RemoteProfileKind::Sftp => ProfileTableKind::Sftp,
            },
            ssh.host().to_owned(),
            ssh.username().to_owned(),
        ),
        Profile::Serial(serial) => {
            let data_bits = match serial.data_bits() {
                festerm_config::SerialDataBits::Five => "5",
                festerm_config::SerialDataBits::Six => "6",
                festerm_config::SerialDataBits::Seven => "7",
                festerm_config::SerialDataBits::Eight => "8",
            };
            let parity = match serial.parity() {
                festerm_config::SerialParity::None => "N",
                festerm_config::SerialParity::Odd => "O",
                festerm_config::SerialParity::Even => "E",
            };
            let stop_bits = match serial.stop_bits() {
                festerm_config::SerialStopBits::One => "1",
                festerm_config::SerialStopBits::Two => "2",
            };
            (
                ProfileTableKind::Serial,
                serial.device().to_owned(),
                format!(
                    "{} baud · {data_bits}{parity}{stop_bits}",
                    serial.baud_rate()
                ),
            )
        }
        Profile::PowerShell(powershell) => (
            ProfileTableKind::PowerShell,
            powershell.host().to_owned(),
            match powershell.transport() {
                festerm_config::PowerShellTransport::Https => format!(
                    "{} · HTTPS · {}",
                    powershell.username(),
                    powershell.configuration_name()
                ),
                festerm_config::PowerShellTransport::Ssh => format!(
                    "{} · SSH subsystem {}",
                    powershell.username(),
                    powershell.ssh_subsystem()
                ),
            },
        ),
    };
    ProfileTableItem {
        identifier: profile.identifier().to_owned(),
        label: profile.identifier().to_owned(),
        subtitle: Some(subtitle),
        kind,
        location,
        last_used_unix_seconds: configuration.profile_last_used(profile.identifier()),
    }
}

#[derive(Clone)]
struct LocalProfileDraft {
    generation: u64,
    /// `None` while creating a new profile; `Some` while editing an
    /// existing one, so Save always upserts by this original identifier
    /// rather than the (possibly just-edited) name field.
    original_id: Option<String>,
    name: String,
    executable: String,
    arguments: String,
    original_arguments: Option<(String, Vec<String>)>,
    working_directory: String,
    durable_session: DurableSessionDraft,
    original_hosting: Option<festerm_config::LocalTunnelHosting>,
    hosting_initialized: bool,
    expose: bool,
    explicit_enable: bool,
    account_selection: Option<egui::Id>,
    account_verified: bool,
    pending_save: Option<egui::Id>,
    error: Option<String>,
}

fn next_local_profile_draft_generation() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Default for LocalProfileDraft {
    /// A brand-new Local profile defaults its executable to this
    /// platform's actual default shell (`$SHELL`/`COMSPEC`, matching the
    /// Local Shell launcher card) rather than leaving it empty, and its
    /// durable-session provider to fesTerm native (preserved for callers,
    /// such as tests, that don't yet detect a local default; prefer
    /// [`Self::new`] elsewhere).
    fn default() -> Self {
        Self::new(PersistenceProviderKind::FestermSessiond)
    }
}

impl LocalProfileDraft {
    /// A brand-new Local profile, defaulting its durable-session provider
    /// (once the toggle is switched on) to `local_default_provider` --
    /// normally the result of [`PersistenceProviderKind::default_for_local_session`]
    /// detected once at composition-root time.
    fn new(local_default_provider: PersistenceProviderKind) -> Self {
        Self {
            generation: next_local_profile_draft_generation(),
            original_id: None,
            name: String::new(),
            executable: festerm_pty::default_local_profile()
                .map(|profile| profile.executable().display().to_string())
                .unwrap_or_default(),
            arguments: String::new(),
            original_arguments: None,
            working_directory: String::new(),
            durable_session: DurableSessionDraft {
                local_default_provider,
                ..DurableSessionDraft::default()
            },
            error: None,
            original_hosting: None,
            hosting_initialized: true,
            expose: false,
            explicit_enable: false,
            account_selection: None,
            account_verified: false,
            pending_save: None,
        }
    }

    fn from_profile(local: &festerm_config::LocalProfileConfiguration) -> Self {
        Self {
            generation: next_local_profile_draft_generation(),
            original_id: Some(local.identifier().to_owned()),
            name: local.identifier().to_owned(),
            executable: local.executable().to_owned(),
            arguments: local.arguments().join(" "),
            original_arguments: Some((local.arguments().join(" "), local.arguments().to_vec())),
            working_directory: local
                .working_directory()
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            durable_session: DurableSessionDraft::from_persistence(local.persistence()),
            error: None,
            original_hosting: local.tunnel_hosting().cloned(),
            hosting_initialized: local.pending_profile_publication().is_some(),
            expose: local
                .pending_profile_publication()
                .is_some_and(|intent| intent.candidate().enabled()),
            explicit_enable: false,
            account_selection: None,
            account_verified: false,
            pending_save: None,
        }
    }

    fn duplicate_from_profile(
        local: &festerm_config::LocalProfileConfiguration,
        name: String,
    ) -> Self {
        let mut draft = Self::from_profile(local);
        draft.original_id = None;
        draft.name = name;
        draft.original_hosting = None;
        draft.hosting_initialized = true;
        draft.expose = false;
        draft.explicit_enable = false;
        draft
    }

    fn build(&self) -> Result<Profile, String> {
        let arguments = match &self.original_arguments {
            Some((displayed, arguments)) if displayed == &self.arguments => arguments.clone(),
            _ => self
                .arguments
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
        };
        let working_directory = (!self.working_directory.trim().is_empty())
            .then(|| self.working_directory.trim().to_owned());
        let profile = Profile::local(
            self.name.trim(),
            self.executable.trim(),
            arguments,
            working_directory,
        )
        .map_err(|error| error.to_string())?;
        match self.durable_session.persistence()? {
            Some(persistence) => profile
                .with_persistence(persistence.provider(), persistence.session_name())
                .map_err(|error| error.to_string()),
            None => Ok(profile),
        }
    }
}

#[derive(Clone)]
struct SshProfileDraft {
    key_import: crate::key_file_import::Binding,
    original_id: Option<String>,
    name: String,
    host: String,
    port: String,
    username: String,
    port_forwards: Vec<SshPortForwardDraft>,
    /// The single `user@host[:port]` shorthand for this profile's
    /// destination, and which notation the editor is currently showing.
    /// Both are transient editor state: a saved profile always stores the
    /// separate host/port/username, whichever notation was used to type
    /// them.
    quick_connect: String,
    destination_expanded: bool,
    profile_kind: RemoteProfileKind,
    local_bind: LocalBindDraft,
    sftp_gui_mode: bool,
    /// Which credential kind the editor's authentication section is
    /// currently showing entry fields for. Independent of
    /// `stored_credential_kind`, which reflects what is actually saved —
    /// switching this radio only changes which fields are visible/active
    /// until "Save password"/"Save private key" is clicked.
    auth_method: SshAuthenticationMethod,
    /// Transient plaintext password entry for "remember/replace password"
    /// in the profile editor (item 5: relocated here from the launcher's
    /// live-connect form). Never persisted to disk directly — only ever
    /// sent to the composition root's secret store worker via
    /// `AppCommand::StoreProfilePassword` and cleared immediately after.
    password: String,
    /// Transient OpenSSH private-key text for "remember/replace private
    /// key" in the profile editor. Like `password`, never persisted
    /// directly — only ever sent to the composition root's secret store
    /// worker via `AppCommand::StoreProfilePrivateKey` and cleared
    /// immediately after.
    private_key: String,
    /// Transient optional passphrase for `private_key`, cleared alongside it.
    key_passphrase: String,
    has_stored_credential: bool,
    /// Which kind of credential is actually stored for this profile.
    /// Meaningless unless `has_stored_credential` is true.
    stored_credential_kind: CredentialKind,
    durable_session: DurableSessionDraft,
    remote_tmux_probe: Box<RemoteTmuxProbeState>,
    error: Option<String>,
}

#[derive(Clone)]
struct PowerShellProfileDraft {
    original_id: Option<String>,
    transport: festerm_config::PowerShellTransport,
    name: String,
    host: String,
    port: String,
    username: String,
    domain: String,
    configuration_name: String,
    trusted_ca_file: String,
    ssh_host_key_fingerprint: String,
    ssh_subsystem: String,
    local_bind: LocalBindDraft,
    credential_reference: Option<std::sync::Arc<festerm_secret_store::SecretReference>>,
    password: SecretText,
    password_widget_id: egui::Id,
    error: Option<String>,
}

impl Default for PowerShellProfileDraft {
    fn default() -> Self {
        Self {
            original_id: None,
            transport: festerm_config::PowerShellTransport::Https,
            name: String::new(),
            host: String::new(),
            port: "5986".to_owned(),
            username: String::new(),
            domain: String::new(),
            configuration_name: festerm_powershell::PowerShellEndpoint::DEFAULT_CONFIGURATION_NAME
                .to_owned(),
            trusted_ca_file: String::new(),
            ssh_host_key_fingerprint: String::new(),
            ssh_subsystem: festerm_powershell::PowerShellSshSession::DEFAULT_SUBSYSTEM_NAME
                .to_owned(),
            local_bind: LocalBindDraft::default(),
            credential_reference: None,
            password: SecretText::default(),
            password_widget_id: new_secret_widget_id(),
            error: None,
        }
    }
}

impl PowerShellProfileDraft {
    fn from_profile(profile: &festerm_config::PowerShellProfileConfiguration) -> Self {
        Self {
            original_id: Some(profile.identifier().to_owned()),
            transport: profile.transport(),
            name: profile.identifier().to_owned(),
            host: profile.host().to_owned(),
            port: profile.port().to_string(),
            username: profile.username().to_owned(),
            domain: profile.domain().unwrap_or_default().to_owned(),
            configuration_name: profile.configuration_name().to_owned(),
            trusted_ca_file: profile
                .trusted_ca_file()
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
            ssh_host_key_fingerprint: profile
                .ssh_host_key_fingerprint()
                .unwrap_or_default()
                .to_owned(),
            ssh_subsystem: profile.ssh_subsystem().to_owned(),
            local_bind: LocalBindDraft::from_policy(profile.local_bind_policy()),
            credential_reference: profile
                .credential_reference()
                .map(|reference| std::sync::Arc::new(reference.duplicate_for_transport())),
            password: SecretText::default(),
            password_widget_id: new_secret_widget_id(),
            error: None,
        }
    }

    fn build(&self) -> Result<Profile, String> {
        let port = self
            .port
            .trim()
            .parse::<u16>()
            .map_err(|_| "Enter a valid PowerShell HTTPS port.".to_owned())?;
        let profile = Profile::powershell(
            self.name.trim(),
            self.host.trim(),
            port,
            self.username.trim(),
        )
        .map_err(|error| error.to_string())?;
        let Profile::PowerShell(profile) = profile else {
            unreachable!("PowerShell constructor returns PowerShell profile");
        };
        let profile = match self.transport {
            festerm_config::PowerShellTransport::Https => profile
                .with_https_transport()
                .map_err(|error| error.to_string())?
                .with_domain(
                    (!self.domain.trim().is_empty()).then(|| self.domain.trim().to_owned()),
                )
                .map_err(|error| error.to_string())?
                .with_configuration_name(self.configuration_name.trim())
                .map_err(|error| error.to_string())?
                .with_trusted_ca_file(
                    (!self.trusted_ca_file.trim().is_empty())
                        .then(|| self.trusted_ca_file.trim().to_owned()),
                )
                .map_err(|error| error.to_string())?,
            festerm_config::PowerShellTransport::Ssh => profile
                .with_ssh_transport(
                    self.ssh_host_key_fingerprint.trim(),
                    self.ssh_subsystem.trim(),
                )
                .map_err(|error| error.to_string())?,
        }
        .with_port(port)
        .map_err(|error| error.to_string())?
        .with_local_bind_policy(self.local_bind.saved_policy()?)
        .map_err(|error| error.to_string())?;
        let mut profile = Profile::PowerShell(profile);
        if let Some(reference) = &self.credential_reference {
            profile = profile
                .with_powershell_credential_reference(reference.duplicate_for_transport())
                .map_err(|error| error.to_string())?;
        }
        Ok(profile)
    }
}

impl Default for SshProfileDraft {
    /// A brand-new SSH profile defaults its port to "22" in the text box
    /// (matching Quick Connect's `SshLauncherForm::DEFAULT_PORT`) rather
    /// than leaving it empty.
    fn default() -> Self {
        Self {
            key_import: Default::default(),
            original_id: None,
            name: String::new(),
            host: String::new(),
            port: SshLauncherForm::DEFAULT_PORT.to_string(),
            username: String::new(),
            port_forwards: Vec::new(),
            quick_connect: String::new(),
            destination_expanded: false,
            profile_kind: RemoteProfileKind::Ssh,
            local_bind: LocalBindDraft::default(),
            sftp_gui_mode: true,
            auth_method: SshAuthenticationMethod::Password,
            password: String::new(),
            private_key: String::new(),
            key_passphrase: String::new(),
            has_stored_credential: false,
            stored_credential_kind: CredentialKind::Password,
            durable_session: DurableSessionDraft::default(),
            remote_tmux_probe: Box::default(),
            error: None,
        }
    }
}

impl SshProfileDraft {
    fn observe_key_import(&mut self, context: &egui::Context) {
        crate::key_file_import::route(context, self.key_import.route());
        self.key_import.observe((
            &self.original_id,
            &self.name,
            &self.host,
            &self.port,
            &self.username,
            &self.quick_connect,
            self.auth_method as u8,
            self.profile_kind as u8,
            self.sftp_gui_mode,
            self.local_bind
                .saved_policy()
                .ok()
                .map(|policy| format!("{policy:?}")),
        ));
    }

    fn finish_key_import(&mut self, context: &egui::Context, submitted: bool) {
        self.observe_key_import(context);
        if submitted {
            self.key_import.changed();
        }
        if let Some(result) = crate::key_file_import::take(context, &self.key_import) {
            match result {
                Ok(mut text) => crate::key_file_import::replace(&mut self.private_key, &mut text),
                Err(message) => self.error = Some(message.to_owned()),
            }
        }
    }

    fn destination(&mut self) -> DestinationFields<'_> {
        DestinationFields {
            username: &mut self.username,
            host: &mut self.host,
            port: &mut self.port,
            quick_connect: &mut self.quick_connect,
            expanded: &mut self.destination_expanded,
        }
    }

    fn new_sftp() -> Self {
        Self {
            profile_kind: RemoteProfileKind::Sftp,
            ..Self::default()
        }
    }

    fn from_seed(seed: SshProfileDraftSeed) -> Self {
        Self {
            name: seed.name,
            host: seed.host,
            port: seed.port,
            username: seed.username,
            port_forwards: seed
                .port_forwards
                .into_iter()
                .map(|forward| SshPortForwardDraft {
                    direction: forward.direction,
                    bind_host: forward.bind_host,
                    bind_port: forward.bind_port,
                    destination_host: forward.destination_host,
                    destination_port: forward.destination_port,
                })
                .collect(),
            durable_session: DurableSessionDraft {
                enabled: seed.durable_session_enabled,
                provider: seed.durable_session_provider,
                provider_touched: true,
                session_name: seed.durable_session_name,
                session_name_touched: true,
                ..Default::default()
            },
            local_bind: LocalBindDraft::from_policy(seed.local_bind_policy),
            ..Self::default()
        }
    }

    fn from_profile(ssh: &SshProfileConfiguration) -> Self {
        let stored_credential_kind = ssh.credential_kind();
        Self {
            key_import: Default::default(),
            original_id: Some(ssh.identifier().to_owned()),
            name: ssh.identifier().to_owned(),
            host: ssh.host().to_owned(),
            port: ssh.port().to_string(),
            username: ssh.username().to_owned(),
            port_forwards: ssh
                .port_forwards()
                .iter()
                .map(SshPortForwardDraft::from_configuration)
                .collect(),
            quick_connect: format!("{}@{}:{}", ssh.username(), ssh.host(), ssh.port()),
            destination_expanded: false,
            profile_kind: ssh.profile_kind(),
            local_bind: LocalBindDraft::from_policy(ssh.local_bind_policy()),
            sftp_gui_mode: ssh.sftp_gui_mode(),
            auth_method: match stored_credential_kind {
                CredentialKind::Password => SshAuthenticationMethod::Password,
                CredentialKind::PrivateKey => SshAuthenticationMethod::PrivateKey,
            },
            password: String::new(),
            private_key: String::new(),
            key_passphrase: String::new(),
            has_stored_credential: ssh.credential_reference().is_some(),
            stored_credential_kind,
            durable_session: DurableSessionDraft::from_persistence(ssh.persistence()),
            remote_tmux_probe: Box::default(),
            error: None,
        }
    }

    fn sync_remote_durable_provider_default(
        &mut self,
        context: &egui::Context,
        configuration: &Configuration,
    ) {
        let request = self.remote_tmux_probe_request(configuration);
        self.remote_tmux_probe
            .sync(context, &mut self.durable_session, request);
    }

    fn remote_tmux_probe_request(
        &self,
        configuration: &Configuration,
    ) -> Option<RemoteTmuxProbeRequest> {
        let port: u16 = self.port.trim().parse().ok()?;
        let profile = SshConnectionProfile::new(
            HostIdentity::new(&self.host, port).ok()?,
            self.username.clone(),
            "xterm-256color",
            TerminalSize::new(80, 24).expect("profile-editor probe terminal size is valid"),
        )
        .ok()
        .and_then(|profile| self.local_bind.apply_to_profile(profile).ok())?;
        let known_host_fingerprint = configuration
            .known_host_fingerprint(profile.identity().host(), profile.identity().port())?
            .to_owned();
        let (authentication, authentication_key) = match self.auth_method {
            SshAuthenticationMethod::Password => {
                if self.password.is_empty() {
                    return None;
                }
                (
                    SshAuthentication::password(self.password.clone()),
                    RemoteTmuxProbeAuthKey::Password(self.password.clone()),
                )
            }
            SshAuthenticationMethod::PrivateKey => {
                if self.private_key.is_empty() {
                    return None;
                }
                (
                    SshLauncherForm::parse_private_key(
                        self.private_key.clone(),
                        self.key_passphrase.clone(),
                    )
                    .ok()?,
                    RemoteTmuxProbeAuthKey::PrivateKey {
                        private_key: self.private_key.clone(),
                        key_passphrase: self.key_passphrase.clone(),
                    },
                )
            }
            // Saved SSH profiles don't yet support storing a certificate
            // credential (deferred alongside certificate auth in #120), so
            // there is nothing to probe with here.
            SshAuthenticationMethod::Certificate => return None,
        };
        let key = RemoteTmuxProbeKey {
            host: profile.identity().host().to_owned(),
            port: profile.identity().port(),
            username: profile.username().to_owned(),
            known_host_fingerprint: known_host_fingerprint.clone(),
            authentication: authentication_key,
        };
        Some(RemoteTmuxProbeRequest {
            key,
            profile,
            authentication,
            known_host_fingerprint,
        })
    }

    fn build(&self, existing_profile: Option<&SshProfileConfiguration>) -> Result<Profile, String> {
        let port: u16 = self
            .port
            .trim()
            .parse()
            .map_err(|_| "SSH port must be a number between 1 and 65535".to_owned())?;
        let port_forwards = self
            .port_forwards
            .iter()
            .map(SshPortForwardDraft::build)
            .collect::<Result<Vec<_>, _>>()?;
        let profile = match self.profile_kind {
            RemoteProfileKind::Ssh => Profile::ssh(
                self.name.trim(),
                self.host.trim(),
                port,
                self.username.trim(),
                "xterm-256color",
                80,
                24,
            ),
            RemoteProfileKind::Sftp => Profile::sftp(
                self.name.trim(),
                self.host.trim(),
                port,
                self.username.trim(),
                self.sftp_gui_mode,
            ),
        }
        .map_err(|error| error.to_string())?;
        let profile = match profile {
            Profile::Ssh(ssh) if self.profile_kind == RemoteProfileKind::Ssh => Profile::Ssh(
                ssh.with_port_forwards(port_forwards)
                    .map_err(|error| error.to_string())?,
            ),
            Profile::Ssh(ssh) => Profile::Ssh(ssh),
            Profile::Local(_)
            | Profile::Serial(_)
            | Profile::DevTunnel(_)
            | Profile::DevTunnelFiles(_)
            | Profile::PowerShell(_) => {
                unreachable!("Profile::ssh returns SSH")
            }
        };
        let profile = match profile {
            Profile::Ssh(ssh) => Profile::Ssh(
                ssh.with_local_bind_policy(self.local_bind.saved_policy()?)
                    .map_err(|error| error.to_string())?,
            ),
            Profile::Local(_)
            | Profile::Serial(_)
            | Profile::DevTunnel(_)
            | Profile::DevTunnelFiles(_)
            | Profile::PowerShell(_) => {
                unreachable!("Profile::ssh returns SSH")
            }
        };
        let profile = match (self.profile_kind, self.durable_session.persistence()?) {
            (RemoteProfileKind::Ssh, Some(persistence)) => profile
                .with_persistence(persistence.provider(), persistence.session_name())
                .map_err(|error| error.to_string()),
            (RemoteProfileKind::Ssh, None) | (RemoteProfileKind::Sftp, _) => Ok(profile),
        }?;
        if let Some(existing_profile) = existing_profile {
            if let Some(reference) = existing_profile.credential_reference() {
                return profile
                    .with_credential_reference_kind(
                        reference.duplicate_for_transport(),
                        existing_profile.credential_kind(),
                    )
                    .map_err(|error| error.to_string());
            }
        }
        Ok(profile)
    }

    fn take_initial_credential(&mut self) -> Option<ProfileCredentialToStore> {
        if self.original_id.is_some() {
            return None;
        }
        match self.auth_method {
            SshAuthenticationMethod::Password if !self.password.is_empty() => {
                Some(ProfileCredentialToStore::Password(PasswordToStore::new(
                    std::mem::take(&mut self.password),
                )))
            }
            SshAuthenticationMethod::PrivateKey if !self.private_key.trim().is_empty() => {
                let passphrase = (!self.key_passphrase.is_empty())
                    .then(|| std::mem::take(&mut self.key_passphrase));
                Some(ProfileCredentialToStore::PrivateKey(
                    PrivateKeyToStore::new(std::mem::take(&mut self.private_key), passphrase),
                ))
            }
            SshAuthenticationMethod::Password
            | SshAuthenticationMethod::PrivateKey
            | SshAuthenticationMethod::Certificate => None,
        }
    }
}

fn ssh_profile_name_collides(
    configuration: &festerm_config::Configuration,
    original_id: Option<&str>,
    candidate_name: &str,
) -> bool {
    configuration
        .profile(candidate_name)
        .is_some_and(|profile| Some(profile.identifier()) != original_id)
}

#[derive(Clone)]
struct SerialProfileDraft {
    original_id: Option<String>,
    name: String,
    device: String,
    baud_rate: String,
    data_bits: festerm_config::SerialDataBits,
    parity: festerm_config::SerialParity,
    stop_bits: festerm_config::SerialStopBits,
    flow_control: festerm_config::SerialFlowControl,
    error: Option<String>,
}

impl Default for SerialProfileDraft {
    fn default() -> Self {
        Self {
            original_id: None,
            name: String::new(),
            device: String::new(),
            baud_rate: "115200".to_owned(),
            data_bits: festerm_config::SerialDataBits::Eight,
            parity: festerm_config::SerialParity::None,
            stop_bits: festerm_config::SerialStopBits::One,
            flow_control: festerm_config::SerialFlowControl::None,
            error: None,
        }
    }
}

impl SerialProfileDraft {
    fn from_profile(serial: &festerm_config::SerialProfileConfiguration) -> Self {
        Self {
            original_id: Some(serial.identifier().to_owned()),
            name: serial.identifier().to_owned(),
            device: serial.device().to_owned(),
            baud_rate: serial.baud_rate().to_string(),
            data_bits: serial.data_bits(),
            parity: serial.parity(),
            stop_bits: serial.stop_bits(),
            flow_control: serial.flow_control(),
            error: None,
        }
    }

    fn build_profile(&self) -> Result<Profile, String> {
        let baud_rate: u32 = self
            .baud_rate
            .trim()
            .parse()
            .map_err(|_| "Baud rate must be a positive number".to_owned())?;
        Profile::serial(
            self.name.trim(),
            self.device.trim(),
            baud_rate,
            self.data_bits,
            self.parity,
            self.stop_bits,
            self.flow_control,
        )
        .map_err(|error| error.to_string())
    }
}

/// The standalone Profiles management surface: list, create, edit,
/// duplicate, and delete reusable local/SSH launch definitions
/// (`docs/gui-design.md` "Profile editing").
pub(super) fn serial_enum_combo<T: Copy + PartialEq + SerialEnumLabels>(
    ui: &mut Ui,
    label: &str,
    current: &mut T,
) {
    ui.horizontal(|ui| {
        let label = ui.label(label);
        pad_to_label_lane(ui, &label);
        let combo = egui::ComboBox::from_id_salt(("serial_enum_combo", label.id))
            .selected_text(current.label())
            .show_ui(ui, |ui| {
                for (variant, variant_label) in T::all() {
                    ui.selectable_value(current, variant, variant_label);
                }
            });
        combo.response.labelled_by(label.id);
    });
}

pub(super) trait SerialEnumLabels: Sized {
    fn label(&self) -> &'static str;
    fn all() -> Vec<(Self, &'static str)>;
}

impl SerialEnumLabels for festerm_config::SerialDataBits {
    fn label(&self) -> &'static str {
        match self {
            Self::Five => "5",
            Self::Six => "6",
            Self::Seven => "7",
            Self::Eight => "8",
        }
    }
    fn all() -> Vec<(Self, &'static str)> {
        vec![
            (Self::Five, "5"),
            (Self::Six, "6"),
            (Self::Seven, "7"),
            (Self::Eight, "8"),
        ]
    }
}

impl SerialEnumLabels for festerm_config::SerialParity {
    fn label(&self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Odd => "Odd",
            Self::Even => "Even",
        }
    }
    fn all() -> Vec<(Self, &'static str)> {
        vec![
            (Self::None, "None"),
            (Self::Odd, "Odd"),
            (Self::Even, "Even"),
        ]
    }
}

impl SerialEnumLabels for festerm_config::SerialStopBits {
    fn label(&self) -> &'static str {
        match self {
            Self::One => "1",
            Self::Two => "2",
        }
    }
    fn all() -> Vec<(Self, &'static str)> {
        vec![(Self::One, "1"), (Self::Two, "2")]
    }
}

impl SerialEnumLabels for festerm_config::SerialFlowControl {
    fn label(&self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Software => "Software (XON/XOFF)",
            Self::Hardware => "Hardware (RTS/CTS)",
        }
    }
    fn all() -> Vec<(Self, &'static str)> {
        vec![
            (Self::None, "None"),
            (Self::Software, "Software (XON/XOFF)"),
            (Self::Hardware, "Hardware (RTS/CTS)"),
        ]
    }
}

fn dev_tunnel_card(
    ui: &mut Ui,
    title: &str,
    on_back: Option<&mut bool>,
    add_contents: impl FnOnce(&mut Ui),
) {
    ui.vertical(|ui| {
        ui.add_space(24.0);
        match on_back {
            Some(back) => {
                ui.horizontal(|ui| {
                    if ssh_back_button(ui).clicked() {
                        *back = true;
                    }
                    ui.add_space(8.0);
                    ui.add(egui::Label::new(egui::RichText::new(title).heading()).wrap());
                });
            }
            None => {
                ui.add(egui::Label::new(egui::RichText::new(title).heading()).wrap());
            }
        }
        ui.add_space(16.0);
        crate::software_background::show_frame(
            ui,
            egui::Frame::new()
                .fill(theme::SURFACE_TAB_INACTIVE)
                .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::same(16)),
            |ui| {
                let width = (ui.available_width() - 2.0).clamp(0.0, 720.0);
                ui.set_width(width);
                add_contents(ui);
            },
        );
    });
}

fn profile_text_edit(
    ui: &mut Ui,
    tab_id: TabId,
    field: &'static str,
    label: &str,
    value: &mut String,
) -> egui::Response {
    profile_text_edit_inner(ui, tab_id, field, label, value, false)
}

pub(super) fn profile_text_edit_with_id(
    ui: &mut Ui,
    tab_id: TabId,
    field: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    value: &mut String,
) -> egui::Response {
    profile_text_edit_inner(ui, tab_id, field, label, value, false)
}

fn profile_password_edit(
    ui: &mut Ui,
    tab_id: TabId,
    field: &'static str,
    label: &str,
    value: &mut String,
) -> egui::Response {
    profile_text_edit_inner(ui, tab_id, field, label, value, true)
}

fn profile_text_edit_inner(
    ui: &mut Ui,
    tab_id: TabId,
    field: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    value: &mut String,
    password: bool,
) -> egui::Response {
    labeled_text_edit(
        ui,
        ("profiles_form", tab_id, field),
        label,
        value,
        FieldOptions::inline().password(password),
    )
}

pub(crate) fn show_profiles(
    ui: &mut Ui,
    tab_id: TabId,
    configuration: &festerm_config::Configuration,
    pending_edit: Option<String>,
    pending_create: Option<NewProfileKind>,
    local_default_provider: PersistenceProviderKind,
) -> Option<AppCommand> {
    let state_id = profiles_state_id(tab_id);
    let mut state = ui.data(|data| {
        data.get_temp::<ProfilesScreenState>(state_id)
            .unwrap_or_default()
    });
    let mut command = None;

    if let Some(identifier) = pending_edit {
        if let Some(profile) = configuration.profile(&identifier) {
            clear_powershell_editor_secret(ui.ctx(), &mut state.mode);
            state.mode = match profile {
                Profile::DevTunnelFiles(files) => {
                    ProfilesScreenMode::EditHostFiles(HostFilesDraft::from_profile(files))
                }
                Profile::DevTunnel(tunnel) => {
                    ProfilesScreenMode::EditDevTunnel(DevTunnelProfileDraft::from_profile(tunnel))
                }
                Profile::Local(local) => {
                    ProfilesScreenMode::EditLocal(LocalProfileDraft::from_profile(local))
                }
                Profile::Ssh(ssh) => {
                    ProfilesScreenMode::EditSsh(Box::new(SshProfileDraft::from_profile(ssh)))
                }
                Profile::Serial(serial) => {
                    ProfilesScreenMode::EditSerial(SerialProfileDraft::from_profile(serial))
                }
                Profile::PowerShell(powershell) => ProfilesScreenMode::EditPowerShell(Box::new(
                    PowerShellProfileDraft::from_profile(powershell),
                )),
            };
        }
    }

    if let Some(kind) = pending_create {
        clear_powershell_editor_secret(ui.ctx(), &mut state.mode);
        state.mode = match kind {
            NewProfileKind::DevTunnelFiles => {
                ProfilesScreenMode::EditHostFiles(HostFilesDraft::default())
            }
            NewProfileKind::DevTunnel => {
                #[cfg(feature = "experimental-dev-tunnels")]
                {
                    ProfilesScreenMode::HostRecipes(Box::new(
                        host_recipes::HostRecipesState::new_editor(),
                    ))
                }
                #[cfg(not(feature = "experimental-dev-tunnels"))]
                {
                    ProfilesScreenMode::EditDevTunnel(DevTunnelProfileDraft::default())
                }
            }
            NewProfileKind::HostSetup => ProfilesScreenMode::HostSetup(HostSetupDraft::default()),
            NewProfileKind::Local => {
                ProfilesScreenMode::EditLocal(LocalProfileDraft::new(local_default_provider))
            }
            NewProfileKind::Ssh => ProfilesScreenMode::EditSsh(Box::default()),
            NewProfileKind::Sftp => {
                ProfilesScreenMode::EditSsh(Box::new(SshProfileDraft::new_sftp()))
            }
            NewProfileKind::Serial => ProfilesScreenMode::EditSerial(SerialProfileDraft::default()),
            NewProfileKind::SshFromDraft(draft) => {
                ProfilesScreenMode::EditSsh(Box::new(SshProfileDraft::from_seed(draft)))
            }
        };
    }

    let mut next_mode = None;
    ui.horizontal(|ui| {
        const SIDE_MARGIN: f32 = 26.0;
        ui.add_space(SIDE_MARGIN);
        // Match the leading space on the trailing edge so the table and the
        // search row stop short of the window edge instead of running into it.
        let content_width = (ui.available_width() - SIDE_MARGIN).max(0.0);
        ui.vertical(|ui| {
            ui.set_max_width(content_width);
    if let ProfilesScreenMode::EditSsh(draft) = &mut state.mode {
        draft.observe_key_import(ui.ctx());
    } else {
        crate::key_file_import::route(ui.ctx(), 0);
    }
    match &mut state.mode {
        #[cfg(feature = "experimental-dev-tunnels")]
        ProfilesScreenMode::HostRecipes(recipes) => {
            if recipes.show(ui, tab_id, configuration, &mut command) {
                next_mode = Some(ProfilesScreenMode::List);
            }
        }
        #[cfg(feature = "experimental-dev-tunnels")]
        ProfilesScreenMode::ImportPublicDevTunnel(draft) => {
            show_bounded_content_scroll(ui, (tab_id, "import_public_tunnel"), |ui| {
                dev_tunnel_card(ui, "Import Dev Tunnel Profile", None, |ui| {
                ssh_section_heading(ui, "Public setup JSON");
                ssh_paragraph(ui, "Paste the public setup JSON printed by the remote host. Never paste tokens or credentials.");
                ssh_paragraph(ui, "Import saves metadata only. It does not sign in, approve an account, connect, accept a changed host, or take over a session.");
                if let Some(preview) = draft.preview.clone() {
                    let destination = preview.destination();
                    ui.label(format!("Profile: {}", preview.name()));
                    ui.label(format!("Tunnel: {}.{}:{}", destination.tunnel_id, destination.cluster, destination.port));
                    ui.label(format!("Server: {}", destination.endpoint.host_id));
                    ui.label(format!("Session: {} · PID {} · generation {}", destination.target.name, destination.target.pid, destination.target.generation));
                    ui.label(format!("Host fingerprint: {}", preview.fingerprint()));
                    let duplicate = configuration.profile(preview.name()).is_some();
                    if duplicate {
                        ui.colored_label(theme::STATUS_ERROR, "A profile with this name already exists. Import will not replace it.");
                    }
                    ui.checkbox(&mut draft.confirmed, "I verified the server and fingerprint; save public profile only.");
                    ssh_paragraph(ui, "Authenticate separately after saving: open this profile's Advanced section and supply a scoped connect token privately. Native GitHub name discovery remains unqualified (#429).");
                    ui.horizontal_wrapped(|ui| {
                        let cancel = action_button(ui, ActionButtonRole::Secondary, "Cancel");
                        if draft.focus_cancel { cancel.request_focus(); draft.focus_cancel = false; }
                        if cancel.clicked() { next_mode = Some(ProfilesScreenMode::List); }
                        if action_button(ui, ActionButtonRole::Secondary, "Paste different JSON").clicked() {
                            draft.preview = None;
                            draft.confirmed = false;
                        } else if action_button_enabled(ui, draft.confirmed && !duplicate, ActionButtonRole::Accent, "Save imported profile").clicked() {
                            command = Some(AppCommand::ImportPublicDevTunnelProfile { import: preview.clone() });
                            next_mode = Some(ProfilesScreenMode::List);
                        }
                    });
                } else {
                    let input = ui.add(TextEdit::multiline(&mut *draft.text)
                        .id(egui::Id::new((tab_id, "public_tunnel_json")))
                        .hint_text("Public setup JSON")
                        .char_limit(crate::tunnel_profile_import::MAX_IMPORT_BYTES)
                        .desired_rows(8)
                        .desired_width(f32::INFINITY));
                    input.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Public setup JSON"));
                    if draft.text.len() > crate::tunnel_profile_import::MAX_IMPORT_BYTES {
                        draft.text = zeroize::Zeroizing::new(String::new());
                        draft.error = Some("Public setup JSON must be at most 64 KiB.");
                    }
                    ui.horizontal(|ui| {
                        if action_button(ui, ActionButtonRole::Secondary, "Cancel").clicked() { next_mode = Some(ProfilesScreenMode::List); }
                        if action_button(ui, ActionButtonRole::Accent, "Preview public profile").clicked() {
                            match crate::tunnel_profile_import::PublicProfileImport::parse(&draft.text) {
                                Ok(preview) => {
                                    draft.preview = Some(preview);
                                    draft.confirmed = false;
                                    draft.focus_cancel = true;
                                    draft.error = None;
                                }
                                Err(error) => draft.error = Some(error),
                            }
                            draft.text = zeroize::Zeroizing::new(String::new());
                        }
                    });
                }
                if let Some(error) = draft.error {
                    ui.colored_label(theme::STATUS_ERROR, error);
                }
                });
            });
        }
        ProfilesScreenMode::HostSetup(draft) => {
            show_bounded_content_scroll(ui, (tab_id, "dev_tunnel_host_setup"), |ui| {
                dev_tunnel_card(ui, "Set up a Dev Tunnel host", None, |ui| {
                    ssh_section_heading(ui, "Host platform");
                    ui.horizontal_wrapped(|ui| {
                        for platform in festerm_host_setup::HostPlatform::ALL {
                            ui.selectable_value(&mut draft.platform, platform, platform.label());
                        }
                    });
                    ui.checkbox(
                        &mut draft.options.takeover,
                        "Allow a remote device to take over an attached session",
                    );
                    if draft.platform == festerm_host_setup::HostPlatform::Linux {
                        ui.checkbox(
                            &mut draft.options.install_dependencies,
                            "Install missing dependencies (apt/dnf, uses sudo)",
                        );
                    }
                    ui.checkbox(
                        &mut draft.options.upgrade,
                        "Upgrade an existing host (keeps its tunnel, host key and session)",
                    );
                    ui.add_enabled_ui(!draft.options.upgrade, |ui| {
                        labeled_text_edit(
                            ui,
                            ("profiles_form", tab_id, "friendly_host_name"),
                            "Friendly host name (optional; defaults to this computer's name)",
                            &mut draft.options.friendly_name,
                            FieldOptions::stacked()
                                .hint("Raspberry Pi 5")
                                .char_limit(100),
                        );
                    });
                    ssh_section_heading(ui, "Run this on the host");
                    let mut command_text = draft.command();
                    let command_box = ui.add(
                        TextEdit::multiline(&mut command_text)
                            .id(egui::Id::new((tab_id, "host_setup_command")))
                            .font(egui::TextStyle::Monospace)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY),
                    );
                    command_box.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Install command")
                    });
                    ssh_paragraph(
                        ui,
                        "The script you can view is the exact installer shipped with this version of fesTerm, and the command pins the host bundle to this version. Review it before you run it.",
                    );
                    ui.horizontal_wrapped(|ui| {
                        if action_button(ui, ActionButtonRole::Secondary, "Copy command").clicked() {
                            ui.ctx().copy_text(draft.command());
                        }
                        if action_button(ui, ActionButtonRole::Accent, "View script").clicked() {
                            command = Some(AppCommand::OpenHostSetupScript {
                                platform: draft.platform,
                            });
                        }
                        if action_button(ui, ActionButtonRole::Secondary, "Copy script").clicked() {
                            ui.ctx().copy_text(draft.platform.script().to_owned());
                        }
                    });
                    if action_button(ui, ActionButtonRole::Secondary, "Back").clicked() {
                        next_mode = Some(ProfilesScreenMode::List);
                    }
                });
            });
        }
        ProfilesScreenMode::EditHostFiles(draft) => host_files::show(ui, tab_id, configuration, draft, &mut command, &mut next_mode),
        ProfilesScreenMode::EditDevTunnel(draft) => {
            if let Some(profile) = draft.original_id.as_deref().and_then(|id| configuration.profile(id))
                .and_then(Profile::as_dev_tunnel) {
                draft.saved = Some(Profile::DevTunnel(profile.clone()));
                draft.credential = profile.credential_reference()
                    .map(|reference| Arc::new(reference.duplicate_for_transport()));
            }
            #[cfg(feature = "experimental-dev-tunnels")]
            if let Some(account) = crate::app::tunnel_browser::take_signed_in_account(ui.ctx()) {
                draft.account = Some(account);
            }
            #[cfg(feature = "experimental-dev-tunnels")]
            if let Some(picked) = crate::app::tunnel_browser::take_picked_tunnel(ui.ctx()) {
                picked.seed_profile_name(&mut draft.name);
                draft.tunnel = picked.locator;
                if picked.account.is_some() {
                    draft.account = picked.account;
                }
            }
            let mut back_to_list = false;
            show_bounded_content_scroll(ui, (tab_id, "edit_dev_tunnel_profile"), |ui| {
                dev_tunnel_card(ui, if draft.original_id.is_some() { "Edit Dev Tunnel Profile" } else { "New Dev Tunnel Profile" }, Some(&mut back_to_list), |ui| {
                ssh_section_heading(ui, "Profile");
                ui.horizontal_wrapped(|ui| {
                    #[cfg(feature = "experimental-dev-tunnels")]
                    if draft.original_id.is_none() && action_button(ui, ActionButtonRole::Secondary, "Paste setup JSON").clicked() {
                        next_mode = Some(ProfilesScreenMode::ImportPublicDevTunnel(PublicTunnelImportDraft::default()));
                    }
                    if action_button(ui, ActionButtonRole::Secondary, "Set up a host…").clicked() {
                        next_mode = Some(ProfilesScreenMode::HostSetup(HostSetupDraft::default()));
                    }
                });
                ui.add_space(10.0);
                ui.add_enabled_ui(draft.original_id.is_none(), |ui| {
                    labeled_text_edit(ui, ("profiles_form", tab_id, "tunnel_name"), "Profile name", &mut draft.name, FieldOptions::stacked().hint("Build box"));
                });
                if !draft.legacy {
                    ui.add_space(8.0);
                    labeled_text_edit(ui, ("profiles_form", tab_id, "native_tunnel"), "Tunnel name or id", &mut draft.tunnel, FieldOptions::stacked().hint("abc123.use"));
                    ui.add_space(14.0);
                    ui.separator();
                    ui.add_space(14.0);
                    ssh_section_heading(ui, "GitHub account");
                    let selected = draft.account.as_deref().and_then(|key| configuration.account(key));
                    egui::ComboBox::from_id_salt(("profile_tunnel_account", tab_id))
                        .selected_text(selected.map(|account| format!("GitHub · {}", account.login()))
                            .unwrap_or_else(|| no_account_label(configuration.accounts()).into()))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut draft.account, None, no_account_label(configuration.accounts()));
                            for account in configuration.accounts() {
                                ui.selectable_value(
                                    &mut draft.account,
                                    Some(account.identifier().to_owned()),
                                    format!("GitHub · {}", account.login()),
                                );
                            }
                        });
                    ui.horizontal_wrapped(|ui| {
                        if action_button_enabled(ui, cfg!(feature = "experimental-dev-tunnels"), ActionButtonRole::Secondary, "Add GitHub account").clicked() {
                            command = Some(AppCommand::AddDevTunnelAccount);
                        }
                        if let Some(key) = draft.account.clone() {
                            if action_button_enabled(ui, cfg!(feature = "experimental-dev-tunnels"), ActionButtonRole::Secondary, "Pick from my tunnels").clicked() {
                                command = Some(AppCommand::BrowseDevTunnels { account: key });
                            }
                        }
                    });
                }
                ui.add_space(8.0);
                let mut auto_reconnect = !draft.manual_reconnect_only;
                ui.checkbox(&mut auto_reconnect, "Reconnect automatically")
                    .on_hover_text("When a lost connection's tab is brought back to the front, reconnect it. Never takes over another device's session.");
                draft.manual_reconnect_only = !auto_reconnect;
                ui.collapsing("Advanced", |ui| {
                    ui.checkbox(&mut draft.legacy, "Use destination file");
                    if draft.legacy {
                        profile_text_edit(ui, tab_id, "tunnel_destination", "Destination JSON file", &mut draft.destination_file);
                        ui.add(TextEdit::singleline(&mut *draft.token).password(true).char_limit(16 * 1024).hint_text("Connect token"));
                        ui.horizontal(|ui| {
                            if action_button_enabled(ui, draft.original_id.is_some() && !draft.token.is_empty() && cfg!(feature = "experimental-dev-tunnels"), ActionButtonRole::Secondary, "Store token").clicked() {
                                command = Some(AppCommand::StoreDevTunnelConnectToken {
                                    profile_id: draft.original_id.clone().expect("saved profile"),
                                    token: crate::tabs::TunnelConnectToken::new(std::mem::take(&mut *draft.token)),
                                });
                            }
                        });
                    }
                });
                if let Some(error) = &draft.error { ui.colored_label(theme::STATUS_ERROR, error); }
                ui.horizontal_wrapped(|ui| {
                    if action_button_enabled(ui, draft.pending_save.is_none(), ActionButtonRole::Accent, "Save").clicked() {
                        match draft.build() {
                            Ok(profile) => {
                                let request = profiles_state_id(tab_id).with(ui.ctx().cumulative_frame_nr());
                                draft.pending_save = Some(request);
                                draft.error = None;
                                command = Some(AppCommand::SaveDevTunnelProfile { tab_id, request, profile });
                            }
                            Err(error) => draft.error = Some(error.to_string()),
                        }
                    }
                    let can_connect = draft.pending_save.is_none()
                        && !draft.legacy
                        && !draft.tunnel.trim().is_empty()
                        && cfg!(feature = "experimental-dev-tunnels");
                    if action_button_enabled(ui, can_connect, ActionButtonRole::Secondary, "Save and Connect").clicked() {
                        match draft.build() {
                            Ok(profile) => {
                                draft.original_id = Some(profile.identifier().to_owned());
                                command = Some(AppCommand::SaveAndConnectDevTunnel { profile });
                            }
                            Err(error) => draft.error = Some(error.to_string()),
                        }
                    }
                    if action_button(ui, ActionButtonRole::Secondary, "Cancel").clicked() { next_mode = Some(ProfilesScreenMode::List); }
                });
                if !cfg!(feature = "experimental-dev-tunnels") { ssh_paragraph(ui, "Connection support requires a build with experimental-dev-tunnels enabled."); }
                });
            });
            if back_to_list { next_mode = Some(ProfilesScreenMode::List); }
        }
        ProfilesScreenMode::List => {
            let now_unix_seconds = unix_now_seconds();
            let query = state.profile_search.trim().to_lowercase();
            let visible_profiles: Vec<&Profile> = configuration
                .profiles()
                .iter()
                .filter(|profile| {
                    let item = profile_table_item(profile, configuration);
                    query.is_empty()
                        || item.label.to_lowercase().contains(&query)
                        || item.location.to_lowercase().contains(&query)
                        || item.kind.type_label().to_lowercase().contains(&query)
                        || item
                            .subtitle
                            .as_deref()
                            .is_some_and(|subtitle| subtitle.to_lowercase().contains(&query))
                })
                .collect();
            ui.vertical(|ui| {
                ui.add_space(24.0);
                #[cfg(feature = "experimental-dev-tunnels")]
                if let Some(cleanup) = ui.ctx().data(|data| {
                    data.get_temp::<std::collections::BTreeMap<String, LocalHostView>>(
                        egui::Id::new("local_host_cleanup"))
                }).filter(|rows| !rows.is_empty()) {
                    egui::CollapsingHeader::new("Local Dev Tunnel cleanup and unreferenced hosts")
                        .default_open(true).show(ui, |ui| {
                            ui.label("These locally owned records survive profile deletion. Cleanup never terminates the persistent shell.");
                            for (installation, view) in cleanup {
                                ui.group(|ui| {
                                    ui.label(format!("{installation}: {}", view.message));
                                    ui.horizontal_wrapped(|ui| {
                                        for (label, action, visible) in [
                                            ("Retry cleanup", crate::tabs::LocalHostAction::Retry, !view.busy && !view.unreferenced),
                                            ("Sign in in browser", crate::tabs::LocalHostAction::SignIn, view.sign_in && !view.busy),
                                            ("Cancel sign-in", crate::tabs::LocalHostAction::CancelSignIn, view.login_busy),
                                            ("Revoke local exposure...", crate::tabs::LocalHostAction::RevokeUnreferenced, view.unreferenced && !view.busy),
                                        ] {
                                            if visible && ui.button(label).clicked() {
                                                command = Some(AppCommand::LocalTunnelCleanup { installation: installation.clone(), action });
                                            }
                                        }
                                    });
                                });
                            }
                        });
                }
                // The table below sits inside a bounded scroll, which holds
                // back a lane for its scrollbar. This row is outside that
                // scroll, so it has to hold back the same lane or it ends
                // wider than the table it introduces.
                ui.scope(|ui| {
                    ui.set_max_width((ui.available_width() - CONTENT_SCROLLBAR_LANE).max(0.0));
                    ui.horizontal(|ui| {
                    // Lay the button out from the trailing edge so the search
                    // field absorbs the remainder exactly and the row ends
                    // flush with the table below it, whatever the button
                    // measures.
                    let new_profile = ui
                        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let new_profile = launcher_dropdown_button(
                                ui,
                                Icon::NewProfile,
                                "New Profile",
                                Some("New Profile"),
                                true,
                            );
                            ui.add_space(16.0);
                            show_profile_search_field(
                                ui,
                                ui.available_width().max(120.0),
                                &mut state.profile_search,
                            );
                            new_profile
                        })
                        .inner;
                    egui::Popup::menu(&new_profile).show(|ui| {
                        for (label, mode) in [
                            (
                                "Local",
                                ProfilesScreenMode::EditLocal(LocalProfileDraft::new(
                                    local_default_provider,
                                )),
                            ),
                            ("SSH", ProfilesScreenMode::EditSsh(Box::default())),
                            ("Dev Tunnel", {
                                #[cfg(feature = "experimental-dev-tunnels")]
                                { ProfilesScreenMode::HostRecipes(Box::new(host_recipes::HostRecipesState::new_editor())) }
                                #[cfg(not(feature = "experimental-dev-tunnels"))]
                                { ProfilesScreenMode::EditDevTunnel(DevTunnelProfileDraft::default()) }
                            }),
                            ("Legacy single-session Dev Tunnel", ProfilesScreenMode::EditDevTunnel(DevTunnelProfileDraft::default())),
                            ("Dev Tunnels Files", ProfilesScreenMode::EditHostFiles(HostFilesDraft::default())),
                            ("SFTP", ProfilesScreenMode::EditSsh(Box::new(SshProfileDraft::new_sftp()))),
                            (
                                "Serial",
                                ProfilesScreenMode::EditSerial(SerialProfileDraft::default()),
                            ),
                            ("PowerShell", ProfilesScreenMode::EditPowerShell(Box::default())),
                        ] {
                            if matches!(mode, ProfilesScreenMode::EditDevTunnel(_) | ProfilesScreenMode::EditHostFiles(_))
                                && !cfg!(feature = "experimental-dev-tunnels")
                            {
                                continue;
                            }
                            if ui.button(label).clicked() {
                                next_mode = Some(mode.clone());
                                ui.close();
                            }
                        }
                    });
                });
                });
                #[cfg(feature = "experimental-dev-tunnels")]
                {
                    ui.add_space(8.0);
                    if action_button(ui, ActionButtonRole::Secondary, "Dev Tunnel profiles").clicked() {
                        next_mode = Some(ProfilesScreenMode::HostRecipes(Box::default()));
                    }
                }
                ui.add_space(28.0);

                if configuration.profiles().is_empty() {
                    ui.add_space(12.0);
                    ui.label("No profiles saved yet.");
                    return;
                }

                // The table grows with the profile list, so it needs the same
                // viewport-measured scroll budget the profile editors use.
                show_bounded_content_scroll(ui, (tab_id, "profiles_list_scroll"), |ui| {
                let table_width = ui.available_width().max(0.0);
                crate::software_background::show_frame(
                    ui,
                    egui::Frame::new()
                    .fill(theme::SURFACE_PANEL)
                    .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                    .corner_radius(LAUNCHER_PANEL_CORNER)
                    .inner_margin(egui::Margin::symmetric(0, 12)),
                    |ui| {
                        ui.set_width(table_width);
                        let options = ProfileTableOptions::profiles(table_width);
                        show_profile_column_headers(ui, table_width, table_width, options);
                        if visible_profiles.is_empty() {
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                ui.add_space(table_width * options.column_origins[0]);
                                ui.label(
                                    egui::RichText::new("No profiles match this search.")
                                        .size(LAUNCHER_BODY_TEXT_SIZE)
                                        .color(theme::TEXT_MUTED),
                                );
                            });
                            return;
                        }
                        for profile in visible_profiles {
                            let item = profile_table_item(profile, configuration);
                            let row = show_profile_row(
                                ui,
                                table_width,
                                &item,
                                false,
                                now_unix_seconds,
                                options,
                                ProfileTableMenu::Profiles,
                            );
                            row.response.dnd_set_drag_payload(item.identifier.clone());
                            if let Some(action) = row.action {
                                match action {
                                    ProfileTableAction::Connect => {
                                        command = Some(item.connect_command());
                                    }
                                    ProfileTableAction::OpenSftpFileManager => {
                                        command = Some(
                                            AppCommand::OpenConfiguredSftpFileManagerProfile {
                                                profile_id: item.identifier.clone(),
                                            },
                                        );
                                    }
                                    ProfileTableAction::Edit => {
                                        next_mode = Some(match profile {
                                            Profile::DevTunnelFiles(files) => ProfilesScreenMode::EditHostFiles(HostFilesDraft::from_profile(files)),
                                            Profile::DevTunnel(tunnel) => ProfilesScreenMode::EditDevTunnel(DevTunnelProfileDraft::from_profile(tunnel)),
                                            Profile::Local(local) => ProfilesScreenMode::EditLocal(
                                                LocalProfileDraft::from_profile(local),
                                            ),
                                            Profile::Ssh(ssh) => ProfilesScreenMode::EditSsh(
                                               Box::new(SshProfileDraft::from_profile(ssh)),
                                            ),
                                            Profile::Serial(serial) => ProfilesScreenMode::EditSerial(
                                                SerialProfileDraft::from_profile(serial),
                                            ),
                                            Profile::PowerShell(powershell) => {
                                                ProfilesScreenMode::EditPowerShell(Box::new(
                                                    PowerShellProfileDraft::from_profile(
                                                        powershell,
                                                    ),
                                                ))
                                            }
                                        });
                                    }
                                    ProfileTableAction::Duplicate => {
                                        let duplicate_name = format!("{}-copy", item.identifier);
                                        next_mode = Some(match profile {
                                            Profile::DevTunnelFiles(files) => {
                                                let mut draft = HostFilesDraft::from_profile(files);
                                                draft.original_id = None; draft.name = duplicate_name;
                                                ProfilesScreenMode::EditHostFiles(draft)
                                            }
                                            Profile::DevTunnel(tunnel) => {
                                                let mut draft = DevTunnelProfileDraft::from_profile(tunnel);
                                                draft.original_id = None;
                                                draft.name = duplicate_name;
                                                // Duplication never silently shares another profile's credential.
                                                draft.credential = None;
                                                draft.saved = None;
                                                ProfilesScreenMode::EditDevTunnel(draft)
                                            }
                                            Profile::Local(local) => {
                                                ProfilesScreenMode::EditLocal(LocalProfileDraft::duplicate_from_profile(local, duplicate_name))
                                            }
                                            Profile::Ssh(ssh) => {
                                                let mut draft = SshProfileDraft::from_profile(ssh);
                                                draft.original_id = None;
                                                draft.name = duplicate_name;
                                                ProfilesScreenMode::EditSsh(Box::new(draft))
                                            }
                                            Profile::Serial(serial) => {
                                                let mut draft = SerialProfileDraft::from_profile(serial);
                                                draft.original_id = None;
                                                draft.name = duplicate_name;
                                                ProfilesScreenMode::EditSerial(draft)
                                            }
                                            Profile::PowerShell(powershell) => {
                                                let mut draft =
                                                    PowerShellProfileDraft::from_profile(powershell);
                                                draft.original_id = None;
                                                draft.name = duplicate_name;
                                                draft.credential_reference = None;
                                                ProfilesScreenMode::EditPowerShell(Box::new(draft))
                                            }
                                        });
                                    }
                                    ProfileTableAction::Delete => {
                                        next_mode = Some(ProfilesScreenMode::ConfirmDelete {
                                            identifier: item.identifier.clone(),
                                            references: configuration
                                                .workspace_tab_references(&item.identifier),
                                            focus_cancel: true,
                                        });
                                    }
                                    ProfileTableAction::LauncherCrossover(_) => unreachable!(
                                        "profiles table does not expose launcher crossover actions"
                                    ),
                                }
                            }
                            let row_rect = row.response.rect;
                            if let Some(dragged) = egui::DragAndDrop::payload::<String>(ui.ctx()) {
                                let released = ui.input(|i| i.pointer.any_released());
                                if let Some(pointer_pos) = ui.ctx().pointer_interact_pos() {
                                    if *dragged != item.identifier
                                        && released
                                        && row_rect.contains(pointer_pos)
                                    {
                                        command = Some(AppCommand::ReorderProfiles {
                                            moved: (*dragged).clone(),
                                            before: Some(item.identifier.clone()),
                                        });
                                    }
                                }
                            }
                        }
                        let (end_rect, _) =
                            ui.allocate_exact_size(vec2(table_width, 12.0), Sense::hover());
                        if let Some(dragged) = egui::DragAndDrop::payload::<String>(ui.ctx()) {
                            let released = ui.input(|i| i.pointer.any_released());
                            if let Some(pointer_pos) = ui.ctx().pointer_interact_pos() {
                                if released
                                    && configuration.profiles().last().is_some_and(|last| {
                                        last.identifier() != dragged.as_str()
                                    })
                                    && end_rect.contains(pointer_pos)
                                {
                                    command = Some(AppCommand::ReorderProfiles {
                                        moved: (*dragged).clone(),
                                        before: None,
                                    });
                                }
                            }
                        }
                    });
                });
            });
        }
        ProfilesScreenMode::EditLocal(draft) => {
            let hosting = draft
                .original_id
                .as_deref()
                .map(|id| local_host_view(ui.ctx(), id))
                .unwrap_or_default();
            if !draft.hosting_initialized {
                draft.expose = hosting.enabled;
                draft.hosting_initialized = true;
            }
            show_bounded_content_scroll(ui, (tab_id, "edit_local_profile_scroll"), |ui| {
                ui.vertical(|ui| {
                    ui.add_space(24.0);
                    ui.heading(if draft.original_id.is_some() {
                        "Edit Local Profile"
                    } else {
                        "New Local Profile"
                    });
                    ui.add_space(16.0);
                    crate::software_background::show_frame(
                        ui,
                        egui::Frame::new()
                        .fill(theme::SURFACE_TAB_INACTIVE)
                        .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::same(16)),
                        |ui| {
                        ui.set_width(340.0);
                        ssh_section_heading(ui, "Profile");
                        if profile_text_edit(ui, tab_id, "name", "Name", &mut draft.name).changed()
                            && draft.original_hosting.is_none()
                        {
                            draft
                                .durable_session
                                .sync_session_name_from_profile_name(&draft.name);
                        }
                        local_executable_field(
                            ui,
                            profiles_state_id(tab_id).with("executable_autocomplete"),
                            &mut draft.executable,
                        );
                        profile_text_edit(
                            ui,
                            tab_id,
                            "arguments",
                            "Arguments (space-separated)",
                            &mut draft.arguments,
                        );
                        local_working_directory_field(
                            ui,
                            profiles_state_id(tab_id).with("working_directory_autocomplete"),
                            &mut draft.working_directory,
                        );
                        ui.add_space(10.0);
                        ssh_section_heading(ui, "Durable session");
                        show_durable_session_controls(
                            ui,
                            tab_id,
                            &mut draft.durable_session,
                            DurableSessionTarget::Local,
                            DurableSessionLayout::Inline,
                            false,
                        );
                        ssh_paragraph(
                            ui,
                            "Available only on saved Local profiles. The built-in Local Shell always starts a fresh plain shell.",
                        );
                        #[cfg(feature = "experimental-dev-tunnels")]
                        {
                            #[cfg(feature = "local-host-settings")]
                            if !hosting.legacy {
                                if let Some(action) = local_remote_access_controls(ui, draft) {
                                    command = Some(action);
                                }
                            }
                            if hosting.legacy && draft.original_id.is_some() {
                                ui.collapsing("Legacy per-profile tunnel", |ui| {
                                    ui.checkbox(&mut draft.expose, "Keep legacy tunnel sharing enabled");
                                    if !hosting.message.is_empty() {
                                        ssh_paragraph(ui, &hosting.message);
                                    }
                                });
                                if hosting.legacy && draft.original_id.is_some() {
                                    ui.collapsing("Legacy per-profile tunnel status and cleanup", |ui| {
                                    if let Some(share) = &hosting.share {
                                        if ui.button("Copy legacy connection details").clicked() {
                                            ui.ctx().copy_text(share.clone());
                                        }
                                    }
                                    if let Some(profile_id) = &draft.original_id {
                                    ui.horizontal_wrapped(|ui| {
                                        use crate::tabs::LocalHostAction;
                                        for (label, action, visible) in [
                                            ("Sign in in browser", LocalHostAction::SignIn, hosting.sign_in && !hosting.busy),
                                            ("Cancel sign-in", LocalHostAction::CancelSignIn, hosting.login_busy),
                                            ("Retry hosting / cleanup", LocalHostAction::Retry, !hosting.busy && draft.original_hosting.is_some()),
                                            ("Recreate missing tunnel", LocalHostAction::RecreateMissing, hosting.recreate),
                                            ("Start a new persistent shell and expose it", LocalHostAction::NewShell, hosting.new_shell),
                                            ("Take over session...", LocalHostAction::TakeOver, hosting.takeover && !hosting.busy),
                                        ] {
                                            if visible && ui.button(label).clicked() {
                                                command = Some(AppCommand::LocalTunnelHost {
                                                    profile_id: profile_id.clone(),
                                                    action,
                                                });
                                            }
                                        }
                                    });
                                    }
                                    });
                                }
                            }
                        }
                        if let Some(error) = &draft.error {
                            ui.add_space(6.0);
                            ui.colored_label(theme::STATUS_ERROR, error);
                        }
                        ui.add_space(12.0);
                        {
                            let (cancel, save) =
                                profile_editor_actions(ui, draft.pending_save.is_none());
                            if save.clicked() {
                                match draft.build() {
                                    Ok(profile) => {
                                        if draft.expose || draft.original_hosting.is_some() {
                                            let request = egui::Id::new(("save_local_hosting", tab_id, draft.generation))
                                                .with(ui.ctx().cumulative_frame_nr());
                                            draft.pending_save = Some(request);
                                            command = Some(AppCommand::SaveLocalProfile {
                                                tab_id,
                                                request,
                                                original_id: draft.original_id.clone(),
                                                profile,
                                                expose: draft.expose,
                                                explicit_enable: draft.explicit_enable,
                                            });
                                        } else if let Err(error) = configuration
                                            .validate_hosted_session_name(
                                                draft.original_id.as_deref(),
                                                &profile,
                                                false,
                                            )
                                        {
                                            draft.error = Some(error.to_string());
                                        } else {
                                            command = Some(AppCommand::SaveProfile { profile });
                                            next_mode = Some(ProfilesScreenMode::List);
                                        }
                                    }
                                    Err(_) => {
                                        draft.error = Some(
                                            "Enter a name and a non-empty executable.".to_owned(),
                                        );
                                    }
                                }
                            }
                            if cancel.clicked() {
                                next_mode = Some(ProfilesScreenMode::List);
                            }
                        }
                        });
                });
            });
        }
        ProfilesScreenMode::EditSsh(draft) => {
            ui.vertical(|ui| {
                ui.add_space(24.0);
                ui.heading(match (draft.profile_kind, draft.original_id.is_some()) {
                    (RemoteProfileKind::Ssh, true) => "Edit SSH Profile",
                    (RemoteProfileKind::Ssh, false) => "New SSH Profile",
                    (RemoteProfileKind::Sftp, true) => "Edit SFTP Profile",
                    (RemoteProfileKind::Sftp, false) => "New SFTP Profile",
                });
                ui.add_space(16.0);
                crate::software_background::show_frame(
                    ui,
                    egui::Frame::new()
                    .fill(theme::SURFACE_TAB_INACTIVE)
                    .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin::same(16)),
                    |ui| {
                        ui.set_width(340.0);
                        // Private-key authentication adds a tall multiline
                        // secret field that can otherwise push Save/Cancel
                        // below the window's bottom edge. Rather than
                        // wrapping the whole bordered panel in a scroll area
                        // (which either grows it to fill whatever height the
                        // surrounding layout happens to report as
                        // "available" — collapsing it to a sliver in
                        // practice — or clips the panel's own border), only
                        // the fields scroll, *inside* the panel; the panel
                        // itself keeps its natural (small-form) height and
                        // only grows a scrollbar once content would run past
                        // the actual window height. `available_height()` is
                        // unreliable here: this Frame auto-sizes to its
                        // content, so on the pass that decides how tall to
                        // make itself its own max_rect is degenerate (zero
                        // height) -- a chicken-and-egg problem for any
                        // auto-sizing container in immediate mode. Instead,
                        // measure the *absolute* remaining space in the real
                        // viewport: the current cursor's vertical position
                        // (screen coordinates, valid even when max_rect
                        // isn't) down to the bottom of the window, minus
                        // room for the Save/Cancel row below -- and, if the
                        // bottom status bar is showing, its exact reserved
                        // area (queried directly from its own persisted
                        // panel state rather than guessed) so the panel
                        // never overlaps it.
                        let panel_top = ui.cursor().top();
                        let mut viewport_bottom = ui.ctx().content_rect().bottom();
                        if let Some(status_bar) = egui::containers::panel::PanelState::load(
                            ui.ctx(),
                            egui::Id::new("status_bar"),
                        ) {
                            viewport_bottom = viewport_bottom.min(status_bar.outer_rect.top());
                        }
                        let scroll_max_height = (viewport_bottom - panel_top - 56.0).max(120.0);
                        // `ScrollArea` computes its own available space via
                        // `ui.available_rect_before_wrap()`, which is
                        // degenerate (zero height) here because the
                        // enclosing Frame hasn't settled on its own size
                        // yet -- an auto-sizing container doesn't know its
                        // height until after its content is laid out. Give
                        // the scroll area its own child `Ui` with a real
                        // (non-degenerate) max_rect reflecting the budget we
                        // just computed, so its internal sizing sees actual
                        // numbers instead of zero. Unlike `set_min_height`,
                        // this doesn't force the surrounding Frame to grow:
                        // the child `Ui`'s *allocated* size still comes from
                        // what was actually drawn, so the panel keeps
                        // shrinking to fit short content and only grows a
                        // scrollbar when content would truly overflow.
                        let scroll_rect = egui::Rect::from_min_size(
                            ui.cursor().min,
                            egui::vec2(ui.available_width(), scroll_max_height),
                        );
                        ui.scope_builder(egui::UiBuilder::new().max_rect(scroll_rect), |ui| {
                            configure_content_scrollbar(ui);
                            ScrollArea::vertical()
                            .id_salt((tab_id, "edit_ssh_profile_scroll"))
                            .max_height(scroll_max_height)
                            .show(ui, |ui| {
                                ui.set_max_width(
                                    (ui.available_width() - CONTENT_SCROLLBAR_LANE).max(0.0),
                                );
                                // Name belongs to the profile, not the
                                // destination, and heads its own section
                                // the way the Local and Serial editors do.
                                ssh_section_heading(ui, "Profile");
                                if profile_text_edit(ui, tab_id, "name", "Name", &mut draft.name)
                                    .changed()
                                {
                                    draft
                                        .durable_session
                                        .sync_session_name_from_profile_name(&draft.name);
                                }
                                ui.add_space(6.0);
                                // The same destination pane the launchers
                                // use, so the shorthand notation, field
                                // order and focus behave identically here.
                                DestinationPane::new(
                                    draft.destination(),
                                    tab_id,
                                    "profiles_form",
                                    FieldStyle::Inline,
                                )
                                .show(ui, false);
                                ui.add_space(10.0);
                                ssh_section_heading(ui, "Source address");
                                show_local_bind_draft(
                                    ui,
                                    &mut draft.local_bind,
                                    true,
                                    ("profiles_source", tab_id),
                                );
                                if draft.profile_kind == RemoteProfileKind::Sftp {
                                    ui.add_space(10.0);
                                    ui.checkbox(
                                        &mut draft.sftp_gui_mode,
                                        "Use graphical file manager",
                                    );
                                    ssh_paragraph(
                                        ui,
                                        "On by default. Turn this off to launch the terminal SFTP command surface.",
                                    );
                                } else {
                                    ui.add_space(10.0);
                                    ssh_section_heading(ui, "Durable session");
                                    draft.sync_remote_durable_provider_default(
                                        ui.ctx(),
                                        configuration,
                                    );
                                    show_durable_session_controls(
                                        ui,
                                        tab_id,
                                        &mut draft.durable_session,
                                        DurableSessionTarget::Remote,
                                        DurableSessionLayout::Inline,
                                        false,
                                    );
                                    ui.add_space(10.0);
                                    ssh_section_heading(ui, "Port forwards");
                                    show_port_forward_drafts(
                                        ui,
                                        tab_id,
                                        "ssh_profile_port_forward",
                                        &mut draft.port_forwards,
                                    );
                                }
                                ui.add_space(10.0);
                                ssh_section_heading(ui, "Authentication");
                                ui.horizontal(|ui| {
                                    ui.radio_value(
                                        &mut draft.auth_method,
                                        SshAuthenticationMethod::Password,
                                        "Password authentication",
                                    );
                                    ui.radio_value(
                                        &mut draft.auth_method,
                                        SshAuthenticationMethod::PrivateKey,
                                        "Private-key authentication",
                                    );
                                });
                                ui.add_space(4.0);
                                match draft.auth_method {
                                    SshAuthenticationMethod::Password => {
                                        ssh_paragraph(
                                            ui,
                                            if draft.has_stored_credential
                                                && draft.stored_credential_kind
                                                    == CredentialKind::Password
                                            {
                                                "A password is stored in native secure storage for this profile. Enter a new one below to replace it."
                                            } else if draft.original_id.is_some() {
                                                "Enter a password to remember it in native secure storage, or leave this blank to be prompted at connect time."
                                            } else {
                                                "Enter a password to save it in native secure storage with this profile, or leave this blank to be prompted at connect time."
                                            },
                                        );
                                        ui.add_space(4.0);
                                        profile_password_edit(
                                            ui,
                                            tab_id,
                                            "password",
                                            "Password",
                                            &mut draft.password,
                                        );
                                        if let Some(profile_id) = draft.original_id.clone() {
                                            ui.add_space(4.0);
                                            if ui
                                                .add_enabled(
                                                    !draft.password.is_empty(),
                                                    egui::Button::new("Save password"),
                                                )
                                                .clicked()
                                            {
                                                command =
                                                    Some(AppCommand::StoreProfilePassword {
                                                        profile_id,
                                                        password: PasswordToStore::new(
                                                            std::mem::take(&mut draft.password),
                                                        ),
                                                    });
                                                draft.has_stored_credential = true;
                                                draft.stored_credential_kind =
                                                    CredentialKind::Password;
                                            }
                                        }
                                    }
                                    SshAuthenticationMethod::PrivateKey => {
                                        ssh_paragraph(
                                            ui,
                                            if draft.has_stored_credential
                                                && draft.stored_credential_kind
                                                    == CredentialKind::PrivateKey
                                            {
                                                "A private key is stored in native secure storage for this profile. Enter a new one below to replace it."
                                            } else if draft.original_id.is_some() {
                                                "Enter an OpenSSH private key to remember it in native secure storage."
                                            } else {
                                                "Enter an OpenSSH private key to save it in native secure storage with this profile."
                                            },
                                        );
                                        ui.add_space(4.0);
                                        if ssh_multiline_secret_text_edit(
                                            ui,
                                            tab_id,
                                            "private_key",
                                            "OpenSSH private key",
                                            &mut draft.private_key,
                                        ).changed() { draft.key_import.changed(); }
                                        crate::key_file_import::button(ui, &draft.key_import);
                                        if profile_password_edit(
                                            ui,
                                            tab_id,
                                            "key_passphrase",
                                            "Key passphrase (optional)",
                                            &mut draft.key_passphrase,
                                        ).changed() { draft.key_import.changed(); }
                                        if let Some(profile_id) = draft.original_id.clone() {
                                            ui.add_space(4.0);
                                            if ui
                                                .add_enabled(
                                                    !draft.private_key.trim().is_empty(),
                                                    egui::Button::new("Save private key"),
                                                )
                                                .clicked()
                                            {
                                                let passphrase =
                                                    if draft.key_passphrase.is_empty() {
                                                        None
                                                    } else {
                                                        Some(std::mem::take(
                                                            &mut draft.key_passphrase,
                                                        ))
                                                    };
                                                command =
                                                    Some(AppCommand::StoreProfilePrivateKey {
                                                        profile_id,
                                                        private_key: PrivateKeyToStore::new(
                                                            std::mem::take(
                                                                &mut draft.private_key,
                                                            ),
                                                            passphrase,
                                                        ),
                                                    });
                                                draft.has_stored_credential = true;
                                                draft.stored_credential_kind =
                                                    CredentialKind::PrivateKey;
                                            }
                                        }
                                    }
                                    SshAuthenticationMethod::Certificate => {
                                        ssh_paragraph(
                                            ui,
                                            "Certificate authentication is available only for one-off SSH and terminal SFTP quick-connect launches. Saved profiles still support storing passwords or private keys only.",
                                        );
                                    }
                                }
                            });
                        });
                        // Kept outside the scroll area (but still inside the
                        // bordered panel) so Save/Cancel — and any error —
                        // stay pinned and reachable without scrolling, even
                        // when the fields above are tall enough to scroll.
                        if let Some(error) = &draft.error {
                            ui.add_space(6.0);
                            ui.colored_label(theme::STATUS_ERROR, error);
                        }
                        ui.add_space(12.0);
                        {
                            let (cancel, save) = profile_editor_actions(ui, true);
                            if save.clicked() {
                                draft.key_import.changed();
                                let trimmed_name = draft.name.trim();
                                if ssh_profile_name_collides(
                                    configuration,
                                    draft.original_id.as_deref(),
                                    trimmed_name,
                                ) {
                                    draft.error = Some(format!(
                                        "A profile named '{}' already exists.",
                                        trimmed_name
                                    ));
                                    return;
                                }
                                let existing_profile = draft
                                    .original_id
                                    .as_deref()
                                    .and_then(|identifier| configuration.profile(identifier))
                                    .and_then(Profile::as_ssh);
                                match draft.build(existing_profile) {
                                    Ok(profile) => {
                                        command =
                                            Some(match draft.take_initial_credential() {
                                                Some(credential) => {
                                                    AppCommand::SaveProfileWithCredential {
                                                        profile,
                                                        credential,
                                                    }
                                                }
                                                None => AppCommand::SaveProfile { profile },
                                            });
                                        next_mode = Some(ProfilesScreenMode::List);
                                    }
                                    Err(error) => draft.error = Some(error),
                                }
                            }
                            if cancel.clicked() {
                                next_mode = Some(ProfilesScreenMode::List);
                            }
                        }
                    });
            });
        }
        ProfilesScreenMode::EditPowerShell(draft) => {
            let credential_target = (
                draft.transport,
                draft.host.clone(),
                draft.port.clone(),
                draft.username.clone(),
                draft.domain.clone(),
                draft.configuration_name.clone(),
                draft.trusted_ca_file.clone(),
                draft.ssh_host_key_fingerprint.clone(),
                draft.ssh_subsystem.clone(),
            );
            show_bounded_content_scroll(ui, (tab_id, "powershell_profile_editor"), |ui| {
              ui.vertical(|ui| {
                    ui.add_space(24.0);
                    ui.heading(if draft.original_id.is_some() {
                        "Edit PowerShell Profile"
                    } else {
                        "New PowerShell Profile"
                    });
                    ui.label("Experimental native PSRP profile. HTTPS/NTLM is the default; SSH requires an explicit pinned host key.");
                    ui.add_space(16.0);
                    egui::Frame::new()
                        .fill(theme::SURFACE_TAB_INACTIVE)
                        .stroke(Stroke::new(1.0, theme::BORDER_SUBTLE))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::same(16))
                        .show(ui, |ui| {
                            ui.set_max_width(520.0_f32.min(ui.available_width()));
                            profile_text_edit(ui, tab_id, "ps_name", "Name", &mut draft.name);
                            ui.horizontal(|ui| {
                                let was = draft.transport;
                                ui.radio_value(
                                    &mut draft.transport,
                                    festerm_config::PowerShellTransport::Https,
                                    "HTTPS/NTLM",
                                );
                                ui.radio_value(
                                    &mut draft.transport,
                                    festerm_config::PowerShellTransport::Ssh,
                                    "SSH subsystem",
                                );
                                if draft.transport != was {
                                    match draft.transport {
                                        festerm_config::PowerShellTransport::Https => {
                                            draft.port = "5986".to_owned();
                                        }
                                        festerm_config::PowerShellTransport::Ssh => {
                                            draft.port = "22".to_owned();
                                        }
                                    }
                                }
                            });
                            let host_label = match draft.transport {
                                festerm_config::PowerShellTransport::Https => "HTTPS host",
                                festerm_config::PowerShellTransport::Ssh => "SSH host",
                            };
                            profile_text_edit(ui, tab_id, "ps_host", host_label, &mut draft.host);
                            profile_text_edit(ui, tab_id, "ps_port", "Port", &mut draft.port);
                            profile_text_edit(ui, tab_id, "ps_user", "Username", &mut draft.username);
                            match draft.transport {
                                festerm_config::PowerShellTransport::Https => {
                                    profile_text_edit(ui, tab_id, "ps_domain", "Domain (optional)", &mut draft.domain);
                                    profile_text_edit(
                                        ui,
                                        tab_id,
                                        "ps_config",
                                        "Configuration",
                                        &mut draft.configuration_name,
                                    );
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Windows PowerShell").clicked() {
                                            draft.configuration_name =
                                                festerm_powershell::PowerShellEndpoint::WINDOWS_POWERSHELL_CONFIGURATION_NAME
                                                    .to_owned();
                                        }
                                        if ui.small_button("PowerShell 7").clicked() {
                                            draft.configuration_name =
                                                festerm_powershell::PowerShellEndpoint::POWERSHELL_7_CONFIGURATION_NAME
                                                    .to_owned();
                                        }
                                    });
                                    ssh_paragraph(
                                        ui,
                                        "PowerShell 7 and custom/JEA names are exact HTTPS endpoint selections: the target must have registered them; there is no fallback.",
                                    );
                                    profile_text_edit(
                                        ui,
                                        tab_id,
                                        "ps_ca",
                                        "Trusted CA PEM file (optional)",
                                        &mut draft.trusted_ca_file,
                                    );
                                }
                                festerm_config::PowerShellTransport::Ssh => {
                                    profile_text_edit(
                                        ui,
                                        tab_id,
                                        "ps_ssh_pin",
                                        "Pinned host key (SHA256)",
                                        &mut draft.ssh_host_key_fingerprint,
                                    );
                                    profile_text_edit(
                                        ui,
                                        tab_id,
                                        "ps_ssh_subsystem",
                                        "Subsystem",
                                        &mut draft.ssh_subsystem,
                                    );
                                    ssh_paragraph(
                                        ui,
                                        "SSH mode opens the exact subsystem over native SSH with a pinned host key. It does not prompt for unknown hosts, reconnect, or enable remote listeners.",
                                    );
                                }
                            }
                            ui.add_space(8.0);
                            show_local_bind_draft(ui, &mut draft.local_bind, true, (tab_id, "ps"));
                            ui.add_space(8.0);
                            let target_changed = credential_target != (
                                draft.transport,
                                draft.host.clone(),
                                draft.port.clone(),
                                draft.username.clone(),
                                draft.domain.clone(),
                                draft.configuration_name.clone(),
                                draft.trusted_ca_file.clone(),
                                draft.ssh_host_key_fingerprint.clone(),
                                draft.ssh_subsystem.clone(),
                            );
                            if target_changed && !draft.password.is_empty() {
                                draft.password.clear();
                                clear_secret_widget(ui.ctx(), draft.password_widget_id);
                                draft.error = Some("Endpoint changed; enter the password again.".to_owned());
                            }
                            ui.label(if draft.credential_reference.is_some() {
                                "A password is stored in native secure storage. Leave blank to keep it."
                            } else {
                                "Optionally save a password in native secure storage; blank means prompt on connect."
                            });
                            let label = ui.label("Password to save");
                            let response = ui.add(egui::TextEdit::singleline(&mut draft.password)
                                .password(true).sensitive(true).id(draft.password_widget_id)
                                .char_limit(4096)).labelled_by(label.id);
                            if response.changed()
                                && draft.error.as_deref() == Some("Endpoint changed; enter the password again.")
                            {
                                draft.error = None;
                            }
                            if let Some(error) = &draft.error {
                                ui.colored_label(theme::STATUS_ERROR, error);
                            }
                            ui.add_space(12.0);
                            {
                                let (cancel, save) = profile_editor_actions(ui, true);
                                if cancel.clicked() {
                                    next_mode = Some(ProfilesScreenMode::List);
                                }
                                if save.clicked() {
                                    match draft.build() {
                                        Ok(profile) => {
                                            command = Some(if draft.password.is_empty() {
                                                AppCommand::SaveProfile { profile }
                                            } else {
                                                AppCommand::SaveProfileWithCredential {
                                                    profile,
                                                    credential: crate::tabs::ProfileCredentialToStore::Password(
                                                        PasswordToStore::new(draft.password.take()),
                                                    ),
                                                }
                                            });
                                            next_mode = Some(ProfilesScreenMode::List);
                                        }
                                        Err(error) => draft.error = Some(error),
                                    }
                                }
                            }
                        });
            });
            });
        }
        ProfilesScreenMode::EditSerial(draft) => {
            show_bounded_content_scroll(ui, (tab_id, "serial_profile_editor"), |ui| {
            ui.vertical(|ui| {
                ui.add_space(24.0);
                let heading = if draft.original_id.is_some() {
                    "Edit Serial Profile"
                } else {
                    "New Serial Profile"
                };
                ui.heading(heading);
                ui.add_space(12.0);
                profile_text_edit(ui, tab_id, "serial_name", "Name", &mut draft.name);
                profile_text_edit(ui, tab_id, "serial_device", "Device", &mut draft.device);
                profile_text_edit(
                    ui,
                    tab_id,
                    "serial_baud_rate",
                    "Baud rate",
                    &mut draft.baud_rate,
                );
                ui.add_space(8.0);
                serial_enum_combo(ui, "Data bits", &mut draft.data_bits);
                serial_enum_combo(ui, "Parity", &mut draft.parity);
                serial_enum_combo(ui, "Stop bits", &mut draft.stop_bits);
                serial_enum_combo(ui, "Flow control", &mut draft.flow_control);
                if let Some(error) = &draft.error {
                    ui.add_space(8.0);
                    ui.colored_label(theme::STATUS_ERROR, error.as_str());
                }
                ui.add_space(12.0);
                {
                    let (cancel, save) = profile_editor_actions(ui, true);
                    if save.clicked() {
                        match draft.build_profile() {
                            Ok(profile) => {
                                command = Some(AppCommand::SaveProfile { profile });
                                next_mode = Some(ProfilesScreenMode::List);
                            }
                            Err(error) => draft.error = Some(error),
                        }
                    }
                    if cancel.clicked() {
                        next_mode = Some(ProfilesScreenMode::List);
                    }
                }
            });
            });
        }
        ProfilesScreenMode::ConfirmDelete {
            identifier,
            references,
            focus_cancel,
        } => {
            ui.vertical(|ui| {
                ui.add_space(24.0);
                ui.heading("Delete profile?");
                ui.label(format!("This will permanently delete \"{identifier}\"."));
                if *references > 0 {
                    ui.colored_label(
                        theme::STATUS_ERROR,
                        format!(
                            "{references} saved workspace tab{} currently launch{} from this profile and will block deletion until removed.",
                            if *references == 1 { "" } else { "s" },
                            if *references == 1 { "s" } else { "" },
                        ),
                    );
                }
                ui.add_space(12.0);
                let [cancel, delete] = action_footer(
                    ui,
                    [
                        FooterAction::new("Cancel", ActionButtonRole::Secondary),
                        FooterAction::new("Delete", ActionButtonRole::DangerOutline)
                            .enabled(*references == 0),
                    ],
                );
                if std::mem::take(focus_cancel) {
                    cancel.request_focus();
                }
                if cancel.clicked() || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                    next_mode = Some(ProfilesScreenMode::List);
                } else if delete.clicked() {
                    command = Some(AppCommand::DeleteProfile {
                        identifier: identifier.clone(),
                    });
                    next_mode = Some(ProfilesScreenMode::List);
                }
            });
        }
    }
        });
    });
    if let Some(mode) = next_mode {
        clear_powershell_editor_secret(ui.ctx(), &mut state.mode);
        state.mode = mode;
    }

    if let ProfilesScreenMode::EditSsh(draft) = &mut state.mode {
        draft.finish_key_import(ui.ctx(), command.is_some());
    } else {
        crate::key_file_import::route(ui.ctx(), 0);
    }
    ui.data_mut(|data| data.insert_temp(state_id, state));
    command
}

fn profile_editor_actions(ui: &mut Ui, save_enabled: bool) -> (egui::Response, egui::Response) {
    let [cancel, save] = action_footer(
        ui,
        [
            FooterAction::new("Cancel", ActionButtonRole::Secondary),
            FooterAction::new("Save", ActionButtonRole::Accent).enabled(save_enabled),
        ],
    );
    (cancel, save)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tabs::AppState;
    use egui_kittest::{
        kittest::{NodeT, Queryable},
        Harness,
    };

    struct ProfilesHarnessState {
        tab_id: TabId,
        configuration: festerm_config::Configuration,
        command: Option<AppCommand>,
    }

    #[test]
    fn key_file_import_saved_editor_preserves_passphrase_and_rejects_replaced_draft() {
        let mut harness = profiles_harness(Configuration::empty());
        let tab = harness.state().tab_id;
        let install = |context: &egui::Context| {
            context.data_mut(|data| {
                data.insert_temp(
                    profiles_state_id(tab),
                    ProfilesScreenState {
                        mode: ProfilesScreenMode::EditSsh(Box::new(SshProfileDraft {
                            auth_method: SshAuthenticationMethod::PrivateKey,
                            private_key: "original".into(),
                            key_passphrase: "unchanged".into(),
                            ..Default::default()
                        })),
                        ..Default::default()
                    },
                )
            });
        };
        let draft = |context: &egui::Context| {
            let state = context
                .data(|data| data.get_temp::<ProfilesScreenState>(profiles_state_id(tab)))
                .unwrap();
            let ProfilesScreenMode::EditSsh(draft) = state.mode else {
                panic!("editor");
            };
            draft
        };
        install(&harness.ctx);
        harness.run();
        let finish =
            crate::key_file_import::stage_for_test(&harness.ctx, &draft(&harness.ctx).key_import);
        finish("chosen material");
        harness.run();
        assert_eq!(draft(&harness.ctx).private_key, "chosen material");
        assert_eq!(draft(&harness.ctx).key_passphrase, "unchanged");
        assert!(harness.state().command.is_none());
        let directory = tempfile::tempdir().unwrap();
        let selected = directory.path().join("never-display-selected-name");
        std::fs::write(&selected, [0xff]).unwrap();
        crate::key_file_import::stage_read_for_test(
            &harness.ctx,
            &draft(&harness.ctx).key_import,
            &selected,
        );
        harness.run();
        assert_eq!(draft(&harness.ctx).private_key, "chosen material");
        assert_eq!(draft(&harness.ctx).key_passphrase, "unchanged");
        assert_eq!(
            draft(&harness.ctx).error.as_deref(),
            Some("The key file must contain UTF-8 text.")
        );
        assert!(harness
            .query_by_label("never-display-selected-name")
            .is_none());
        let finish =
            crate::key_file_import::stage_for_test(&harness.ctx, &draft(&harness.ctx).key_import);
        install(&harness.ctx);
        harness.run();
        finish("old draft material");
        harness.run();
        assert_eq!(draft(&harness.ctx).private_key, "original");
        assert_eq!(draft(&harness.ctx).key_passphrase, "unchanged");
    }

    #[test]
    fn local_draft_preserves_ordered_argument_boundaries_when_only_renamed() {
        let arguments = vec![
            "-Command".into(),
            "echo 'one two'".into(),
            "two  spaces".into(),
        ];
        let profile = Profile::local("original", "shell", arguments.clone(), None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "stable-shell")
            .unwrap();
        let mut draft = LocalProfileDraft::from_profile(profile.as_local().unwrap());
        draft.name = "renamed".into();
        let rebuilt = draft.build().unwrap();
        let local = rebuilt.as_local().unwrap();
        assert_eq!(local.arguments(), arguments);
        assert_eq!(local.persistence().unwrap().session_name(), "stable-shell");
    }

    #[test]
    fn reloaded_pending_profile_editor_keeps_desired_on_without_publishing_route() {
        let candidate = festerm_config::LocalTunnelHosting::for_catalog(
            "550e8400-e29b-41d4-a716-446655440000",
            "550e8400-e29b-41d4-a716-446655440001",
            true,
        )
        .unwrap();
        let pending = festerm_config::PendingProfilePublication::new(
            candidate,
            "1".repeat(64),
            "2".repeat(64),
        )
        .unwrap();
        let profile = Profile::local("original", "shell", vec![], None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "original-live")
            .unwrap()
            .with_pending_profile_publication(Some(pending))
            .unwrap();
        let config = festerm_config::Configuration::new(vec![profile]).unwrap();
        let reloaded = festerm_config::Configuration::parse(&config.to_toml().unwrap()).unwrap();
        let draft = LocalProfileDraft::from_profile(
            reloaded.profile("original").unwrap().as_local().unwrap(),
        );
        assert!(draft.expose && draft.hosting_initialized);
        assert!(!draft.explicit_enable);
        assert!(draft.original_hosting.is_none());
        assert!(draft
            .build()
            .unwrap()
            .as_local()
            .unwrap()
            .tunnel_hosting()
            .is_none());
    }

    #[test]
    fn duplicate_local_profile_draft_drops_pending_publication_intent() {
        let candidate = festerm_config::LocalTunnelHosting::for_catalog(
            "550e8400-e29b-41d4-a716-446655440000",
            "550e8400-e29b-41d4-a716-446655440001",
            true,
        )
        .unwrap();
        let pending = festerm_config::PendingProfilePublication::new(
            candidate,
            "1".repeat(64),
            "2".repeat(64),
        )
        .unwrap();
        let original = Profile::local("original", "shell", vec![], None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "original-live")
            .unwrap()
            .with_pending_profile_publication(Some(pending))
            .unwrap();
        // The actual Duplicate action takes this editor conversion and clears these fields.
        let duplicate =
            LocalProfileDraft::duplicate_from_profile(original.as_local().unwrap(), "copy".into());
        assert!(!duplicate.expose && !duplicate.explicit_enable);
        let copied = duplicate.build().unwrap();
        assert!(copied
            .as_local()
            .unwrap()
            .pending_profile_publication()
            .is_none());
        assert!(copied.as_local().unwrap().tunnel_hosting().is_none());
        assert!(original
            .as_local()
            .unwrap()
            .pending_profile_publication()
            .is_some());
    }

    #[test]
    #[cfg(feature = "local-host-settings")]
    fn catalog_fact_acknowledgement_preserves_edits_and_requires_fresh_consent() {
        let saved = Profile::local(
            "saved-name",
            "submitted-shell",
            vec!["two words".into()],
            None,
        )
        .unwrap()
        .with_persistence(
            PersistenceProviderKind::FestermSessiond,
            "controlled-native",
        )
        .unwrap()
        .with_local_tunnel_hosting(Some(
            festerm_config::LocalTunnelHosting::for_catalog(
                "10000000-0000-4000-8000-000000000001",
                "10000000-0000-4000-8000-000000000002",
                true,
            )
            .unwrap(),
        ))
        .unwrap();
        for original in [None, Some("old-name")] {
            let context = egui::Context::default();
            let tab = TabId::next_for_test();
            let request = egui::Id::new("catalog-ack");
            install_local_profile_catalog_request_for_test(
                &context,
                tab,
                request,
                original,
                &saved,
                Some("typed-later-name"),
            );
            let owner = local_profile_save_owner(&context, tab, request).unwrap();
            let before = context.data(|data| {
                let state = data
                    .get_temp::<ProfilesScreenState>(profiles_state_id(tab))
                    .unwrap();
                let ProfilesScreenMode::EditLocal(draft) = state.mode else {
                    panic!("local draft");
                };
                (
                    draft.build().unwrap(),
                    draft.arguments,
                    draft.original_arguments,
                )
            });
            assert_eq!(
                acknowledge_local_profile_catalog_fact(&context, &owner, &saved, false),
                Some(false)
            );
            context.data(|data| {
                let state = data
                    .get_temp::<ProfilesScreenState>(profiles_state_id(tab))
                    .unwrap();
                let ProfilesScreenMode::EditLocal(draft) = state.mode else {
                    panic!("local draft");
                };
                assert_eq!(draft.original_id.as_deref(), Some("saved-name"));
                assert_eq!(
                    draft.original_hosting.as_ref(),
                    saved.as_local().unwrap().tunnel_hosting()
                );
                assert_eq!(
                    (
                        draft.build().unwrap(),
                        draft.arguments,
                        draft.original_arguments
                    ),
                    before
                );
                assert!(draft.expose && draft.explicit_enable);
            });
            report_local_profile_save_outcome(
                &context,
                tab,
                request,
                Err("catalog pending".into()),
            );
            let next = egui::Id::new("catalog-read-only");
            let edit = request_local_profile_catalog_save_for_test(&context, tab, next, None);
            assert_eq!(edit.0.as_deref(), Some("saved-name"));
            let owner = local_profile_save_owner(&context, tab, next).unwrap();
            assert_eq!(
                acknowledge_local_profile_catalog_fact(&context, &owner, &saved, true),
                Some(false)
            );
            let edit = request_local_profile_catalog_save_for_test(
                &context,
                tab,
                egui::Id::new("new-review"),
                None,
            );
            assert!(!edit.2 && !edit.3);
            assert_eq!(edit.1, before.0);
        }
    }

    #[test]
    #[cfg(feature = "local-host-settings")]
    fn catalog_fact_acknowledgement_keeps_normalized_but_newly_typed_whitespace() {
        let saved = Profile::local("saved", "controlled", vec![], None).unwrap();
        let context = egui::Context::default();
        let tab = TabId::next_for_test();
        let request = egui::Id::new("whitespace-edit");
        install_local_profile_catalog_request_for_test(
            &context,
            tab,
            request,
            Some(saved.identifier()),
            &saved,
            None,
        );
        let owner = local_profile_save_owner(&context, tab, request).unwrap();
        context.data_mut(|data| {
            let id = profiles_state_id(tab);
            let mut state = data.get_temp::<ProfilesScreenState>(id).unwrap();
            let ProfilesScreenMode::EditLocal(draft) = &mut state.mode else {
                panic!("local editor");
            };
            draft.name.push(' ');
            data.insert_temp(id, state);
        });
        assert_eq!(
            acknowledge_local_profile_catalog_fact(&context, &owner, &saved, false),
            Some(false)
        );
        context.data(|data| {
            let state = data
                .get_temp::<ProfilesScreenState>(profiles_state_id(tab))
                .unwrap();
            let ProfilesScreenMode::EditLocal(draft) = state.mode else {
                panic!("local editor");
            };
            assert_eq!(draft.name, "saved ");
        });
    }

    #[test]
    #[cfg(feature = "local-host-settings")]
    fn catalog_fact_acknowledgement_refuses_late_closed_or_replaced_editor_generation() {
        let saved = Profile::local("saved", "controlled", vec![], None).unwrap();
        let context = egui::Context::default();
        let tab = TabId::next_for_test();
        let request = egui::Id::new("same-id");
        install_local_profile_catalog_request_for_test(&context, tab, request, None, &saved, None);
        let owner = local_profile_save_owner(&context, tab, request).unwrap();
        // Even an accidentally reused request ID cannot target a new editor.
        install_local_profile_catalog_request_for_test(
            &context,
            tab,
            request,
            None,
            &saved,
            Some("different-editor"),
        );
        assert!(!local_profile_save_owner_is_current(&context, &owner));
        assert_eq!(
            acknowledge_local_profile_catalog_fact(&context, &owner, &saved, true),
            None
        );
        let edit = request_local_profile_catalog_save_for_test(&context, tab, request, None);
        assert_eq!(edit.1.identifier(), "different-editor");
        assert!(edit.0.is_none());
        context.data_mut(|data| data.remove::<ProfilesScreenState>(profiles_state_id(tab)));
        assert_eq!(
            acknowledge_local_profile_catalog_fact(&context, &owner, &saved, false),
            None
        );
    }

    #[test]
    #[cfg(feature = "local-host-settings")]
    fn local_host_sharing_is_conditional_and_settings_recovery_retains_draft() {
        let profile = Profile::local("private-shell", "shell", vec![], None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "private-shell")
            .unwrap();
        let draft = LocalProfileDraft {
            expose: true,
            ..LocalProfileDraft::from_profile(profile.as_local().unwrap())
        };
        let mut harness = Harness::builder()
            .with_size(vec2(700.0, 900.0))
            .build_ui_state(
                |ui, state: &mut (LocalProfileDraft, Option<AppCommand>)| {
                    if let Some(command) = local_remote_access_controls(ui, &mut state.0) {
                        state.1 = Some(command);
                    }
                },
                (draft, None),
            );
        harness.run();
        assert!(harness
            .query_by_label("Allow remote access to this session")
            .is_none());
        harness
            .get_by_label("Enable remote access in Settings to share this session.")
            .click();
        harness.run();
        assert!(matches!(harness.state().1, Some(AppCommand::OpenSettings)));
        set_local_remote_access_view(
            &harness.ctx,
            LocalRemoteAccessView {
                host: crate::app::desktop_remote_access::View {
                    failure: Some(crate::app::desktop_remote_access::Failure::SignIn),
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        harness.run();
        harness.get_by_label("GitHub sign-in required. Sign in again in Settings.");
        assert!(harness.state().0.expose);
        assert_eq!(harness.state().0.name, "private-shell");
        assert!(harness.state().0.expose);
        assert!(harness.query_by_label("Choose GitHub account").is_none());
        {
            use festerm_host_setup::lifecycle::{Binding, Origin, Settings, Startup, Store};
            let root = festerm_sessiond::private_storage::private_test_directory();
            let store = Store::create(
                &root.path().join("desktop"),
                Origin::Desktop,
                Settings {
                    filesystem: None,
                    friendly_name: "This computer".into(),
                    allow_creation: false,
                    allow_session_termination: false,
                    ordinary_access: festerm_host_setup::lifecycle::OrdinaryAccess::OwnerOnly,
                    startup: Startup::Manual,
                },
            )
            .unwrap();
            let ticket = store
                .request_enable(&store.snapshot().unwrap().settings)
                .unwrap();
            store
                .record_provisioned(
                    &ticket,
                    Binding {
                        host_id: "11111111-1111-4111-8111-111111111111".into(),
                        account: "github:42".into(),
                        qualified_tunnel: "synthetic-cluster/synthetic-tunnel".into(),
                        cloud_incarnation: "synthetic-incarnation".into(),
                        host_key_fingerprint: "synthetic-public-pin".into(),
                    },
                )
                .unwrap();
            set_local_remote_access_view(
                &harness.ctx,
                LocalRemoteAccessView {
                    host: crate::app::desktop_remote_access::View {
                        scope: crate::app::desktop_remote_access::Scope::Present(
                            store.snapshot().unwrap().into(),
                        ),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            );
        }
        harness.state_mut().1 = None;
        harness.run();
        let checkbox = harness.get_by_label("Allow remote access to this session");
        assert!(!checkbox.accesskit_node().is_disabled());
        checkbox.click();
        harness.run();
        assert!(!harness.state().0.expose);
        harness
            .get_by_label("Allow remote access to this session")
            .click();
        harness.run();
        assert!(harness.state().0.expose && harness.state().0.explicit_enable);
        assert!(
            harness.state().1.is_none(),
            "the checkbox only changes the saved draft"
        );
        // A private catalog draft stays quiet until an exact running-session
        // review for this profile needs an actionable error.
        harness.state_mut().0.expose = false;
        let mut view = harness
            .ctx
            .data(|data| {
                data.get_temp::<LocalRemoteAccessView>(egui::Id::new("local_remote_access_view"))
            })
            .unwrap();
        view.host.failure = Some(crate::app::desktop_remote_access::Failure::OwnerApproval);
        set_local_remote_access_view(&harness.ctx, view.clone());
        harness.run();
        assert!(harness
            .query_by_label("Review owner approval in Settings before sharing.")
            .is_none());
        assert!(harness
            .query_by_label("Review owner approval in Advanced / Recovery.")
            .is_none());
        let target = crate::app::desktop_remote_access::ShareTarget {
            source: None,
            tab: TabId::next_for_test(),
            profile: harness.state().0.original_id.clone(),
            lifecycle_generation: 7,
            identity: festerm_sessiond::NativeSessionIdentity {
                name: "private-shell".into(),
                pid: 123,
                created_at_unix_ms: 456,
                endpoint: "fixture-private-endpoint".into(),
            },
        };
        view.targets = vec![target.clone()];
        view.host.share_review = Some(target.clone());
        set_local_remote_access_view(&harness.ctx, view.clone());
        harness.run();
        harness
            .get_by_label("Advanced · running session access")
            .click();
        harness.run();
        harness.get_by_label("Review owner approval in Advanced / Recovery.");
        assert!(!harness.state().0.expose);
        // A different generation must not inherit that operation's failure.
        view.host
            .share_review
            .as_mut()
            .unwrap()
            .lifecycle_generation += 1;
        set_local_remote_access_view(&harness.ctx, view);
        harness.run();
        assert!(harness
            .query_by_label("Review owner approval in Advanced / Recovery.")
            .is_none());
        harness.state_mut().0.durable_session.enabled = false;
        harness.run();
        assert!(harness
            .query_by_label("Enable remote access in Settings to share this session.")
            .is_none());
        assert!(harness
            .query_by_label("GitHub sign-in required. Sign in again in Settings.")
            .is_none());
    }

    #[test]
    #[cfg(feature = "local-host-settings")]
    fn local_host_sharing_preference_saves_only_the_profile_catalog_opt_in() {
        let mut harness = profiles_harness(festerm_config::Configuration::empty());
        harness.run();
        open_new_profile(&mut harness, "Local");
        let tab = harness.state().tab_id;
        harness.ctx.data_mut(|data| {
            let id = profiles_state_id(tab);
            let mut state = data.get_temp::<ProfilesScreenState>(id).unwrap();
            let ProfilesScreenMode::EditLocal(draft) = &mut state.mode else {
                panic!("local draft")
            };
            draft.name = "private-profile".into();
            draft.durable_session.enabled = true;
            draft.durable_session.provider = PersistenceProviderKind::FestermSessiond;
            draft.durable_session.session_name = "private-profile".into();
            draft.expose = true;
            draft.explicit_enable = true;
            data.insert_temp(id, state);
        });
        harness.run();
        harness.get_by_label("Save").scroll_to_me();
        harness.run();
        harness.get_by_label("Save").click();
        harness.run();
        let Some(AppCommand::SaveLocalProfile {
            profile,
            expose: true,
            explicit_enable: true,
            ..
        }) = harness.state().command.as_ref()
        else {
            panic!("saved profile sharing must use the protected catalog command");
        };
        assert!(profile.as_local().unwrap().tunnel_hosting().is_none());
    }

    #[test]
    fn failed_local_host_save_retains_the_draft_and_ignores_stale_replies() {
        let context = egui::Context::default();
        let tab = AppState::for_test().active();
        let request = egui::Id::new("current-save");
        let draft = LocalProfileDraft {
            name: "unsaved-edit".into(),
            expose: true,
            explicit_enable: true,
            pending_save: Some(request),
            ..Default::default()
        };
        context.data_mut(|data| {
            data.insert_temp(
                profiles_state_id(tab),
                ProfilesScreenState {
                    mode: ProfilesScreenMode::EditLocal(draft),
                    ..Default::default()
                },
            )
        });
        report_local_profile_save_outcome(&context, tab, egui::Id::new("stale-save"), Ok(()));
        report_local_profile_save_outcome(&context, tab, request, Err("save refused".into()));
        let state = context
            .data(|data| data.get_temp::<ProfilesScreenState>(profiles_state_id(tab)))
            .unwrap();
        let ProfilesScreenMode::EditLocal(draft) = state.mode else {
            panic!("failed save must retain editor")
        };
        assert_eq!(draft.name, "unsaved-edit");
        assert!(draft.expose && draft.explicit_enable);
        assert_eq!(draft.pending_save, None);
        assert_eq!(draft.error.as_deref(), Some("save refused"));
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn disabled_host_profile_sharing_has_one_settings_recovery_link() {
        let mut harness = profiles_harness(festerm_config::Configuration::empty());
        harness.run_ok();
        open_new_profile(&mut harness, "Local");
        harness.get_by_label("Name").focus();
        harness.get_by_label("Name").type_text("hosted-shell");
        harness.run_ok();
        harness.get_by_label("Use a durable local session").click();
        harness.run_ok();
        assert!(harness
            .query_by_label("Make this profile available on the computer's remote host")
            .is_none());
        assert!(harness
            .query_by_label("Allow remote access to this session")
            .is_none());
        harness.get_by_label("Enable remote access in Settings to share this session.");
        assert!(harness.query_by_label("Choose GitHub account").is_none());
        assert!(harness.state().command.is_none());
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn account_selection_cancellation_and_stale_replies_cannot_enable_exposure() {
        let context = egui::Context::default();
        let tab = AppState::for_test().active();
        let request = egui::Id::new("account-current");
        context.data_mut(|data| {
            data.insert_temp(
                profiles_state_id(tab),
                ProfilesScreenState {
                    mode: ProfilesScreenMode::EditLocal(LocalProfileDraft {
                        expose: true,
                        explicit_enable: true,
                        account_selection: Some(request),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            )
        });
        report_local_host_account(&context, tab, egui::Id::new("old-request"), Ok(true));
        let state = context
            .data(|data| data.get_temp::<ProfilesScreenState>(profiles_state_id(tab)))
            .unwrap();
        let ProfilesScreenMode::EditLocal(draft) = state.mode else {
            panic!("editor retained")
        };
        assert!(!draft.account_verified);
        report_local_host_account(&context, tab, request, Ok(false));
        report_local_host_account(&context, tab, request, Ok(true));
        assert!(local_host_account_request(&context, tab, request).is_none());
        let state = context
            .data(|data| data.get_temp::<ProfilesScreenState>(profiles_state_id(tab)))
            .unwrap();
        let ProfilesScreenMode::EditLocal(draft) = state.mode else {
            panic!("editor retained")
        };
        assert!(!draft.expose && !draft.account_verified && !draft.explicit_enable);
    }

    #[test]
    #[ignore = "fixture-only render capture; run explicitly to emit PNG artifacts"]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn render_dev_tunnel_editor_fixture_artifacts() {
        let out = std::path::PathBuf::from(
            std::env::var("FIXTURE_OUT").expect("set FIXTURE_OUT to an output directory"),
        );
        std::fs::create_dir_all(&out).unwrap();
        for (label, size) in [
            ("default", egui::vec2(560.0, 720.0)),
            ("narrow", egui::vec2(360.0, 720.0)),
        ] {
            let profile = Profile::named_dev_tunnel("build-box", "abc123.use").unwrap();
            let draft = DevTunnelProfileDraft {
                name: "build-box".into(),
                tunnel: "abc123.use".into(),
                ..Default::default()
            };
            let mut harness = Harness::builder().with_size(size).wgpu().build_ui_state(
                |ui, state: &mut ProfilesHarnessState| {
                    if let Some(command) = show_profiles(
                        ui,
                        state.tab_id,
                        &state.configuration,
                        None,
                        None,
                        PersistenceProviderKind::FestermSessiond,
                    ) {
                        state.command = Some(command);
                    }
                },
                ProfilesHarnessState {
                    tab_id: AppState::for_test().active(),
                    configuration: Configuration::new(vec![profile]).unwrap(),
                    command: None,
                },
            );
            // Render with the real application theme (single dark theme +
            // semantic visuals) and a non-blinking cursor, matching how the
            // composition root installs chrome, so the artifacts reflect
            // approved theming rather than raw Harness defaults.
            harness.ctx.set_theme(egui::ThemePreference::Dark);
            harness.ctx.set_visuals(theme::default_visuals());
            harness
                .ctx
                .all_styles_mut(|style| style.visuals.text_cursor.blink = false);
            let tab = harness.state().tab_id;
            harness.ctx.data_mut(|data| {
                data.insert_temp(
                    profiles_state_id(tab),
                    ProfilesScreenState {
                        mode: ProfilesScreenMode::EditDevTunnel(draft),
                        ..Default::default()
                    },
                )
            });
            harness.run();
            harness.run();

            // The header and primary controls must stay within the rendered
            // width at every size; the narrow case previously clipped the
            // title on the right.
            let content = harness.ctx.content_rect();
            for label in [
                "New Dev Tunnel Profile",
                "Save",
                "Save and Connect",
                "Cancel",
            ] {
                let rect = harness.get_by_label(label).rect();
                assert!(
                    rect.left() >= content.left() - 0.5 && rect.right() <= content.right() + 0.5,
                    "{label} at {size:?} is clipped: {rect:?} outside {content:?}"
                );
            }

            let image = harness.render().expect("wgpu render");
            let path = out.join(format!("dev-tunnel-editor-{label}.png"));
            image.save(&path).unwrap();
            println!("wrote {}", path.display());
        }
    }

    fn profiles_harness(
        configuration: festerm_config::Configuration,
    ) -> Harness<'static, ProfilesHarnessState> {
        profiles_harness_at_size(configuration, egui::vec2(560.0, 640.0))
    }

    fn profiles_harness_at_size(
        configuration: festerm_config::Configuration,
        size: egui::Vec2,
    ) -> Harness<'static, ProfilesHarnessState> {
        Harness::builder().with_size(size).build_ui_state(
            |ui, state: &mut ProfilesHarnessState| {
                if let Some(command) = show_profiles(
                    ui,
                    state.tab_id,
                    &state.configuration,
                    None,
                    None,
                    PersistenceProviderKind::FestermSessiond,
                ) {
                    state.command = Some(command);
                }
            },
            ProfilesHarnessState {
                tab_id: AppState::for_test().active(),
                configuration,
                command: None,
            },
        )
    }

    fn host_setup_harness(
        platform: festerm_host_setup::HostPlatform,
    ) -> Harness<'static, ProfilesHarnessState> {
        let mut harness = profiles_harness(Configuration::empty());
        let tab = harness.state().tab_id;
        harness.ctx.data_mut(|data| {
            data.insert_temp(
                profiles_state_id(tab),
                ProfilesScreenState {
                    mode: ProfilesScreenMode::HostSetup(HostSetupDraft {
                        platform,
                        ..HostSetupDraft::default()
                    }),
                    ..Default::default()
                },
            )
        });
        harness.run();
        harness
    }

    fn host_setup_draft(harness: &Harness<'static, ProfilesHarnessState>) -> HostSetupDraft {
        let tab = harness.state().tab_id;
        let state = harness
            .ctx
            .data(|data| data.get_temp::<ProfilesScreenState>(profiles_state_id(tab)))
            .unwrap();
        let ProfilesScreenMode::HostSetup(draft) = state.mode else {
            panic!("host setup mode");
        };
        draft
    }

    #[test]
    fn host_setup_toggles_change_the_generated_command() {
        use festerm_host_setup::HostPlatform;
        let mut harness = host_setup_harness(HostPlatform::Linux);
        assert!(host_setup_draft(&harness).options.takeover);
        assert!(!host_setup_draft(&harness)
            .command()
            .contains("--no-takeover"));

        harness
            .get_by_label("Allow a remote device to take over an attached session")
            .click();
        harness.run();
        harness
            .get_by_label("Install missing dependencies (apt/dnf, uses sudo)")
            .click();
        harness.run();
        let command = host_setup_draft(&harness).command();
        assert!(command.contains("--no-takeover"), "{command}");
        assert!(command.contains("--install-dependencies"), "{command}");
        assert!(command.contains(festerm_host_setup::VERSION));
    }

    #[test]
    fn host_setup_upgrade_toggle_defaults_off_and_adds_the_platform_flag() {
        use festerm_host_setup::HostPlatform;
        for (platform, flag) in [
            (HostPlatform::Linux, "--upgrade"),
            (HostPlatform::Windows, "-Upgrade"),
        ] {
            let mut harness = host_setup_harness(platform);
            assert!(!host_setup_draft(&harness).command().contains(flag));
            harness
                .get_by_label("Upgrade an existing host (keeps its tunnel, host key and session)")
                .click();
            harness.run();
            let command = host_setup_draft(&harness).command();
            let suffix = if platform == HostPlatform::Windows {
                " }"
            } else {
                ")"
            };
            assert!(command.ends_with(&format!(" {flag}{suffix}")), "{command}");
        }
    }

    #[test]
    fn host_setup_dependency_toggle_is_linux_only_and_windows_uses_its_flag() {
        use festerm_host_setup::HostPlatform;
        for platform in [HostPlatform::MacOs, HostPlatform::Windows] {
            let harness = host_setup_harness(platform);
            assert!(harness
                .query_by_label("Install missing dependencies (apt/dnf, uses sudo)")
                .is_none());
        }
        let mut harness = host_setup_harness(HostPlatform::Windows);
        harness
            .get_by_label("Allow a remote device to take over an attached session")
            .click();
        harness.run();
        assert!(host_setup_draft(&harness)
            .command()
            .ends_with(" -NoTakeover }"));
    }

    #[test]
    fn host_setup_view_script_requests_the_selected_platforms_script_only() {
        use festerm_host_setup::HostPlatform;
        let mut harness = host_setup_harness(HostPlatform::Linux);
        harness.get_by_label("Windows").click();
        harness.run();
        assert!(harness.state().command.is_none());
        harness.get_by_label("View script").click();
        harness.run();
        assert!(matches!(
            harness.state().command,
            Some(AppCommand::OpenHostSetupScript {
                platform: HostPlatform::Windows
            })
        ));
    }

    #[test]
    fn host_setup_copy_command_and_copy_script_put_exact_text_on_the_clipboard() {
        use festerm_host_setup::HostPlatform;
        for (label, expected) in [
            (
                "Copy command",
                festerm_host_setup::install_command(
                    HostPlatform::Linux,
                    festerm_host_setup::InstallOptions::default(),
                ),
            ),
            ("Copy script", HostPlatform::Linux.script().to_owned()),
        ] {
            let mut harness = host_setup_harness(HostPlatform::Linux);
            harness.get_by_label(label).click();
            let mut copied = false;
            for _ in 0..4 {
                harness.step();
                copied |= harness.output().platform_output.commands.iter().any(
                    |command| matches!(command, egui::OutputCommand::CopyText(text) if *text == expected),
                );
            }
            assert!(copied, "{label}");
        }
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn public_tunnel_import_ui_remains_bounded_at_normal_and_narrow_widths() {
        for width in [320.0, 752.0] {
            let mut harness =
                profiles_harness_at_size(Configuration::empty(), egui::vec2(width, 640.0));
            let tab = harness.state().tab_id;
            harness.ctx.data_mut(|data| {
                data.insert_temp(
                    profiles_state_id(tab),
                    ProfilesScreenState {
                        mode: ProfilesScreenMode::ImportPublicDevTunnel(PublicTunnelImportDraft {
                            preview: Some(
                                crate::tunnel_profile_import::PublicProfileImport::parse(
                                    &crate::tunnel_profile_import::fixture_json().to_string(),
                                )
                                .unwrap(),
                            ),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                )
            });
            harness.run();
            for label in ["Cancel", "Paste different JSON", "Save imported profile"] {
                let node = harness.get_by_label(label);
                let bounds = node.rect();
                assert!(
                    bounds.left() >= 0.0 && bounds.right() <= width,
                    "{label} at {width}: {bounds:?}"
                );
            }
            assert!(harness.state().command.is_none());
            harness.get_by_label("Cancel").click();
            harness.run();
            assert!(harness.state().command.is_none());
        }
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn public_tunnel_import_ui_previews_pins_and_requires_explicit_save_confirmation() {
        let mut harness = profiles_harness(Configuration::empty());
        harness.run();
        harness.get_by_label("New Profile").click();
        harness.run();
        harness
            .get_by_label("Legacy single-session Dev Tunnel")
            .click();
        harness.run();
        harness.get_by_label("Paste setup JSON").click();
        harness.run();
        harness.get_by_label("Public setup JSON").click();
        harness
            .get_by_label("Public setup JSON")
            .type_text(&crate::tunnel_profile_import::fixture_json().to_string());
        harness.run();
        assert!(harness.state().command.is_none());
        harness.get_by_label("Preview public profile").click();
        harness.run();
        harness.get_by_label("Profile: server-one");
        harness.get_by_label("Tunnel: owned.usw3:47461");
        harness.get_by_label("Server: owned-host");
        assert!(harness
            .get_by_label("Save imported profile")
            .accesskit_node()
            .is_disabled());
        assert!(harness.state().command.is_none());
        harness
            .get_by_label("I verified the server and fingerprint; save public profile only.")
            .click();
        harness.run();
        harness.get_by_label("Save imported profile").click();
        harness.run();
        assert!(matches!(harness.state().command,
            Some(AppCommand::ImportPublicDevTunnelProfile { ref import })
                if import.name() == "server-one" && import.fingerprint().starts_with("SHA256:")));
        assert!(
            harness.state().configuration.profiles().is_empty(),
            "widgets must not write configuration"
        );
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn public_tunnel_import_ui_cancel_duplicate_and_invalid_input_never_dispatch() {
        let existing = Profile::named_dev_tunnel("server-one", "other.usw3").unwrap();
        let mut harness = profiles_harness(Configuration::new(vec![existing]).unwrap());
        let tab = harness.state().tab_id;
        harness.ctx.data_mut(|data| {
            data.insert_temp(
                profiles_state_id(tab),
                ProfilesScreenState {
                    mode: ProfilesScreenMode::ImportPublicDevTunnel(PublicTunnelImportDraft {
                        text: zeroize::Zeroizing::new("{\"token\":\"private-canary\"}".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            )
        });
        harness.run();
        harness.get_by_label("Preview public profile").click();
        harness.run();
        let state = harness
            .ctx
            .data(|data| data.get_temp::<ProfilesScreenState>(profiles_state_id(tab)))
            .unwrap();
        let ProfilesScreenMode::ImportPublicDevTunnel(draft) = state.mode else {
            panic!("import mode");
        };
        assert!(draft.text.is_empty());
        assert!(draft.error.is_some());
        assert!(harness.state().command.is_none());
        harness.get_by_label("Public setup JSON").click();
        harness
            .get_by_label("Public setup JSON")
            .type_text(&crate::tunnel_profile_import::fixture_json().to_string());
        harness.run();
        harness.get_by_label("Preview public profile").click();
        harness.run();
        harness
            .get_by_label("I verified the server and fingerprint; save public profile only.")
            .click();
        harness.run();
        assert!(harness
            .get_by_label("Save imported profile")
            .accesskit_node()
            .is_disabled());
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(harness.state().command.is_none());
        assert_eq!(harness.state().configuration.profiles().len(), 1);
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn native_auth_profile_editor_actions_fit_the_card_at_narrow_widths() {
        for width in [320.0, 560.0] {
            let profile = Profile::named_dev_tunnel("owned", "owned.usw3").unwrap();
            let draft = DevTunnelProfileDraft::from_profile(profile.as_dev_tunnel().unwrap());
            let mut harness = profiles_harness_at_size(
                Configuration::new(vec![profile]).unwrap(),
                egui::vec2(width, 700.0),
            );
            let tab = harness.state().tab_id;
            harness.ctx.data_mut(|data| {
                data.insert_temp(
                    profiles_state_id(tab),
                    ProfilesScreenState {
                        mode: ProfilesScreenMode::EditDevTunnel(draft),
                        ..Default::default()
                    },
                )
            });
            harness.run();
            for label in [
                "Back",
                "Add GitHub account",
                "Save",
                "Save and Connect",
                "Cancel",
            ] {
                let bounds = harness.get_by_label(label).rect();
                assert!(
                    bounds.left() >= 0.0 && bounds.right() <= width,
                    "{label} at {width}: {bounds:?}"
                );
            }
            for removed in ["Save & connect", "Connect", "Connect once", "Save profile"] {
                assert!(
                    harness.query_by_label(removed).is_none(),
                    "{removed} must not appear in the Dev Tunnel editor action row at {width}"
                );
            }
            assert!(harness.state().command.is_none());
            harness.get_by_label("Save and Connect").click();
            harness.run();
            assert!(matches!(
                harness.state().command,
                Some(AppCommand::SaveAndConnectDevTunnel { .. })
            ));
        }
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn native_auth_profile_editor_routes_concise_controls_and_requires_saved_target() {
        let profile = Profile::named_dev_tunnel("owned", "owned.usw3").unwrap();
        let mut harness = profiles_harness(Configuration::new(vec![profile]).unwrap());
        harness.run();
        click_profile_action(&mut harness, "owned", "Edit");
        harness.get_by_label("Tunnel name or id");
        harness.get_by_label("Add GitHub account").click();
        harness.run();
        assert!(matches!(
            harness.state().command,
            Some(AppCommand::AddDevTunnelAccount)
        ));
        harness.state_mut().command = None;
        harness.get_by_label("Tunnel name or id").click();
        harness
            .get_by_label("Tunnel name or id")
            .type_text("-changed");
        harness.run();
        harness.get_by_label("Save and Connect").click();
        harness.run();
        assert!(matches!(harness.state().command,
            Some(AppCommand::SaveAndConnectDevTunnel { ref profile })
                if profile.as_dev_tunnel().unwrap().tunnel_name() == Some("owned.usw3-changed")));
        harness.state_mut().command = None;
        harness.get_by_label("Save").click();
        harness.run();
        assert!(matches!(harness.state().command,
            Some(AppCommand::SaveDevTunnelProfile { ref profile, .. })
                if profile.as_dev_tunnel().unwrap().tunnel_name() == Some("owned.usw3-changed")));
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    fn open_dev_tunnel_editor(
        draft: DevTunnelProfileDraft,
    ) -> Harness<'static, ProfilesHarnessState> {
        let profile = Profile::named_dev_tunnel("owned", "owned.usw3").unwrap();
        let mut harness = profiles_harness(Configuration::new(vec![profile]).unwrap());
        let tab = harness.state().tab_id;
        harness.ctx.data_mut(|data| {
            data.insert_temp(
                profiles_state_id(tab),
                ProfilesScreenState {
                    mode: ProfilesScreenMode::EditDevTunnel(draft),
                    ..Default::default()
                },
            )
        });
        harness.run();
        harness
    }

    #[cfg(feature = "experimental-dev-tunnels")]
    fn dev_tunnel_editor_mode(
        harness: &Harness<'static, ProfilesHarnessState>,
    ) -> ProfilesScreenMode {
        let tab = harness.state().tab_id;
        harness
            .ctx
            .data(|data| data.get_temp::<ProfilesScreenState>(profiles_state_id(tab)))
            .unwrap()
            .mode
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn dev_tunnel_editor_shows_one_action_row_in_order_with_advanced_above() {
        let profile = Profile::named_dev_tunnel("owned", "owned.usw3").unwrap();
        let draft = DevTunnelProfileDraft::from_profile(profile.as_dev_tunnel().unwrap());
        let harness = open_dev_tunnel_editor(draft);

        let save = harness.get_by_label("Save").rect();
        let save_and_connect = harness.get_by_label("Save and Connect").rect();
        let cancel = harness.get_by_label("Cancel").rect();
        assert!(
            save.right() <= save_and_connect.left() && save_and_connect.right() <= cancel.left(),
            "action row must read Save, Save and Connect, Cancel left to right: \
             {save:?} {save_and_connect:?} {cancel:?}"
        );
        assert!(
            (save.center().y - cancel.center().y).abs() < 1.0,
            "the three actions must sit on a single row"
        );

        let advanced = harness.get_by_label("Advanced").rect();
        assert!(
            advanced.bottom() <= save.top(),
            "Advanced must sit above the final action row: advanced {advanced:?} save {save:?}"
        );

        for removed in ["Save & connect", "Save profile", "Connect once"] {
            assert!(
                harness.query_by_label(removed).is_none(),
                "{removed} must not appear in the Dev Tunnel editor"
            );
        }
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn dev_tunnel_editor_back_returns_to_list_without_saving() {
        let profile = Profile::named_dev_tunnel("owned", "owned.usw3").unwrap();
        let draft = DevTunnelProfileDraft::from_profile(profile.as_dev_tunnel().unwrap());
        let mut harness = open_dev_tunnel_editor(draft);
        harness.get_by_label("Back").click();
        harness.run();
        assert!(harness.state().command.is_none());
        assert!(matches!(
            dev_tunnel_editor_mode(&harness),
            ProfilesScreenMode::List
        ));
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn dev_tunnel_editor_cancel_returns_to_list_without_saving() {
        let profile = Profile::named_dev_tunnel("owned", "owned.usw3").unwrap();
        let draft = DevTunnelProfileDraft::from_profile(profile.as_dev_tunnel().unwrap());
        let mut harness = open_dev_tunnel_editor(draft);
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(harness.state().command.is_none());
        assert!(matches!(
            dev_tunnel_editor_mode(&harness),
            ProfilesScreenMode::List
        ));
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn dev_tunnel_editor_save_persists_then_exits_on_success_without_connecting() {
        let profile = Profile::named_dev_tunnel("owned", "owned.usw3").unwrap();
        let draft = DevTunnelProfileDraft::from_profile(profile.as_dev_tunnel().unwrap());
        let mut harness = open_dev_tunnel_editor(draft);
        harness.get_by_label("Save").click();
        harness.run();
        assert!(
            matches!(
                harness.state().command,
                Some(AppCommand::SaveDevTunnelProfile { .. })
            ),
            "Save must persist through the dedicated Dev Tunnel save command, not connect"
        );
        assert!(
            matches!(
                dev_tunnel_editor_mode(&harness),
                ProfilesScreenMode::EditDevTunnel(_)
            ),
            "the editor stays open until the composition root confirms the write"
        );

        let Some(AppCommand::SaveDevTunnelProfile {
            tab_id, request, ..
        }) = harness.state().command.as_ref()
        else {
            panic!("expected save command");
        };
        report_dev_tunnel_save_outcome(&harness.ctx, *tab_id, *request, Ok(()));
        harness.run();
        assert!(
            matches!(dev_tunnel_editor_mode(&harness), ProfilesScreenMode::List),
            "a successful persist closes the editor back to the profile list"
        );
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn dev_tunnel_editor_retains_draft_and_shows_error_on_persistence_failure() {
        let draft = DevTunnelProfileDraft {
            name: "owned".into(),
            tunnel: "owned.usw3".into(),
            ..Default::default()
        };
        let mut harness = open_dev_tunnel_editor(draft);
        harness.get_by_label("Save").click();
        harness.run();
        assert!(matches!(
            harness.state().command,
            Some(AppCommand::SaveDevTunnelProfile { .. })
        ));

        let message = "The profile was not saved because configuration could not be written.";
        let Some(AppCommand::SaveDevTunnelProfile {
            tab_id, request, ..
        }) = harness.state().command.as_ref()
        else {
            panic!("expected save command");
        };
        report_dev_tunnel_save_outcome(&harness.ctx, *tab_id, *request, Err(message.to_owned()));
        harness.run();
        harness.get_by_label(message);
        match dev_tunnel_editor_mode(&harness) {
            ProfilesScreenMode::EditDevTunnel(draft) => {
                assert!(
                    draft.original_id.is_none(),
                    "failed new profiles remain editable"
                );
                assert!(draft.pending_save.is_none());
                assert_eq!(
                    draft.tunnel, "owned.usw3",
                    "the exact draft is retained on a persistence failure"
                );
                assert_eq!(draft.error.as_deref(), Some(message));
            }
            other => {
                let _ = other;
                panic!("persistence failure must keep the editor open");
            }
        }
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn dev_tunnel_editor_ignores_cross_tab_and_replaced_draft_save_results() {
        let draft = DevTunnelProfileDraft {
            name: "owned".into(),
            tunnel: "owned.usw3".into(),
            ..Default::default()
        };
        let mut harness = open_dev_tunnel_editor(draft);
        harness.get_by_label("Save").click();
        harness.run();
        let (tab_id, request) = match harness.state().command.as_ref().unwrap() {
            AppCommand::SaveDevTunnelProfile {
                tab_id, request, ..
            } => (*tab_id, *request),
            _ => panic!("expected save command"),
        };
        let mut other = AppState::for_test();
        other.dispatch(AppCommand::OpenProfiles, &harness.ctx);
        assert_ne!(other.active(), tab_id);
        report_dev_tunnel_save_outcome(&harness.ctx, other.active(), request, Ok(()));
        report_dev_tunnel_save_outcome(&harness.ctx, tab_id, request.with("stale"), Ok(()));
        assert!(matches!(
            dev_tunnel_editor_mode(&harness),
            ProfilesScreenMode::EditDevTunnel(_)
        ));

        harness.ctx.data_mut(|data| {
            data.insert_temp(
                profiles_state_id(tab_id),
                ProfilesScreenState {
                    mode: ProfilesScreenMode::EditDevTunnel(DevTunnelProfileDraft {
                        name: "replacement".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            );
        });
        report_dev_tunnel_save_outcome(&harness.ctx, tab_id, request, Ok(()));
        match dev_tunnel_editor_mode(&harness) {
            ProfilesScreenMode::EditDevTunnel(draft) => assert_eq!(draft.name, "replacement"),
            _ => panic!("a stale acknowledgement must not close a replacement draft"),
        }
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn dev_tunnel_editor_save_and_connect_preserves_connect_flow() {
        let profile = Profile::named_dev_tunnel("owned", "owned.usw3").unwrap();
        let draft = DevTunnelProfileDraft::from_profile(profile.as_dev_tunnel().unwrap());
        let mut harness = open_dev_tunnel_editor(draft);
        harness.get_by_label("Save and Connect").click();
        harness.run();
        assert!(matches!(
            harness.state().command,
            Some(AppCommand::SaveAndConnectDevTunnel { .. })
        ));
        assert!(
            matches!(
                dev_tunnel_editor_mode(&harness),
                ProfilesScreenMode::EditDevTunnel(_)
            ),
            "Save and Connect keeps the editor open for the save/authenticate/connect flow"
        );
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn dev_tunnel_editor_keeps_draft_and_error_visible_on_invalid_save() {
        let draft = DevTunnelProfileDraft {
            name: "newtun".into(),
            ..Default::default()
        };
        let mut harness = open_dev_tunnel_editor(draft);
        harness.get_by_label("Save").click();
        harness.run();
        assert!(harness.state().command.is_none());
        harness.get_by_label("Dev Tunnel profile has an invalid destination or credential binding");
        assert!(matches!(
            dev_tunnel_editor_mode(&harness),
            ProfilesScreenMode::EditDevTunnel(_)
        ));
    }

    #[test]
    #[cfg(feature = "experimental-dev-tunnels")]
    fn dev_tunnel_editor_legacy_advanced_keeps_store_token_without_connect_once() {
        let profile = Profile::named_dev_tunnel("owned", "owned.usw3").unwrap();
        let mut draft = DevTunnelProfileDraft::from_profile(profile.as_dev_tunnel().unwrap());
        draft.legacy = true;
        draft.destination_file = "tunnel.json".into();
        draft.token = zeroize::Zeroizing::new("connect-token".into());
        let mut harness = open_dev_tunnel_editor(draft);
        harness.get_by_label("Advanced").click();
        harness.run();
        harness.get_by_label("Store token");
        assert!(
            harness.query_by_label("Connect once").is_none(),
            "the legacy Advanced section must not offer a transient Connect once"
        );
    }

    #[test]
    fn native_auth_profile_draft_preserves_only_unchanged_target_bindings() {
        let profile = Profile::named_dev_tunnel("owned", "owned.usw3")
            .unwrap()
            .with_tunnel_account(
                "github-owner",
                festerm_secret_store::SecretReference::generate(),
                festerm_config::DevTunnelHost {
                    tunnel_id: "owned".into(),
                    cluster: "usw3".into(),
                    host_id: "host".into(),
                    public_key: "pin".into(),
                    port: 47461,
                },
            )
            .unwrap();
        let mut draft = DevTunnelProfileDraft::from_profile(profile.as_dev_tunnel().unwrap());
        assert_eq!(draft.build().unwrap(), profile);
        draft.manual_reconnect_only = true;
        let manual = draft.build().unwrap();
        assert!(!manual.as_dev_tunnel().unwrap().auto_reconnect());
        assert!(
            !DevTunnelProfileDraft::from_profile(manual.as_dev_tunnel().unwrap())
                .build()
                .unwrap()
                .as_dev_tunnel()
                .unwrap()
                .auto_reconnect()
        );
        draft.manual_reconnect_only = false;
        draft.tunnel = "changed.usw3".into();
        let changed = draft.build().unwrap();
        assert_eq!(
            changed.as_dev_tunnel().unwrap().account(),
            Some("github-owner")
        );
        assert!(changed.credential_reference().is_none());
        assert!(changed.as_dev_tunnel().unwrap().trusted_host().is_none());
        assert!(profile.as_dev_tunnel().unwrap().account().is_some());
    }

    #[test]
    fn dev_tunnel_profile_routes_as_a_peer_and_editor_preserves_rotated_credential() {
        let initial =
            festerm_secret_store::SecretReference::parse("550e8400-e29b-41d4-a716-446655440000")
                .unwrap();
        let replacement =
            festerm_secret_store::SecretReference::parse("550e8400-e29b-41d4-a716-446655440001")
                .unwrap();
        let profile = Profile::dev_tunnel("github-owned", r"C:\owned\destination.json")
            .unwrap()
            .with_tunnel_connect_credential(initial)
            .unwrap();
        let configuration = Configuration::new(vec![profile]).unwrap();
        let mut harness = profiles_harness(configuration);
        harness.run();
        click_profile_action(&mut harness, "github-owned", "Connect");
        assert!(matches!(harness.state().command,
            Some(AppCommand::StartConfiguredDevTunnelProfile { ref profile_id })
                if profile_id == "github-owned"));
        harness.state_mut().command = None;
        click_profile_action(&mut harness, "github-owned", "Edit");
        harness.state_mut().configuration = harness
            .state()
            .configuration
            .with_tunnel_connect_credential("github-owned", replacement.duplicate_for_transport())
            .unwrap();
        harness.run();
        harness.get_by_label("Save").click();
        harness.run();
        let Some(AppCommand::SaveDevTunnelProfile { profile, .. }) = &harness.state().command
        else {
            panic!("profile editor must use the dedicated Dev Tunnel save command");
        };
        assert!(profile.credential_reference() == Some(&replacement));
        assert_eq!(
            profile.as_dev_tunnel().unwrap().destination_file(),
            r"C:\owned\destination.json"
        );
    }

    #[test]
    fn profiles_list_keeps_a_trailing_margin_and_aligns_its_search_row_with_the_table() {
        const PANEL_WIDTH: f32 = 560.0;
        let configuration = festerm_config::Configuration::new(vec![Profile::local(
            "dev-shell",
            "/bin/zsh",
            Vec::new(),
            None,
        )
        .unwrap()])
        .unwrap();
        let mut harness = profiles_harness(configuration);
        harness.run();

        let search_right = harness.get_by_label("Search profiles…").rect().right();
        let new_profile_right = harness.get_by_label("New Profile").rect().right();
        let search_left = harness.get_by_label("Search profiles…").rect().left();

        assert!(
            new_profile_right < PANEL_WIDTH - 8.0,
            "the profiles list must keep a trailing margin instead of running into the \
             window edge, but the New Profile button reached {new_profile_right} of \
             {PANEL_WIDTH}"
        );
        assert!(
            search_right < new_profile_right,
            "the search field must sit to the left of the New Profile button"
        );
        assert!(
            search_left > 8.0,
            "the list must keep its leading margin too"
        );
    }

    #[test]
    fn the_ssh_profile_editor_shares_the_launchers_destination_pane() {
        // The editor, the SSH launcher and the SFTP launcher all render
        // `DestinationPane`, so the `user@host:port` shorthand and its
        // two-way sync must work here exactly as it does there.
        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        harness.run();
        open_new_profile(&mut harness, "SSH");

        assert!(
            harness.query_by_label("Host").is_none(),
            "the two notations are alternatives here too, not a pair"
        );

        harness.get_by_label("Quick connect").click();
        harness.run();
        harness
            .get_by_label("Quick connect")
            .type_text("deploy@web-1.staging.example.com:2222");
        harness.run();

        harness.get_by_label("Use separate fields").click();
        harness.run();
        for (label, expected) in [
            ("Username", "deploy"),
            ("Host", "web-1.staging.example.com"),
            ("Port", "2222"),
        ] {
            assert_eq!(
                harness.get_by_label(label).value().as_deref(),
                Some(expected),
                "the shorthand must fill {label} in the editor just as it does in the launchers"
            );
        }
    }

    #[test]
    fn editing_an_existing_ssh_profile_shows_its_destination_already_composed() {
        // The editor opens on the shorthand notation, so a stored profile has
        // to arrive with `user@host:port` already assembled rather than
        // presenting the user with an empty field over populated state.
        let profile = Profile::ssh(
            "prod",
            "ssh.example.test",
            2222,
            "deploy",
            "xterm-256color",
            80,
            24,
        )
        .unwrap();
        let mut harness =
            profiles_harness(festerm_config::Configuration::new(vec![profile]).unwrap());
        harness.run();

        click_profile_action(&mut harness, "prod", "Edit");
        harness.run();

        assert_eq!(
            harness.get_by_label("Quick connect").value().as_deref(),
            Some("deploy@ssh.example.test:2222"),
            "the stored username, host and port must be composed into the shorthand"
        );
    }

    #[test]
    fn a_long_profiles_list_scrolls_instead_of_running_off_the_bottom() {
        const PANEL_HEIGHT: f32 = 640.0;
        let profiles: Vec<Profile> = (0..40)
            .map(|index| {
                Profile::local(format!("profile-{index:02}"), "/bin/zsh", Vec::new(), None).unwrap()
            })
            .collect();
        let configuration = festerm_config::Configuration::new(profiles).unwrap();
        let mut harness = profiles_harness(configuration);
        harness.run();

        let last = "profile-39 — Local · /bin/zsh";
        let before = harness.get_by_label(last).rect().top();
        assert!(
            before > PANEL_HEIGHT,
            "the last profile should start below the fold; it was already at {before}"
        );

        for _ in 0..40 {
            harness.event(egui::Event::PointerMoved(egui::pos2(280.0, 400.0)));
            harness.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, -8.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            });
            harness.run();
        }

        let after = harness.get_by_label(last).rect().top();
        assert!(
            after < before,
            "scrolling must move the list; the last profile stayed at {after}"
        );
        assert!(
            after < PANEL_HEIGHT,
            "scrolling must be able to bring the last profile into view, but it stopped \
             at {after} of {PANEL_HEIGHT}"
        );

        // Scrolled all the way down, the list must still end with the same
        // breathing room it has at the top rather than butting against the
        // bottom of the window.
        // Without a gutter the table stops roughly 31px above the bottom of
        // the window -- its own frame margin and footer row, and nothing
        // more. The threshold is deliberately a literal rather than the
        // gutter constant, so shrinking that constant fails the test instead
        // of quietly relaxing it.
        let bottom = harness.get_by_label(last).rect().bottom();
        let gutter = PANEL_HEIGHT - bottom;
        assert!(
            gutter >= 48.0,
            "fully scrolled content needs a bottom gutter, but the last profile ended \
             {gutter} above the bottom of a {PANEL_HEIGHT} window"
        );
    }

    #[test]
    fn profiles_list_has_a_compact_dev_tunnel_entry_without_repeated_introduction() {
        let mut harness = profiles_harness(festerm_config::Configuration::empty());
        harness.run();
        assert!(harness.query_by_label("Profiles").is_none());
        assert!(harness
            .query_by_label("Reusable local, SSH, SFTP, and serial launch definitions.")
            .is_none());
        #[cfg(feature = "experimental-dev-tunnels")]
        {
            let entry = harness.get_by_label("Dev Tunnel profiles");
            let rect = entry.rect();
            assert!(rect.width() >= 24.0 && rect.height() >= 24.0);
            assert!(rect.top() > harness.get_by_label("New Profile").rect().top());
            entry.click();
            harness.run();
            let state = harness
                .ctx
                .data(|data| {
                    data.get_temp::<ProfilesScreenState>(profiles_state_id(harness.state().tab_id))
                })
                .unwrap();
            assert!(matches!(state.mode, ProfilesScreenMode::HostRecipes(_)));
        }
    }

    #[test]
    fn the_new_profile_row_ends_flush_with_the_table_below_it() {
        const PROFILE_ROW_TRAILING_INSET: f32 = 24.0;

        // The table reserves a lane for its scroll bar; the row above it is
        // outside that scroll, so without the same reservation it overhangs
        // the table by exactly the width of that lane.
        let profiles: Vec<Profile> = (0..3)
            .map(|index| {
                Profile::local(format!("profile-{index}"), "/bin/zsh", Vec::new(), None).unwrap()
            })
            .collect();
        let mut harness = profiles_harness(festerm_config::Configuration::new(profiles).unwrap());
        harness.run();

        let button = harness.get_by_label("New Profile").rect().right();
        // The per-row overflow control is the right-most thing in the table,
        // inset from the table's own edge by a fixed margin.
        let row_control = harness
            .get_by_label("More actions for profile-0")
            .rect()
            .right();
        assert!(
            button <= row_control + PROFILE_ROW_TRAILING_INSET,
            "the New Profile button must not overhang the table: button ends at {button}, \
             the last row control at {row_control}"
        );
    }

    /// See `screens::tests::use_separate_destination_fields`: the editor
    /// shares that pane, and so shares its default notation.
    fn use_separate_destination_fields(harness: &mut Harness<'static, ProfilesHarnessState>) {
        harness.get_by_label("Use separate fields").click();
        harness.run();
    }

    fn open_new_profile(harness: &mut Harness<'static, ProfilesHarnessState>, kind: &str) {
        harness.get_by_label("New Profile").click();
        harness.run();
        harness.get_by_label(kind).click();
        harness.run();
    }

    fn click_profile_action(
        harness: &mut Harness<'static, ProfilesHarnessState>,
        profile: &str,
        action: &str,
    ) {
        harness
            .get_by_label(&format!("More actions for {profile}"))
            .click();
        harness.run();
        harness.get_by_label(action).click();
        harness.run();
    }

    #[test]
    fn ssh_profile_editor_accepts_a_launcher_seed_without_secrets() {
        let seed = SshProfileDraftSeed {
            name: "staging".to_owned(),
            host: "ssh.example.test".to_owned(),
            port: "2222".to_owned(),
            username: "deploy".to_owned(),
            port_forwards: Vec::new(),
            durable_session_enabled: false,
            durable_session_provider: PersistenceProviderKind::Tmux,
            durable_session_name: "main".to_owned(),
            local_bind_policy: LocalBindPolicy::Automatic,
        };
        let configuration =
            festerm_config::Configuration::new(Vec::new()).expect("empty configuration is valid");
        let mut harness = Harness::builder()
            .with_size(egui::vec2(560.0, 640.0))
            .build_ui_state(
                move |ui, state: &mut ProfilesHarnessState| {
                    if let Some(command) = show_profiles(
                        ui,
                        state.tab_id,
                        &state.configuration,
                        None,
                        Some(NewProfileKind::SshFromDraft(seed.clone())),
                        PersistenceProviderKind::FestermSessiond,
                    ) {
                        state.command = Some(command);
                    }
                },
                ProfilesHarnessState {
                    tab_id: AppState::for_test().active(),
                    configuration,
                    command: None,
                },
            );

        harness.run();
        assert!(harness.query_by_label("New SSH Profile").is_some());
        harness.get_by_label("Save").click();
        harness.run();

        let Some(AppCommand::SaveProfile {
            profile: Profile::Ssh(profile),
        }) = harness.state().command.as_ref()
        else {
            panic!("seeded SSH profile editor must save a populated profile");
        };
        assert_eq!(profile.identifier(), "staging");
        assert_eq!(profile.host(), "ssh.example.test");
        assert_eq!(profile.port(), 2222);
        assert_eq!(profile.username(), "deploy");
        assert!(profile.credential_reference().is_none());
    }

    #[test]
    fn powershell_profile_edit_preserves_stored_reference_and_new_password_is_transient() {
        let reference = festerm_secret_store::SecretReference::generate();
        let profile = Profile::powershell("ps", "win.example.test", 5986, "fixture")
            .unwrap()
            .with_powershell_credential_reference(reference.duplicate_for_transport())
            .unwrap();
        let mut draft = PowerShellProfileDraft::from_profile(profile.as_powershell().unwrap());
        draft.configuration_name = "PowerShell.7".to_owned();
        draft.password = SecretText::new("replacement-secret");
        let edited = draft.build().unwrap();
        assert!(edited.credential_reference() == Some(&reference));
        let serialized = Configuration::new(vec![edited]).unwrap().to_toml().unwrap();
        assert!(!serialized.contains("replacement-secret"));
    }

    #[test]
    fn powershell_profile_password_state_cannot_cross_editor_lifetimes() {
        let mut harness = profiles_harness(festerm_config::Configuration::empty());
        harness.run();
        open_new_profile(&mut harness, "PowerShell");
        harness.get_by_label("Password to save").scroll_to_me();
        harness.run();
        harness.get_by_label("Password to save").focus();
        harness.run();
        harness
            .get_by_label("Password to save")
            .type_text("profile-sentinel");
        harness.run();
        let first_id = harness.ctx.memory(|memory| memory.focused()).unwrap();
        let text_state = egui::TextEdit::load_state(&harness.ctx, first_id).unwrap();
        let cursor = egui::text::CCursorRange::one(egui::text::CCursor::new(0));
        assert!(!text_state.undoer().has_undo(&(cursor, "other".to_owned())));
        assert!(!text_state.undoer().is_in_flux());

        harness.get_by_label("Cancel").scroll_to_me();
        harness.run();
        harness.get_by_label("Cancel").click();
        harness.run();
        assert!(egui::TextEdit::load_state(&harness.ctx, first_id).is_none());
        open_new_profile(&mut harness, "PowerShell");
        harness.get_by_label("Password to save").scroll_to_me();
        harness.run();
        harness.get_by_label("Password to save").focus();
        harness.run();
        let second_id = harness.ctx.memory(|memory| memory.focused()).unwrap();
        assert_ne!(first_id, second_id);
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run();
        let state = harness
            .ctx
            .data(|data| {
                data.get_temp::<ProfilesScreenState>(profiles_state_id(harness.state().tab_id))
            })
            .unwrap();
        let ProfilesScreenMode::EditPowerShell(draft) = state.mode else {
            panic!("PowerShell editor should remain open");
        };
        assert!(draft.password.is_empty());
    }

    #[test]
    fn replacing_a_powershell_editor_clears_its_password_and_widget_state() {
        struct ReplacementState {
            tab_id: TabId,
            configuration: Configuration,
            edit: Option<String>,
        }

        let profile = Profile::powershell("saved", "win.example.test", 5986, "alice").unwrap();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(560.0, 640.0))
            .build_ui_state(
                |ui, state: &mut ReplacementState| {
                    let _ = show_profiles(
                        ui,
                        state.tab_id,
                        &state.configuration,
                        state.edit.take(),
                        None,
                        PersistenceProviderKind::FestermSessiond,
                    );
                },
                ReplacementState {
                    tab_id: AppState::for_test().active(),
                    configuration: Configuration::new(vec![profile]).unwrap(),
                    edit: Some("saved".to_owned()),
                },
            );
        harness.run();
        harness.get_by_label("Password to save").scroll_to_me();
        harness.run();
        harness.get_by_label("Password to save").focus();
        harness.run();
        harness
            .get_by_label("Password to save")
            .type_text("profile-sentinel");
        harness.run();
        let old_id = harness.ctx.memory(|memory| memory.focused()).unwrap();
        assert!(egui::TextEdit::load_state(&harness.ctx, old_id).is_some());

        harness.state_mut().edit = Some("saved".to_owned());
        harness.run();
        assert!(egui::TextEdit::load_state(&harness.ctx, old_id).is_none());
        let state = harness
            .ctx
            .data(|data| {
                data.get_temp::<ProfilesScreenState>(profiles_state_id(harness.state().tab_id))
            })
            .unwrap();
        let ProfilesScreenMode::EditPowerShell(draft) = state.mode else {
            panic!("PowerShell replacement editor should be open");
        };
        assert!(draft.password.is_empty());
        assert_ne!(draft.password_widget_id, old_id);
    }

    #[test]
    fn powershell_profile_endpoint_change_and_tab_close_clear_password() {
        let mut harness = profiles_harness(festerm_config::Configuration::empty());
        let mut app = AppState::for_test();
        app.dispatch(AppCommand::OpenProfiles, &harness.ctx);
        let tab_id = app.active();
        harness.state_mut().tab_id = tab_id;
        harness.run();
        open_new_profile(&mut harness, "PowerShell");
        harness.get_by_label("Password to save").scroll_to_me();
        harness.run();
        harness.get_by_label("Password to save").focus();
        harness.run();
        harness
            .get_by_label("Password to save")
            .type_text("profile-sentinel");
        harness.run();
        let state = harness
            .ctx
            .data(|data| data.get_temp::<ProfilesScreenState>(profiles_state_id(tab_id)))
            .unwrap();
        let ProfilesScreenMode::EditPowerShell(draft) = state.mode else {
            panic!("PowerShell editor should remain open");
        };
        assert_eq!(draft.password.as_str(), "profile-sentinel");
        harness.get_by_label("HTTPS host").scroll_to_me();
        harness.run();
        harness.get_by_label("HTTPS host").focus();
        harness.run();
        harness.get_by_label("HTTPS host").type_text("other.test");
        harness.run();
        let state = harness
            .ctx
            .data(|data| data.get_temp::<ProfilesScreenState>(profiles_state_id(tab_id)))
            .unwrap();
        let ProfilesScreenMode::EditPowerShell(draft) = state.mode else {
            panic!("PowerShell editor should remain open");
        };
        assert!(draft.password.is_empty());
        assert!(draft
            .error
            .as_deref()
            .unwrap()
            .contains("enter the password again"));

        harness.get_by_label("Password to save").scroll_to_me();
        harness.run();
        harness.get_by_label("Password to save").focus();
        harness.run();
        harness
            .get_by_label("Password to save")
            .type_text("second-sentinel");
        harness.run();
        let widget_id = harness.ctx.memory(|memory| memory.focused()).unwrap();
        app.dispatch(AppCommand::CloseTab(tab_id), &harness.ctx);
        assert!(harness
            .ctx
            .data(|data| data.get_temp::<ProfilesScreenState>(profiles_state_id(tab_id)))
            .is_none());
        assert!(egui::TextEdit::load_state(&harness.ctx, widget_id).is_none());
    }

    #[test]
    fn powershell_profile_editor_click_flow_dispatches_secret_free_save() {
        let configuration = festerm_config::Configuration::empty();
        let mut harness = profiles_harness(configuration);
        harness.run_ok();

        open_new_profile(&mut harness, "PowerShell");
        assert!(harness.query_by_label("New PowerShell Profile").is_some());
        harness.get_by_label("Name").click();
        harness.get_by_label("Name").type_text("ops-ps");
        harness.get_by_label("HTTPS host").click();
        harness
            .get_by_label("HTTPS host")
            .type_text("win.example.test");
        harness.get_by_label("Username").click();
        harness.get_by_label("Username").type_text("alice");
        harness.get_by_label("Domain (optional)").click();
        harness
            .get_by_label("Domain (optional)")
            .type_text("CONTOSO");
        harness.get_by_label("PowerShell 7").click();
        harness.run_ok();
        harness.get_by_label("Save").click();
        harness.run_ok();

        let Some(AppCommand::SaveProfile {
            profile: Profile::PowerShell(profile),
        }) = harness.state().command.as_ref()
        else {
            panic!("PowerShell profile editor must dispatch a typed SaveProfile command");
        };
        assert_eq!(profile.identifier(), "ops-ps");
        assert_eq!(profile.host(), "win.example.test");
        assert_eq!(profile.port(), 5986);
        assert_eq!(profile.username(), "alice");
        assert_eq!(profile.domain(), Some("CONTOSO"));
        assert_eq!(profile.configuration_name(), "PowerShell.7");
        assert!(profile.credential_reference().is_none());
    }

    #[test]
    fn powershell_profile_editor_routes_explicit_ssh_metadata() {
        let configuration = festerm_config::Configuration::empty();
        let mut harness = profiles_harness(configuration);
        harness.run_ok();

        open_new_profile(&mut harness, "PowerShell");
        harness.get_by_label("Name").click();
        harness.get_by_label("Name").type_text("ops-ssh");
        harness.get_by_label("SSH subsystem").click();
        harness.run_ok();
        harness.get_by_label("SSH host").click();
        harness
            .get_by_label("SSH host")
            .type_text("linux.example.test");
        assert_eq!(harness.get_by_label("Port").value().as_deref(), Some("22"));
        harness.get_by_label("Username").click();
        harness.get_by_label("Username").type_text("alice");
        harness.get_by_label("Pinned host key (SHA256)").click();
        harness
            .get_by_label("Pinned host key (SHA256)")
            .type_text("SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
        harness.get_by_label("Save").click();
        harness.run_ok();

        let Some(AppCommand::SaveProfile {
            profile: Profile::PowerShell(profile),
        }) = harness.state().command.as_ref()
        else {
            panic!("PowerShell SSH profile editor must dispatch a typed SaveProfile command");
        };
        assert_eq!(
            profile.transport(),
            festerm_config::PowerShellTransport::Ssh
        );
        assert_eq!(profile.host(), "linux.example.test");
        assert_eq!(profile.port(), 22);
        assert_eq!(profile.username(), "alice");
        assert_eq!(profile.ssh_subsystem(), "powershell");
        assert_eq!(
            profile.ssh_host_key_fingerprint(),
            Some("SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA")
        );
        assert!(profile.domain().is_none());
        assert!(profile.trusted_ca_file().is_none());
    }

    #[test]
    fn profile_editor_remote_tmux_probe_uses_fixed_source_and_skips_ask() {
        let configuration = Configuration::empty()
            .with_known_host_trust(
                "ssh.example.test",
                22,
                "SHA256:UCUiLr7Pjs9wFFJMDByLgc3NrtdU344OgUM45wZPcIQ",
            )
            .expect("known host should validate");
        let mut draft = SshProfileDraft {
            name: "production".to_owned(),
            host: "ssh.example.test".to_owned(),
            port: "22".to_owned(),
            username: "deploy".to_owned(),
            password: "transient-password".to_owned(),
            local_bind: LocalBindDraft::from_policy(LocalBindPolicy::Address(
                "127.0.0.1".parse().unwrap(),
            )),
            ..Default::default()
        };

        let request = draft
            .remote_tmux_probe_request(&configuration)
            .expect("fixed source should permit the profile-editor probe");
        assert_eq!(
            request.profile.local_bind_address(),
            Some("127.0.0.1".parse().unwrap())
        );

        draft.local_bind = LocalBindDraft::from_policy(LocalBindPolicy::Ask);
        assert!(
            draft.remote_tmux_probe_request(&configuration).is_none(),
            "unresolved Ask must not fall through to an automatic profile-editor probe"
        );
    }

    #[test]
    fn dragging_a_profile_card_onto_another_reorders_it() {
        let profiles = vec![
            Profile::local("alpha", "sh", Vec::new(), None).unwrap(),
            Profile::local("beta", "sh", Vec::new(), None).unwrap(),
            Profile::local("gamma", "sh", Vec::new(), None).unwrap(),
        ];
        let configuration = festerm_config::Configuration::new(profiles).unwrap();
        let mut harness = profiles_harness(configuration);
        harness.run();

        let from = harness.get_by_label("alpha — Local · sh").rect().center();
        let to = harness.get_by_label("gamma — Local · sh").rect().center();

        harness.drag_at(from);
        harness.run();
        let steps = 8;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            harness.hover_at(from + (to - from) * t);
            harness.run();
        }
        harness.drop_at(to);
        harness.run();

        assert!(
            matches!(
                harness.state().command,
                Some(AppCommand::ReorderProfiles {
                    ref moved,
                    ref before,
                }) if moved == "alpha" && before.as_deref() == Some("gamma")
            ),
            "observed command: {:?}",
            harness.state().command
        );
    }

    #[test]
    fn dragging_a_profile_card_past_the_last_row_moves_it_to_the_end() {
        let profiles = vec![
            Profile::local("alpha", "sh", Vec::new(), None).unwrap(),
            Profile::local("beta", "sh", Vec::new(), None).unwrap(),
        ];
        let configuration = festerm_config::Configuration::new(profiles).unwrap();
        let mut harness = profiles_harness(configuration);
        harness.run();

        let from = harness.get_by_label("alpha — Local · sh").rect().center();
        let beta_rect = harness.get_by_label("beta — Local · sh").rect();
        let to = egui::pos2(beta_rect.center().x, beta_rect.bottom() + 6.0);

        harness.drag_at(from);
        harness.run();
        let steps = 8;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            harness.hover_at(from + (to - from) * t);
            harness.run();
        }
        harness.drop_at(to);
        harness.run();

        assert!(
            matches!(
                harness.state().command,
                Some(AppCommand::ReorderProfiles {
                    ref moved,
                    ref before,
                }) if moved == "alpha" && before.is_none()
            ),
            "observed command: {:?}",
            harness.state().command
        );
    }

    #[test]
    fn profiles_list_shows_no_profiles_saved_yet_when_empty() {
        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        harness.run();

        assert!(harness.query_by_label("No profiles saved yet.").is_some());
    }

    #[test]
    fn profiles_list_filters_by_search_text() {
        let configuration = festerm_config::Configuration::new(vec![
            Profile::local("dev-shell", "/bin/zsh", Vec::new(), None).unwrap(),
            Profile::ssh(
                "build-host",
                "build.example.test",
                22,
                "builder",
                "xterm-256color",
                80,
                24,
            )
            .unwrap(),
        ])
        .unwrap();
        let mut harness = profiles_harness(configuration);
        harness.run();

        harness.get_by_label("Search profiles…").focus();
        harness
            .get_by_label("Search profiles…")
            .type_text("builder");
        harness.run();

        assert!(harness
            .query_by_label("build-host — SSH · build.example.test")
            .is_some());
        assert!(harness
            .query_by_label("dev-shell — Local · /bin/zsh")
            .is_none());
    }

    #[test]
    fn profiles_new_profile_dropdown_offers_every_kind() {
        let mut harness = profiles_harness(festerm_config::Configuration::empty());
        harness.run();

        harness.get_by_label("New Profile").click();
        harness.run();
        for label in ["Local", "SSH", "SFTP", "Serial"] {
            assert!(
                harness.query_by_label(label).is_some(),
                "{label} must be offered by the New Profile menu"
            );
        }
    }

    #[test]
    fn clicking_a_profiles_row_opens_its_editor_rather_than_connecting() {
        // The Launcher exists to start sessions, the Profiles tab to
        // manage them, so the same row component means "edit" here and
        // "connect" there. Connecting from Profiles stays on the row menu.
        let local = Profile::local("dev-shell", "/bin/zsh", Vec::new(), None).unwrap();
        let mut harness =
            profiles_harness(festerm_config::Configuration::new(vec![local]).unwrap());
        harness.run();

        harness.get_by_label("dev-shell — Local · /bin/zsh").click();
        harness.run();

        assert!(
            harness.query_by_label("Edit Local Profile").is_some(),
            "clicking a Profiles row must open its editor"
        );
        assert!(
            harness.state().command.is_none(),
            "clicking a Profiles row must not start a session"
        );
    }

    #[test]
    fn profiles_row_menu_dispatches_profile_actions() {
        let local = Profile::local("dev-shell", "/bin/zsh", Vec::new(), None).unwrap();
        let ssh = Profile::ssh(
            "prod",
            "ssh.example.test",
            22,
            "deploy",
            "xterm-256color",
            80,
            24,
        )
        .unwrap();

        let mut connect =
            profiles_harness(festerm_config::Configuration::new(vec![local.clone()]).unwrap());
        connect.run();
        click_profile_action(&mut connect, "dev-shell", "Connect");
        assert!(matches!(
            connect.state().command,
            Some(AppCommand::StartConfiguredLocalProfile { ref profile_id })
                if profile_id == "dev-shell"
        ));

        let mut edit =
            profiles_harness(festerm_config::Configuration::new(vec![local.clone()]).unwrap());
        edit.run();
        click_profile_action(&mut edit, "dev-shell", "Edit");
        assert!(edit.query_by_label("Edit Local Profile").is_some());

        let mut duplicate =
            profiles_harness(festerm_config::Configuration::new(vec![local.clone()]).unwrap());
        duplicate.run();
        click_profile_action(&mut duplicate, "dev-shell", "Duplicate");
        assert!(duplicate.query_by_label("New Local Profile").is_some());
        assert_eq!(
            duplicate.get_by_label("Name").value().as_deref(),
            Some("dev-shell-copy")
        );

        let mut delete = profiles_harness(festerm_config::Configuration::new(vec![local]).unwrap());
        delete.run();
        click_profile_action(&mut delete, "dev-shell", "Delete");
        assert!(delete.query_by_label("Delete profile?").is_some());

        let mut open_sftp =
            profiles_harness(festerm_config::Configuration::new(vec![ssh]).unwrap());
        open_sftp.run();
        click_profile_action(&mut open_sftp, "prod", "Open SFTP");
        assert!(matches!(
            open_sftp.state().command,
            Some(AppCommand::OpenConfiguredSftpFileManagerProfile { ref profile_id })
                if profile_id == "prod"
        ));
    }

    /// Every test that opens the Local editor uses `run_ok` rather than `run`.
    /// The editor's executable and working-directory fields search `PATH` on a
    /// background thread, and a job that finishes mid-run asks for another
    /// repaint - which on a loaded runner outlasts `Harness::run`'s four-step
    /// budget and aborts the test for a reason unrelated to what it asserts.
    /// #187 fixed this for the autocomplete tests specifically; the same race
    /// reaches every test that renders those fields, which is what turned CI
    /// red here. The assertions below are unchanged: a real failure still
    /// fails.
    #[test]
    fn profiles_new_local_profile_flow_returns_a_save_profile_command() {
        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        harness.run_ok();

        open_new_profile(&mut harness, "Local");

        harness.get_by_label("Name").focus();
        harness.get_by_label("Name").type_text("dev-shell");
        harness.run_ok();
        harness.get_by_label("Executable").focus();
        harness.get_by_label("Executable").type_text("/bin/zsh");
        harness.run_ok();

        harness.get_by_label("Save").click();
        harness.run_ok();

        let Some(AppCommand::SaveProfile {
            profile: Profile::Local(local),
        }) = harness.state().command.as_ref()
        else {
            panic!("saving a valid local profile draft must return a SaveProfile command");
        };
        assert_eq!(local.identifier(), "dev-shell");
    }

    #[test]
    fn saved_local_profile_defaults_to_named_native_persistence() {
        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        harness.run_ok();

        open_new_profile(&mut harness, "Local");
        harness.get_by_label("Name").focus();
        harness.get_by_label("Name").type_text("durable-local");
        harness.run_ok();
        harness.get_by_label("Use a durable local session").click();
        harness.run_ok();
        harness.get_by_label("Save").scroll_to_me();
        harness.run_ok();
        harness.get_by_label("Save").click();
        harness.run_ok();

        let Some(AppCommand::SaveProfile {
            profile: Profile::Local(local),
        }) = harness.state().command.as_ref()
        else {
            panic!("saving a durable local profile must return a SaveProfile command");
        };
        let persistence = local
            .persistence()
            .expect("saved local profile must retain explicit persistence");
        assert_eq!(
            persistence.provider(),
            PersistenceProviderKind::FestermSessiond
        );
        assert_eq!(persistence.session_name(), "durable-local");
    }

    #[test]
    fn ordinary_local_save_rejects_hosted_session_name_and_keeps_draft() {
        let hosted = Profile::local("hosted", "shell", Vec::new(), None)
            .unwrap()
            .with_persistence(PersistenceProviderKind::FestermSessiond, "shared")
            .unwrap()
            .with_local_tunnel_hosting(Some(
                festerm_config::LocalTunnelHosting::new(
                    "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
                    "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
                    true,
                )
                .unwrap(),
            ))
            .unwrap();
        let mut harness =
            profiles_harness(festerm_config::Configuration::new(vec![hosted]).unwrap());
        harness.run_ok();
        open_new_profile(&mut harness, "Local");
        harness.get_by_label("Name").focus();
        harness.get_by_label("Name").type_text("shared");
        harness.run_ok();
        harness.get_by_label("Use a durable local session").click();
        harness.run_ok();
        harness.get_by_label("Save").scroll_to_me();
        harness.run_ok();
        harness.get_by_label("Save").click();
        harness.run_ok();

        assert!(harness.state().command.is_none());
        assert!(harness.query_by_label("New Local Profile").is_some());
        assert!(harness
            .query_by_label("Dev Tunnel hosting requires a unique native persistent session name; rename the conflicting session before saving")
            .is_some());
        assert_eq!(
            harness.get_by_label("Name").value().as_deref(),
            Some("shared")
        );
    }

    #[test]
    fn a_detected_local_tmux_default_is_applied_when_the_toggle_is_first_enabled() {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(560.0, 640.0))
            .build_ui_state(
                |ui, state: &mut ProfilesHarnessState| {
                    if let Some(command) = show_profiles(
                        ui,
                        state.tab_id,
                        &state.configuration,
                        None,
                        None,
                        PersistenceProviderKind::Tmux,
                    ) {
                        state.command = Some(command);
                    }
                },
                ProfilesHarnessState {
                    tab_id: AppState::for_test().active(),
                    configuration: festerm_config::Configuration::new(Vec::new()).unwrap(),
                    command: None,
                },
            );
        harness.run_ok();

        open_new_profile(&mut harness, "Local");
        harness.get_by_label("Name").focus();
        harness.get_by_label("Name").type_text("detected-tmux");
        harness.run_ok();
        harness.get_by_label("Use a durable local session").click();
        harness.run_ok();
        harness.get_by_label("Save").scroll_to_me();
        harness.run_ok();
        harness.get_by_label("Save").click();
        harness.run_ok();

        let Some(AppCommand::SaveProfile {
            profile: Profile::Local(local),
        }) = harness.state().command.as_ref()
        else {
            panic!("saving a durable local profile must return a SaveProfile command");
        };
        let persistence = local
            .persistence()
            .expect("saved local profile must retain explicit persistence");
        assert_eq!(
            persistence.provider(),
            PersistenceProviderKind::Tmux,
            "a locally-detected tmux availability becomes the toggle-on default, \
             not the fesTerm-native fallback"
        );
    }

    #[test]
    fn sanitize_session_name_from_profile_name_normalizes_case_and_separators() {
        assert_eq!(
            sanitize_session_name_from_profile_name("My Prod Server!!"),
            "my-prod-server"
        );
        assert_eq!(
            sanitize_session_name_from_profile_name("  leading and trailing  "),
            "leading-and-trailing"
        );
        assert_eq!(
            sanitize_session_name_from_profile_name("already-valid_name.1"),
            "already-valid_name.1"
        );
        assert_eq!(sanitize_session_name_from_profile_name("***"), "");
        assert_eq!(
            sanitize_session_name_from_profile_name(&"x".repeat(100)),
            "x".repeat(64)
        );
    }

    #[test]
    fn remote_tmux_detection_defaults_to_tmux_or_screen() {
        assert_eq!(
            remote_provider_from_tmux_detection(RemoteTmuxDetectionResult::Detected),
            PersistenceProviderKind::Tmux
        );
        assert_eq!(
            remote_provider_from_tmux_detection(RemoteTmuxDetectionResult::NotDetected),
            PersistenceProviderKind::Screen
        );
    }

    #[test]
    fn detected_remote_provider_default_does_not_override_an_explicit_choice() {
        let mut draft = DurableSessionDraft {
            enabled: true,
            ..Default::default()
        };
        draft.select_provider(PersistenceProviderKind::Screen);
        draft.apply_detected_remote_provider_default(RemoteTmuxDetectionResult::Detected);

        assert_eq!(draft.provider, PersistenceProviderKind::Screen);
    }

    #[test]
    fn new_local_profile_session_name_tracks_the_profile_name_until_manually_edited() {
        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        harness.run_ok();

        open_new_profile(&mut harness, "Local");
        harness.get_by_label("Use a durable local session").click();
        harness.run_ok();
        harness.get_by_label("Name").focus();
        harness.get_by_label("Name").type_text("Build Box");
        harness.run_ok();

        assert_eq!(
            harness.get_by_label("Session name").value().as_deref(),
            Some("build-box")
        );

        // Once the user edits the session name directly, further profile
        // name edits must not clobber their choice.
        harness.get_by_label("Session name").focus();
        harness.get_by_label("Session name").type_text("-pinned");
        harness.run_ok();
        harness.get_by_label("Name").focus();
        harness.get_by_label("Name").type_text(" Two");
        harness.run_ok();

        assert_eq!(
            harness.get_by_label("Session name").value().as_deref(),
            Some("build-box-pinned")
        );
    }

    #[test]
    fn profiles_new_local_profile_flow_reports_an_error_for_an_empty_name() {
        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        harness.run_ok();

        open_new_profile(&mut harness, "Local");

        harness.get_by_label("Save").click();
        harness.run_ok();

        assert!(harness.state().command.is_none());
        assert!(harness
            .query_by_label("Enter a name and a non-empty executable.")
            .is_some());
    }

    fn wait_for_suggestion(harness: &mut Harness<'static, ProfilesHarnessState>, label: &str) {
        // Steps one frame at a time rather than calling `Harness::run`: a
        // background completion job that finishes mid-run requests another
        // repaint, and on a loaded CI runner that can outlast `run`'s
        // four-step budget and abort the test for a reason that has nothing
        // to do with what it is asserting.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut previous_rect = None;
        loop {
            harness.step();
            // The first suggestion frame can still be sizing the popup.
            let rect = harness.query_by_label(label).map(|node| node.rect());
            if rect.is_some() && rect == previous_rect {
                return;
            }
            previous_rect = rect;
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for suggestion {label:?}"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn local_profile_executable_field_survives_a_real_pointer_click_on_a_suggestion() {
        // Unlike the sibling test above, this uses a raw `.click()` (a
        // synthetic pointer press/release), matching what a real mouse click
        // does: it first defocuses the text field as a "click elsewhere",
        // which used to hide the dropdown out from under the click before
        // the suggestion ever received it.
        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        let (expected_path, release) =
            super::super::path_autocomplete::install_paused_executable_fixture(&harness.ctx);
        harness.run_ok();
        open_new_profile(&mut harness, "Local");
        harness.get_by_label("Executable").focus();
        harness.run_ok();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get_by_label("Executable").type_text("cargo");
        harness.run_ok();

        let expected_label = expected_path.display().to_string();
        assert!(harness.query_by_label("Searching…").is_some());
        assert!(harness.query_by_label(&expected_label).is_none());
        release
            .send(())
            .expect("fixture search must still be alive");
        wait_for_suggestion(&mut harness, &expected_label);
        harness
            .get_by_role_and_label(accesskit::Role::Button, &expected_label)
            .click();
        harness.run_ok();

        assert_eq!(
            harness.get_by_label("Executable").value().as_deref(),
            Some(expected_label.as_str()),
            "a raw pointer click on a PATH suggestion must fill the field with its absolute path"
        );
    }

    #[test]
    fn local_profile_executable_field_offers_path_matches_and_selecting_one_fills_absolute_path() {
        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        let expected_path =
            super::super::path_autocomplete::install_executable_fixture(&harness.ctx);
        harness.run_ok();
        open_new_profile(&mut harness, "Local");
        harness.get_by_label("Executable").focus();
        harness.run_ok();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get_by_label("Executable").type_text("cargo");
        harness.run_ok();

        let expected_label = expected_path.display().to_string();
        wait_for_suggestion(&mut harness, &expected_label);
        // `click_accesskit()` dispatches a direct accesskit click action rather
        // than a synthetic pointer press/release, which reliably lands on the
        // suggestion regardless of exact pixel geometry.
        harness
            .get_by_role_and_label(accesskit::Role::Button, &expected_label)
            .click_accesskit();
        harness.run_ok();

        assert_eq!(
            harness.get_by_label("Executable").value().as_deref(),
            Some(expected_label.as_str()),
            "selecting a PATH suggestion must fill the field with its absolute path"
        );
        assert!(
            harness.query_by_label(&expected_label).is_none(),
            "the suggestion dropdown must be hidden immediately after a selection"
        );
    }

    #[test]
    fn local_profile_working_directory_field_offers_directory_matches() {
        let root = std::env::temp_dir().join(format!(
            "festerm-profile-directory-autocomplete-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let expected_path = root.join("project-alpha");
        std::fs::create_dir_all(&expected_path).expect("test directory can be created");

        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        harness.run_ok();
        open_new_profile(&mut harness, "Local");
        harness.get_by_label("Working directory (optional)").focus();
        harness
            .get_by_label("Working directory (optional)")
            .type_text(&root.join("project").display().to_string());

        let expected_label = expected_path.display().to_string();
        wait_for_suggestion(&mut harness, &expected_label);
        harness
            .get_by_role_and_label(accesskit::Role::Button, &expected_label)
            .click_accesskit();
        harness.run_ok();

        assert_eq!(
            harness
                .get_by_label("Working directory (optional)")
                .value()
                .as_deref(),
            Some(expected_label.as_str())
        );
        drop(harness);
        std::fs::remove_dir_all(root).expect("test directory can be removed");
    }

    #[test]
    fn local_profile_fields_do_not_cancel_each_others_autocomplete_work() {
        let root = std::env::temp_dir().join(format!(
            "festerm-profile-dual-autocomplete-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let expected_path = root.join("project-alpha");
        std::fs::create_dir_all(&expected_path).expect("test directory can be created");

        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        harness.run_ok();
        open_new_profile(&mut harness, "Local");
        harness.get_by_label("Executable").focus();
        harness.run_ok();
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        harness.get_by_label("Executable").type_text("cargo");
        harness.run_ok();

        harness.get_by_label("Working directory (optional)").focus();
        harness
            .get_by_label("Working directory (optional)")
            .type_text(&root.join("project").display().to_string());

        let expected_label = expected_path.display().to_string();
        wait_for_suggestion(&mut harness, &expected_label);

        drop(harness);
        std::fs::remove_dir_all(root).expect("test directory can be removed");
    }

    #[test]
    fn local_profile_working_directory_refreshes_when_refocused_after_filesystem_changes() {
        let root = std::env::temp_dir().join(format!(
            "festerm-profile-refocus-autocomplete-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let query = root.join("project").display().to_string();
        let expected_path = root.join("project-alpha");
        std::fs::create_dir_all(&root).expect("test directory can be created");

        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        harness.run_ok();
        open_new_profile(&mut harness, "Local");
        harness.get_by_label("Working directory (optional)").focus();
        harness
            .get_by_label("Working directory (optional)")
            .type_text(&query);
        harness.run_ok();
        assert!(
            harness
                .query_by_label(&expected_path.display().to_string())
                .is_none(),
            "no suggestion should exist before the matching directory is created"
        );

        std::fs::create_dir_all(&expected_path).expect("test directory can be created");
        harness.get_by_label("Executable").focus();
        harness.run_ok();
        harness.get_by_label("Working directory (optional)").focus();

        let expected_label = expected_path.display().to_string();
        wait_for_suggestion(&mut harness, &expected_label);

        drop(harness);
        std::fs::remove_dir_all(root).expect("test directory can be removed");
    }

    #[test]
    fn profiles_delete_flow_returns_a_delete_profile_command() {
        let profile = Profile::local("dev-shell", "/bin/zsh", Vec::new(), None).unwrap();
        let mut harness =
            profiles_harness(festerm_config::Configuration::new(vec![profile]).unwrap());
        harness.run();

        click_profile_action(&mut harness, "dev-shell", "Delete");
        assert!(harness.query_by_label("Delete profile?").is_some());

        harness.get_by_label("Delete").click();
        harness.run();

        let Some(AppCommand::DeleteProfile { identifier }) = harness.state().command.as_ref()
        else {
            panic!("confirming deletion must return a DeleteProfile command");
        };
        assert_eq!(identifier, "dev-shell");
    }

    #[test]
    fn profile_delete_confirmation_gives_cancel_initial_keyboard_focus() {
        let profile = Profile::local("dev-shell", "/bin/zsh", Vec::new(), None).unwrap();
        let mut harness = profiles_harness_at_size(
            Configuration::new(vec![profile]).unwrap(),
            egui::vec2(360.0, 240.0),
        );
        harness.run();

        click_profile_action(&mut harness, "dev-shell", "Delete");
        assert!(harness.get_by_label("Cancel").is_focused());

        harness.key_press(egui::Key::Enter);
        harness.run();

        assert!(harness.state().command.is_none());
        assert!(harness.query_by_label("Delete profile?").is_none());
        assert!(harness
            .query_by_label("More actions for dev-shell")
            .is_some());
    }

    #[test]
    fn ssh_profile_editor_panel_stays_compact_instead_of_stretching_to_fill_the_window() {
        // Regression test for a panel that, when its scroll area filled
        // "available height" reported by the surrounding layout, either
        // collapsed to a sliver or stretched to match whatever height that
        // layout reported — instead of sizing to its own (short) content.
        let profile = Profile::ssh(
            "prod",
            "ssh.example.test",
            22,
            "deploy",
            "xterm-256color",
            80,
            24,
        )
        .unwrap();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 900.0))
            .build_ui_state(
                |ui, state: &mut ProfilesHarnessState| {
                    if let Some(command) = show_profiles(
                        ui,
                        state.tab_id,
                        &state.configuration,
                        None,
                        None,
                        PersistenceProviderKind::FestermSessiond,
                    ) {
                        state.command = Some(command);
                    }
                },
                ProfilesHarnessState {
                    tab_id: AppState::for_test().active(),
                    configuration: festerm_config::Configuration::new(vec![profile]).unwrap(),
                    command: None,
                },
            );
        harness.run();

        click_profile_action(&mut harness, "prod", "Edit");

        // A short connection-details-only form (password auth by default)
        // should keep "Save" well above a 900px-tall window rather than
        // stretching the panel to fill it.
        let save_bottom = harness.get_by_label("Save").rect().max.y;
        // The bound guards against stretching to the 900px window, not an
        // exact height: the card is free to grow by a row or two as its
        // content changes, and did when the destination pane gained its
        // notation toggle. Allow one action-row height for the common footer,
        // while the separate scrollbar check still requires the form to fit.
        assert!(
            save_bottom < 630.0,
            "the editor card must size to its content, but Save ended at {save_bottom} \
             in a 900px-tall window"
        );
        // With ample room, the whole form fits without needing to scroll at
        // all -- once content doesn't exceed the available height, egui's
        // default `ScrollBarVisibility::VisibleWhenNeeded` keeps the
        // scrollbar hidden (it may still exist in the accessibility tree,
        // just marked hidden).
        let scroll_bar = harness.query_by_role(accesskit::Role::ScrollBar);
        assert!(
            scroll_bar.is_none_or(|node| node.accesskit_node().is_hidden()),
            "scroll bar should not be visible when the form fits comfortably"
        );
    }

    #[test]
    fn ssh_profile_editor_panel_does_not_overlap_a_visible_bottom_status_bar() {
        // Regression test: the editor's height budget must account for the
        // app's bottom status bar (reserved via `egui::Panel::bottom`), not
        // just the raw window height, or the panel ends up sized as if that
        // strip weren't there and visually runs into/under it.
        let profile = Profile::ssh(
            "prod",
            "ssh.example.test",
            22,
            "deploy",
            "xterm-256color",
            80,
            24,
        )
        .unwrap();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(900.0, 350.0))
            .build_ui_state(
                |ui, state: &mut ProfilesHarnessState| {
                    egui::Panel::bottom("status_bar")
                        .resizable(false)
                        .show_separator_line(false)
                        .show(ui, |ui| {
                            ui.set_min_height(24.0);
                            ui.set_max_height(24.0);
                        });
                    if let Some(command) = show_profiles(
                        ui,
                        state.tab_id,
                        &state.configuration,
                        None,
                        None,
                        PersistenceProviderKind::FestermSessiond,
                    ) {
                        state.command = Some(command);
                    }
                },
                ProfilesHarnessState {
                    tab_id: AppState::for_test().active(),
                    configuration: festerm_config::Configuration::new(vec![profile]).unwrap(),
                    command: None,
                },
            );
        harness.run();

        click_profile_action(&mut harness, "prod", "Edit");

        let status_bar_top =
            egui::containers::panel::PanelState::load(&harness.ctx, egui::Id::new("status_bar"))
                .expect("status bar panel state should be recorded")
                .outer_rect
                .top();
        assert!(
            harness.get_by_label("Save").rect().max.y < status_bar_top,
            "the editor panel must stay above the status bar rather than overlapping it"
        );
    }

    #[test]
    fn ssh_profile_editor_offers_a_password_field_that_dispatches_store_profile_password() {
        let profile = Profile::ssh(
            "prod",
            "ssh.example.test",
            22,
            "deploy",
            "xterm-256color",
            80,
            24,
        )
        .unwrap();
        let mut harness =
            profiles_harness(festerm_config::Configuration::new(vec![profile]).unwrap());
        harness.run();

        click_profile_action(&mut harness, "prod", "Edit");
        assert!(harness.query_by_label("Edit SSH Profile").is_some());

        // No stored credential yet, so the field starts empty and "Save
        // password" is disabled until something is typed.
        assert!(harness
            .query_by_label(
                "Enter a password to remember it in native secure storage, or leave this blank to be prompted at connect time."
            )
            .is_some());

        harness.get_by_label("Password").focus();
        harness.get_by_label("Password").type_text("hunter2");
        harness.run();

        // The password-authentication panel is taller than the harness
        // viewport (matching the private-key panel that motivated wrapping
        // this editor in a `ScrollArea`), so "Save password" starts
        // scrolled out of view; scroll it into view before clicking, same
        // as a real user would.
        harness.get_by_label("Save password").scroll_to_me();
        harness.run();
        harness.get_by_label("Save password").click();
        harness.run();

        let Some(AppCommand::StoreProfilePassword { profile_id, .. }) =
            harness.state().command.as_ref()
        else {
            panic!("clicking Save password must return a StoreProfilePassword command");
        };
        assert_eq!(profile_id, "prod");
    }

    #[test]
    fn ssh_profile_editor_offers_a_private_key_field_that_dispatches_store_profile_private_key() {
        let profile = Profile::ssh(
            "prod",
            "ssh.example.test",
            22,
            "deploy",
            "xterm-256color",
            80,
            24,
        )
        .unwrap();
        let mut harness =
            profiles_harness(festerm_config::Configuration::new(vec![profile]).unwrap());
        harness.run();

        click_profile_action(&mut harness, "prod", "Edit");
        assert!(harness.query_by_label("Edit SSH Profile").is_some());

        harness
            .get_by_label("Private-key authentication")
            .scroll_to_me();
        harness.run();
        harness.get_by_label("Private-key authentication").click();
        harness.run();
        assert!(harness
            .query_by_label("Enter an OpenSSH private key to remember it in native secure storage.")
            .is_some());
        // Switching methods must not surface the password-authentication
        // fields at the same time.
        assert!(harness.query_by_label("Password").is_none());

        harness.get_by_label("OpenSSH private key").focus();
        harness.get_by_label("OpenSSH private key").type_text(
            "-----BEGIN OPENSSH PRIVATE KEY-----\nfake\n-----END OPENSSH PRIVATE KEY-----",
        );
        harness.run();

        // As above: the private-key panel is taller than the harness
        // viewport, so "Save private key" starts scrolled out of view.
        harness.get_by_label("Save private key").scroll_to_me();
        harness.run();
        harness.get_by_label("Save private key").click();
        harness.run();

        let Some(AppCommand::StoreProfilePrivateKey { profile_id, .. }) =
            harness.state().command.as_ref()
        else {
            panic!("clicking Save private key must return a StoreProfilePrivateKey command");
        };
        assert_eq!(profile_id, "prod");
    }

    #[test]
    fn ssh_profile_editor_saves_named_tmux_persistence() {
        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        harness.run();

        open_new_profile(&mut harness, "SSH");
        use_separate_destination_fields(&mut harness);
        for (label, value) in [
            ("Name", "build-host"),
            ("Username", "builder"),
            ("Host", "ssh.example.test"),
        ] {
            harness.get_by_label(label).click();
            harness.run();
            harness.get_by_label(label).type_text(value);
            harness.run();
        }
        harness.get_by_label("Use a durable remote session").click();
        harness.run();
        harness.get_by_label("Save").scroll_to_me();
        harness.run();
        harness.get_by_label("Save").click();
        harness.run();

        let Some(AppCommand::SaveProfile { profile }) = harness.state().command.as_ref() else {
            panic!("saving the SSH profile must return a SaveProfile command");
        };
        let persistence = profile
            .persistence()
            .expect("the profile must retain durable-session settings");
        assert_eq!(persistence.provider(), PersistenceProviderKind::Tmux);
        assert_eq!(persistence.session_name(), "build-host");
    }

    #[test]
    fn editing_durable_session_settings_preserves_the_stored_credential_reference() {
        let reference = festerm_secret_store::SecretReference::generate();
        let expected_reference = reference.to_persisted_string();
        let profile = Profile::ssh(
            "prod",
            "ssh.example.test",
            22,
            "deploy",
            "xterm-256color",
            80,
            24,
        )
        .unwrap()
        .with_credential_reference_kind(reference, CredentialKind::PrivateKey)
        .unwrap();
        let mut harness =
            profiles_harness(festerm_config::Configuration::new(vec![profile]).unwrap());
        harness.run();

        click_profile_action(&mut harness, "prod", "Edit");
        harness.get_by_label("Use a durable remote session").click();
        harness.run();
        harness.get_by_label("Save").scroll_to_me();
        harness.run();
        harness.get_by_label("Save").click();
        harness.run();

        let Some(AppCommand::SaveProfile { profile }) = harness.state().command.as_ref() else {
            panic!("editing the SSH profile must return a SaveProfile command");
        };
        assert_eq!(
            profile
                .credential_reference()
                .expect("the stored credential reference must survive the edit")
                .to_persisted_string(),
            expected_reference
        );
        assert_eq!(
            profile
                .as_ssh()
                .expect("profile remains SSH")
                .credential_kind(),
            CredentialKind::PrivateKey
        );
    }

    #[test]
    fn ssh_profile_editor_adds_a_port_forward_and_saves_it_with_the_profile() {
        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        harness.run();

        open_new_profile(&mut harness, "SSH");
        use_separate_destination_fields(&mut harness);
        for (label, value) in [
            ("Name", "build-host"),
            ("Username", "builder"),
            ("Host", "ssh.example.test"),
        ] {
            harness.get_by_label(label).focus();
            harness.get_by_label(label).type_text(value);
            harness.run();
        }
        harness.get_by_label("Add port forward").click();
        harness.run();

        assert_eq!(
            harness.get_by_label("Bind host").value().as_deref(),
            Some("127.0.0.1")
        );

        for (label, value) in [
            ("Bind port", "8080"),
            ("Destination host", "app.internal"),
            ("Destination port", "80"),
        ] {
            harness.get_by_label(label).focus();
            harness.get_by_label(label).type_text(value);
            harness.run();
        }

        harness.get_by_label("Save").scroll_to_me();
        harness.run();
        harness.get_by_label("Save").click();
        harness.run();

        let Some(AppCommand::SaveProfile { profile }) = harness.state().command.as_ref() else {
            panic!("saving the SSH profile must return a SaveProfile command");
        };
        let ssh = profile.as_ssh().expect("saved profile remains SSH");
        assert_eq!(ssh.port_forwards().len(), 1);
        let forward = &ssh.port_forwards()[0];
        assert_eq!(forward.direction(), SshPortForwardDirection::Local);
        assert_eq!(forward.bind_host(), "127.0.0.1");
        assert_eq!(forward.bind_port(), 8080);
        assert_eq!(forward.destination_host(), "app.internal");
        assert_eq!(forward.destination_port(), 80);
    }

    #[test]
    fn new_sftp_profile_saves_an_initial_password_with_the_profile() {
        let mut harness = profiles_harness(festerm_config::Configuration::empty());
        harness.run();

        open_new_profile(&mut harness, "SFTP");
        use_separate_destination_fields(&mut harness);
        for (label, value) in [
            ("Name", "files"),
            ("Username", "deploy"),
            ("Host", "sftp.example.test"),
            ("Password", "initial-password"),
        ] {
            harness.get_by_label(label).scroll_to_me();
            harness.run();
            harness.get_by_label(label).focus();
            harness.get_by_label(label).type_text(value);
            harness.run();
        }
        harness.get_by_label("Save").scroll_to_me();
        harness.run();
        harness.get_by_label("Save").click();
        harness.run();

        let Some(AppCommand::SaveProfileWithCredential {
            profile,
            credential,
        }) = harness.state().command.as_ref()
        else {
            panic!("new SFTP profile with a password must save metadata and credential together");
        };
        assert_eq!(
            profile
                .as_ssh()
                .expect("SFTP reuses SSH metadata")
                .profile_kind(),
            RemoteProfileKind::Sftp
        );
        assert!(matches!(credential, ProfileCredentialToStore::Password(_)));
        assert!(!format!("{credential:?}").contains("initial-password"));
    }

    #[test]
    fn creating_a_profile_cannot_replace_an_existing_profiles_secret_reference() {
        let reference = festerm_secret_store::SecretReference::generate();
        let existing = Profile::ssh(
            "production",
            "ssh.example.test",
            22,
            "deploy",
            "xterm-256color",
            80,
            24,
        )
        .unwrap()
        .with_credential_reference(reference)
        .unwrap();
        let mut harness =
            profiles_harness(festerm_config::Configuration::new(vec![existing]).unwrap());
        harness.run();

        open_new_profile(&mut harness, "SSH");
        use_separate_destination_fields(&mut harness);
        for (label, value) in [
            ("Name", "production"),
            ("Username", "other-user"),
            ("Host", "other.example.test"),
            ("Password", "replacement-password"),
        ] {
            harness.get_by_label(label).scroll_to_me();
            harness.run();
            harness.get_by_label(label).focus();
            harness.get_by_label(label).type_text(value);
            harness.run();
        }
        harness.get_by_label("Save").scroll_to_me();
        harness.run();
        harness.get_by_label("Save").click();
        harness.run();

        assert!(harness.state().command.is_none());
        assert!(harness
            .query_by_label("A profile named 'production' already exists.")
            .is_some());
    }

    #[test]
    fn renaming_a_profile_cannot_replace_another_profiles_secret_reference() {
        let original = Profile::ssh(
            "one",
            "one.example.test",
            22,
            "deploy",
            "xterm-256color",
            80,
            24,
        )
        .unwrap()
        .with_credential_reference(festerm_secret_store::SecretReference::generate())
        .unwrap();
        let preserved_reference = festerm_secret_store::SecretReference::generate();
        let preserved_reference_id = preserved_reference.to_persisted_string();
        let preserved = Profile::ssh(
            "two",
            "two.example.test",
            22,
            "release",
            "xterm-256color",
            80,
            24,
        )
        .unwrap()
        .with_credential_reference(preserved_reference)
        .unwrap();
        let configuration =
            festerm_config::Configuration::new(vec![original.clone(), preserved]).unwrap();
        let mut draft = SshProfileDraft::from_profile(original.as_ssh().unwrap());
        draft.name = "two".to_owned();

        let trimmed_name = draft.name.trim();
        if ssh_profile_name_collides(&configuration, draft.original_id.as_deref(), trimmed_name) {
            draft.error = Some(format!(
                "A profile named '{}' already exists.",
                trimmed_name
            ));
        }

        assert_eq!(
            draft.error.as_deref(),
            Some("A profile named 'two' already exists.")
        );
        let preserved = configuration
            .profile("two")
            .and_then(Profile::as_ssh)
            .expect("the conflicting profile must remain untouched");
        assert_eq!(preserved.host(), "two.example.test");
        assert_eq!(preserved.username(), "release");
        assert_eq!(
            preserved
                .credential_reference()
                .expect("the conflicting profile must keep its stored credential")
                .to_persisted_string(),
            preserved_reference_id
        );
    }

    #[test]
    fn new_ssh_profile_can_stage_an_initial_private_key() {
        let mut draft = SshProfileDraft {
            name: "build-host".to_owned(),
            username: "builder".to_owned(),
            host: "ssh.example.test".to_owned(),
            auth_method: SshAuthenticationMethod::PrivateKey,
            private_key: "private-key-material".to_owned(),
            key_passphrase: "key-passphrase".to_owned(),
            ..Default::default()
        };

        let profile = draft.build(None).expect("profile metadata should validate");
        let credential = draft
            .take_initial_credential()
            .expect("private key should be staged with a new profile");

        assert_eq!(
            profile
                .as_ssh()
                .expect("profile remains SSH")
                .profile_kind(),
            RemoteProfileKind::Ssh
        );
        assert!(matches!(
            credential,
            ProfileCredentialToStore::PrivateKey(_)
        ));
        let debug = format!("{credential:?}");
        assert!(!debug.contains("private-key-material"));
        assert!(!debug.contains("key-passphrase"));
        assert!(draft.private_key.is_empty());
        assert!(draft.key_passphrase.is_empty());
    }

    #[test]
    fn ssh_profile_editor_can_remove_a_saved_port_forward_before_saving() {
        let profile = Profile::Ssh(
            Profile::ssh(
                "prod",
                "ssh.example.test",
                22,
                "deploy",
                "xterm-256color",
                80,
                24,
            )
            .unwrap()
            .as_ssh()
            .unwrap()
            .clone()
            .with_port_forwards(vec![SshPortForwardConfiguration::new(
                SshPortForwardDirection::Local,
                "127.0.0.1",
                8080,
                "app.internal",
                80,
            )
            .unwrap()])
            .unwrap(),
        );
        let mut harness =
            profiles_harness(festerm_config::Configuration::new(vec![profile]).unwrap());
        harness.run();

        click_profile_action(&mut harness, "prod", "Edit");
        assert!(harness.query_by_label("Remove forward 1").is_some());

        harness.get_by_label("Remove forward 1").click();
        harness.run();
        harness.get_by_label("Save").scroll_to_me();
        harness.run();
        harness.get_by_label("Save").click();
        harness.run();

        let Some(AppCommand::SaveProfile { profile }) = harness.state().command.as_ref() else {
            panic!("saving the SSH profile must return a SaveProfile command");
        };
        assert!(profile
            .as_ssh()
            .expect("saved profile remains SSH")
            .port_forwards()
            .is_empty());
    }

    #[test]
    fn ssh_profile_editor_rejects_an_invalid_port_forward_without_saving() {
        let mut harness = profiles_harness(festerm_config::Configuration::new(Vec::new()).unwrap());
        harness.run();

        open_new_profile(&mut harness, "SSH");
        use_separate_destination_fields(&mut harness);
        for (label, value) in [
            ("Name", "build-host"),
            ("Username", "builder"),
            ("Host", "ssh.example.test"),
        ] {
            harness.get_by_label(label).focus();
            harness.get_by_label(label).type_text(value);
            harness.run();
        }
        harness.get_by_label("Add port forward").click();
        harness.run();
        for (label, value) in [
            ("Bind port", "0"),
            ("Destination host", "app.internal"),
            ("Destination port", "80"),
        ] {
            harness.get_by_label(label).focus();
            harness.get_by_label(label).type_text(value);
            harness.run();
        }

        harness.get_by_label("Save").scroll_to_me();
        harness.run();
        harness.get_by_label("Save").click();
        harness.run();

        assert!(harness.state().command.is_none());
        assert!(harness
            .query_by_label(
                "SSH port forwards must use non-empty, safe bind and destination hosts with nonzero ports"
            )
            .is_some());
    }

    #[test]
    fn sftp_launcher_defaults_to_gui_mode_and_can_use_terminal_mode() {
        let mut form = SshLauncherForm {
            quick_connect: "deploy@sftp.example.test".to_owned(),
            ..SshLauncherForm::default()
        };

        assert!(matches!(
            form.submit_quick_connect_sftp().unwrap(),
            AppCommand::OpenSftpFileManager { .. }
        ));

        form.sftp_gui_mode = false;
        assert!(matches!(
            form.submit_quick_connect_sftp().unwrap(),
            AppCommand::StartSftpSession { .. }
        ));
    }

    #[test]
    fn restored_terminal_sftp_surface_preserves_terminal_mode() {
        let profile = Profile::sftp("files", "sftp.example.test", 22, "deploy", true).unwrap();
        let mut form = SshLauncherForm::default();
        form.prefill_restored_sftp_profile(profile.as_ssh().unwrap());

        assert!(!form.sftp_gui_mode);
        assert!(matches!(
            form.submit_sftp().unwrap(),
            AppCommand::StartSftpSession { .. }
        ));
    }

    #[test]
    fn profiles_surface_creates_reusable_terminal_sftp_profiles() {
        let mut harness = profiles_harness(festerm_config::Configuration::empty());
        harness.run();

        open_new_profile(&mut harness, "SFTP");
        assert!(harness.query_by_label("New SFTP Profile").is_some());
        assert!(harness
            .query_by_label("Use graphical file manager")
            .is_some());
        use_separate_destination_fields(&mut harness);

        for (label, value) in [
            ("Name", "files"),
            ("Username", "deploy"),
            ("Host", "sftp.example.test"),
        ] {
            harness.get_by_label(label).focus();
            harness.get_by_label(label).type_text(value);
            harness.run();
        }
        harness.get_by_label("Use graphical file manager").click();
        harness.run();
        harness.get_by_label("Save").scroll_to_me();
        harness.run();
        harness.get_by_label("Save").click();
        harness.run();

        let Some(AppCommand::SaveProfile { profile }) = harness.state().command.as_ref() else {
            panic!("saving the SFTP profile must return a SaveProfile command");
        };
        let sftp = profile
            .as_ssh()
            .expect("SFTP reuses SSH transport metadata");
        assert_eq!(sftp.profile_kind(), RemoteProfileKind::Sftp);
        assert!(!sftp.sftp_gui_mode());
    }
}
