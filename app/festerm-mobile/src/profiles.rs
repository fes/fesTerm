//! Saved profiles, host-key trust and credentials for the shell.
//!
//! A thin adapter over `festerm-mobile-profiles`: documents hold no secrets;
//! passwords and private keys live in the injected secret store (the iOS
//! Keychain in production, an in-memory store in tests and the gallery).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use festerm_mobile_profiles::{
    keys, CredentialStatus, DevTunnelProfile, KeyImportError, KnownHosts, ProfileError, ProfileId,
    ProfileKind as StoredKind, ProfileStore, RemoteSession, SftpProfile, SshAuth, SshProfile,
};
use festerm_secret_store::SecretStore;
use festerm_ssh::{HostIdentity, SessionStrategy, SshAuthentication};

use super::model::{self, Capabilities};

/// Everything needed to start (or restart) one SSH session. It is a snapshot,
/// so a session can reconnect even after its profile was edited or deleted.
#[derive(Clone, Debug)]
pub struct SessionSpec {
    pub profile: Option<ProfileId>,
    pub name: String,
    pub ssh: SshProfile,
}

impl SessionSpec {
    pub fn detail(&self) -> String {
        model::profile_detail(model::ProfileKind::Ssh, &self.ssh.host, &self.ssh.username)
    }

    /// `tmux · work` for a durable remote session; `None` for a plain shell.
    pub fn persistent_label(&self) -> Option<String> {
        match &self.ssh.remote_session {
            RemoteSession::Plain => None,
            RemoteSession::Tmux { name } => Some(format!("tmux · {name}")),
            RemoteSession::Screen { name } => Some(format!("Screen · {name}")),
        }
    }

    pub fn strategy(&self) -> Option<SessionStrategy> {
        self.ssh.remote_session.strategy().ok()
    }
}

/// A launchable snapshot of a saved Dev Tunnel profile.
/// How a Dev Tunnel profile behaves when its session is held or lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TunnelBehaviour {
    pub take_over: bool,
    pub auto_reconnect: bool,
}

#[derive(Clone, Debug)]
pub struct TunnelSpec {
    pub profile: ProfileId,
    pub name: String,
    /// The bound GitHub account id; `None` until one is chosen.
    pub account: Option<String>,
    /// `tunnel_name` of a named source, or the imported destination.
    pub tunnel: String,
    pub session: Option<String>,
    pub take_over: bool,
    pub auto_reconnect: bool,
}

impl TunnelSpec {
    pub fn detail(&self) -> String {
        model::profile_detail(model::ProfileKind::DevTunnel, &self.tunnel, "")
    }

    pub fn persistent_label(&self) -> String {
        match &self.session {
            Some(session) => format!("session · {session}"),
            None => "host session".to_owned(),
        }
    }
}

/// Everything needed to open the Files screen for one host.
#[derive(Clone, Debug)]
pub struct SftpSpec {
    pub profile: Option<ProfileId>,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub auth: SshAuth,
    pub start_dir: Option<String>,
}

/// Saved public Files destination. It contains no live scope or credentials.
#[derive(Clone, Debug)]
pub struct HostFilesSpec {
    pub profile: ProfileId,
    pub name: String,
    pub destination: festerm_mobile_profiles::DevTunnelFilesProfile,
    pub account_label: String,
}

impl SftpSpec {
    pub fn detail(&self) -> String {
        model::profile_detail(model::ProfileKind::Sftp, &self.host, &self.username)
    }

    /// Files for the same host as an open terminal session.
    pub fn from_session(spec: &SessionSpec) -> Self {
        Self {
            profile: spec.profile.clone(),
            name: spec.name.clone(),
            host: spec.ssh.host.clone(),
            port: spec.ssh.port,
            username: spec.ssh.username.clone(),
            auth: spec.ssh.auth.clone(),
            start_dir: None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrustedHostRow {
    pub host: String,
    pub port: u16,
    pub fingerprint: String,
}

/// Outcome of a key import that the editor must react to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum KeyImportFailure {
    PassphraseRequired,
    Message(String),
}

const TEXT_SIZE_FILE: &str = "terminal-text-size";
const KEYBOARD_FILE: &str = "default-keyboard";
const SPLIT_KEYBOARD_FILE: &str = "split-keyboard";
const RECORDING_ENABLED_FILE: &str = "session-recording-enabled";
const KEYBOARD_HAPTICS_FILE: &str = "custom-keyboard-haptics";

pub struct Profiles {
    store: Arc<Mutex<ProfileStore>>,
    hosts: KnownHosts,
    durable_credentials: bool,
    directory: PathBuf,
}

/// The Keychain can be present but unusable (for example a build signed
/// without a keychain access group), so a write is attempted up front rather
/// than failing on the first credential the person types.
fn probe_secret_store(
    store: &dyn festerm_secret_store::SecretStore,
) -> Result<(), festerm_secret_store::SecretStoreError> {
    let probe = festerm_secret_store::SecretBytes::copy_from_slice(b"probe");
    let reference = store.put(&probe)?;
    store.delete(&reference)?;
    Ok(())
}

impl Profiles {
    #[cfg(all(feature = "live-ssh", unix))]
    pub(super) fn transfer_directory(&self) -> &Path {
        &self.directory
    }

    #[cfg(all(feature = "live-ssh", unix))]
    pub(super) fn background_transfers_enabled(&self) -> Result<bool, String> {
        Self::read_bool_preference(
            self.directory.join("background-transfers"),
            true,
            "The background transfer preference is invalid",
            "The background transfer preference could not be read",
        )
    }

    #[cfg(all(feature = "live-ssh", unix))]
    pub(super) fn save_background_transfers_enabled(&self, enabled: bool) -> Result<(), String> {
        std::fs::write(
            self.directory.join("background-transfers"),
            if enabled { "true" } else { "false" },
        )
        .map_err(|_| "The background transfer preference could not be saved".into())
    }
    #[cfg(all(feature = "host-clients", not(target_os = "android")))]
    pub(super) fn host_approval_directory(&self) -> PathBuf {
        self.directory.clone()
    }

    pub fn open(
        directory: &Path,
        secrets: Arc<dyn SecretStore>,
        durable_credentials: bool,
    ) -> Result<Self, String> {
        std::fs::create_dir_all(directory)
            .map_err(|_| "Profile storage could not be created".to_owned())?;
        #[cfg(all(feature = "live-ssh", any(target_os = "ios", target_os = "android")))]
        let (store, durable_credentials) = super::process_profiles::load_or_reuse(
            directory,
            secrets,
            durable_credentials,
            ProfileStore::open,
        )?;
        #[cfg(not(all(feature = "live-ssh", any(target_os = "ios", target_os = "android"))))]
        let store = Arc::new(Mutex::new(
            ProfileStore::open(directory, secrets).map_err(|error| describe(&error))?,
        ));
        let hosts = KnownHosts::open(directory).map_err(|error| error.to_string())?;
        Ok(Self {
            store,
            hosts,
            durable_credentials,
            directory: directory.to_path_buf(),
        })
    }

    /// The saved terminal text size; unset or unreadable means the default.
    pub fn text_size(&self) -> super::shell::TextSize {
        std::fs::read_to_string(self.directory.join(TEXT_SIZE_FILE))
            .ok()
            .and_then(|key| super::shell::TextSize::from_key(&key))
            .unwrap_or_default()
    }

    pub fn save_text_size(&self, size: super::shell::TextSize) -> Result<(), String> {
        std::fs::write(self.directory.join(TEXT_SIZE_FILE), size.key())
            .map_err(|_| "The text size could not be saved".to_owned())
    }

    pub fn default_keyboard(&self) -> Result<super::terminal_keyboard::KeyboardKind, String> {
        use super::terminal_keyboard::KeyboardKind;
        match std::fs::read_to_string(self.directory.join(KEYBOARD_FILE)) {
            Ok(key) => KeyboardKind::from_key(&key).ok_or_else(|| {
                "The saved default keyboard is invalid; using the built-in keyboard".to_owned()
            }),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(KeyboardKind::Native),
            Err(_) => Err(
                "The default keyboard could not be read; using the built-in keyboard".to_owned(),
            ),
        }
    }

    pub fn save_default_keyboard(
        &self,
        kind: super::terminal_keyboard::KeyboardKind,
    ) -> Result<(), String> {
        std::fs::write(self.directory.join(KEYBOARD_FILE), kind.key())
            .map_err(|_| "The default keyboard could not be saved".to_owned())
    }

    /// The saved split-keyboard mode; unset or unreadable means Auto.
    pub fn split_keyboard(&self) -> super::terminal_keyboard::SplitMode {
        std::fs::read_to_string(self.directory.join(SPLIT_KEYBOARD_FILE))
            .ok()
            .and_then(|key| super::terminal_keyboard::SplitMode::from_key(&key))
            .unwrap_or_default()
    }

    pub fn save_split_keyboard(
        &self,
        mode: super::terminal_keyboard::SplitMode,
    ) -> Result<(), String> {
        std::fs::write(self.directory.join(SPLIT_KEYBOARD_FILE), mode.key())
            .map_err(|_| "The split keyboard setting could not be saved".to_owned())
    }

    pub fn session_recording_enabled(&self) -> Result<bool, String> {
        Self::read_bool_preference(
            self.directory.join(RECORDING_ENABLED_FILE),
            false,
            "The saved session-recording preference is invalid",
            "The session-recording preference could not be read",
        )
    }

    pub fn save_session_recording_enabled(&self, enabled: bool) -> Result<(), String> {
        std::fs::write(
            self.directory.join(RECORDING_ENABLED_FILE),
            if enabled { "true" } else { "false" },
        )
        .map_err(|_| "The session-recording preference could not be saved".to_owned())
    }

    pub fn keyboard_haptics_enabled(&self) -> Result<bool, String> {
        Self::read_bool_preference(
            self.directory.join(KEYBOARD_HAPTICS_FILE),
            false,
            "The saved keyboard haptics preference is invalid",
            "The keyboard haptics preference could not be read",
        )
    }

    pub fn save_keyboard_haptics_enabled(&self, enabled: bool) -> Result<(), String> {
        std::fs::write(
            self.directory.join(KEYBOARD_HAPTICS_FILE),
            if enabled { "true" } else { "false" },
        )
        .map_err(|_| "The keyboard haptics preference could not be saved".to_owned())
    }

    fn store(&self) -> MutexGuard<'_, ProfileStore> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn read_bool_preference(
        path: PathBuf,
        default: bool,
        invalid: &'static str,
        unreadable: &'static str,
    ) -> Result<bool, String> {
        match std::fs::read_to_string(path) {
            Ok(value) if value.trim() == "true" => Ok(true),
            Ok(value) if value.trim() == "false" => Ok(false),
            Ok(_) => Err(invalid.to_owned()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(default),
            Err(_) => Err(unreadable.to_owned()),
        }
    }

    /// The shared store handle for services that persist their own state
    /// (Dev Tunnel accounts and host trust).
    #[cfg_attr(not(feature = "live-ssh"), allow(dead_code))]
    pub(crate) fn store_handle(&self) -> Arc<Mutex<ProfileStore>> {
        self.store.clone()
    }

    /// The sandbox directory profiles live in: `$HOME/Library/Application
    /// Support/festerm`, which is inside the app container on iOS.
    pub fn default_directory() -> Option<PathBuf> {
        #[cfg(target_os = "android")]
        {
            match festerm_android_platform::storage_directory() {
                Ok(directory) => Some(directory),
                Err(error) => {
                    eprintln!("fesTerm: {error}");
                    None
                }
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let home = std::env::var_os("HOME")?;
            Some(
                PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("festerm"),
            )
        }
    }

    /// Opens the production store with the platform secret store (the iOS
    /// Keychain). When no secure store exists the app still works, but
    /// credentials only last until it closes, and the UI says so.
    pub fn open_default() -> Result<Self, String> {
        #[cfg(all(feature = "live-ssh", target_os = "android"))]
        let _native_directory = festerm_android_platform::application_private_directory()
            .map_err(|_| "Native profile storage is unavailable".to_owned())?;
        let directory = Self::default_directory()
            .ok_or_else(|| "No application storage directory is available".to_owned())?;
        match festerm_secret_store::native_store().and_then(|native| {
            probe_secret_store(native.as_ref())?;
            Ok(native)
        }) {
            Ok(native) => Self::open(&directory, Arc::from(native), true),
            Err(_) => Self::open(
                &directory,
                Arc::new(festerm_secret_store::MemorySecretStore::new()),
                false,
            ),
        }
    }

    /// Whether passwords and keys survive an app restart.
    pub fn durable_credentials(&self) -> bool {
        self.durable_credentials
    }

    fn row(profile: &festerm_mobile_profiles::Profile) -> Option<model::Profile> {
        let (kind, host, username) = match &profile.kind {
            StoredKind::Ssh(ssh) => (
                model::ProfileKind::Ssh,
                ssh.host.as_str(),
                ssh.username.as_str(),
            ),
            StoredKind::Sftp(sftp) => (
                model::ProfileKind::Sftp,
                sftp.host.as_str(),
                sftp.username.as_str(),
            ),
            StoredKind::DevTunnelFiles(files) => (
                model::ProfileKind::DevTunnelFiles,
                files.locator.as_str(),
                "",
            ),
            StoredKind::DevTunnel(tunnel) => (
                model::ProfileKind::DevTunnel,
                match &tunnel.source {
                    festerm_mobile_profiles::TunnelSource::Named { tunnel_name, .. } => {
                        tunnel_name.as_str()
                    }
                    festerm_mobile_profiles::TunnelSource::Imported { destination } => {
                        destination.tunnel_id.as_str()
                    }
                },
                "",
            ),
        };
        Some(model::Profile {
            id: profile.id.as_str().to_owned(),
            name: profile.name.clone(),
            kind,
            detail: model::profile_detail(kind, host, username),
            last_used: profile.last_used_at,
        })
    }

    fn visible(kind: model::ProfileKind, caps: Capabilities) -> bool {
        match kind {
            model::ProfileKind::Ssh => true,
            model::ProfileKind::Sftp => caps.sftp_profiles,
            model::ProfileKind::DevTunnel => caps.dev_tunnel_profiles,
            model::ProfileKind::DevTunnelFiles => {
                cfg!(feature = "host-clients") && caps.dev_tunnel_profiles && caps.sftp_profiles
            }
        }
    }

    /// Profiles in the user's order, limited to kinds the shell can open.
    pub fn rows(&self, caps: Capabilities) -> Vec<model::Profile> {
        let rows = self
            .store()
            .profiles()
            .iter()
            .filter_map(Self::row)
            .filter(|row| Self::visible(row.kind, caps))
            .collect::<Vec<_>>();
        #[cfg(feature = "host-clients")]
        let rows = {
            let mut rows = rows;
            if caps.dev_tunnel_profiles {
                rows.extend(self.store().host_recipes().recipes().iter().map(|recipe| {
                    model::Profile {
                        id: recipe.id.as_str().to_owned(),
                        name: recipe.name.clone(),
                        kind: model::ProfileKind::DevTunnel,
                        detail: model::profile_detail(
                            model::ProfileKind::DevTunnel,
                            recipe
                                .host_hint
                                .as_ref()
                                .map(|hint| hint.name.as_str())
                                .unwrap_or("Saved host"),
                            "",
                        ),
                        last_used: None,
                    }
                }));
            }
            rows
        };
        rows
    }

    /// Most recently launched first, for "Continue working".
    pub fn recents(&self, caps: Capabilities, limit: usize) -> Vec<model::Profile> {
        self.store()
            .recents(limit)
            .into_iter()
            .filter_map(Self::row)
            .filter(|row| Self::visible(row.kind, caps))
            .collect()
    }

    fn id(id: &str) -> Option<ProfileId> {
        ProfileId::parse(id).ok()
    }

    /// A launchable snapshot of a saved SSH profile.
    pub fn spec(&self, id: &str) -> Option<SessionSpec> {
        let id = Self::id(id)?;
        let store = self.store();
        let profile = store.get(&id)?;
        let StoredKind::Ssh(ssh) = &profile.kind else {
            return None;
        };
        Some(SessionSpec {
            profile: Some(id),
            name: profile.name.clone(),
            ssh: ssh.clone(),
        })
    }

    /// A launchable snapshot of a saved Dev Tunnel profile.
    pub fn tunnel_spec(&self, id: &str) -> Option<TunnelSpec> {
        let id = Self::id(id)?;
        let store = self.store();
        let profile = store.get(&id)?;
        let StoredKind::DevTunnel(tunnel) = &profile.kind else {
            return None;
        };
        let name = match &tunnel.source {
            festerm_mobile_profiles::TunnelSource::Named { tunnel_name, .. } => {
                tunnel_name.as_str()
            }
            festerm_mobile_profiles::TunnelSource::Imported { destination } => {
                destination.tunnel_id.as_str()
            }
        };
        Some(TunnelSpec {
            profile: id,
            name: profile.name.clone(),
            account: tunnel.account.clone(),
            tunnel: name.to_owned(),
            session: tunnel.session.clone(),
            take_over: tunnel.take_over_if_attached,
            auto_reconnect: tunnel.auto_reconnect,
        })
    }

    pub fn is_tunnel(&self, id: &str) -> bool {
        self.tunnel_spec(id).is_some()
    }

    /// Creates or updates a named-tunnel profile. An update keeps the host the
    /// user already approved only while the tunnel and account are unchanged.
    pub fn save_tunnel(
        &mut self,
        id: Option<&str>,
        name: &str,
        account: Option<String>,
        tunnel_name: &str,
        session: Option<String>,
        behaviour: TunnelBehaviour,
    ) -> Result<String, String> {
        let existing = id.and_then(Self::id);
        let mut profile = DevTunnelProfile::named(tunnel_name, account.clone());
        profile.session = session;
        profile.take_over_if_attached = behaviour.take_over;
        profile.auto_reconnect = behaviour.auto_reconnect;
        if let Some(existing) = &existing {
            if let Some(StoredKind::DevTunnel(DevTunnelProfile {
                account: old_account,
                source:
                    festerm_mobile_profiles::TunnelSource::Named {
                        tunnel_name: old_tunnel,
                        trusted_host,
                        connect_credential,
                    },
                ..
            })) = self.store().get(existing).map(|stored| stored.kind.clone())
            {
                if old_tunnel == tunnel_name && old_account == account {
                    profile.source = festerm_mobile_profiles::TunnelSource::Named {
                        tunnel_name: old_tunnel,
                        trusted_host,
                        connect_credential,
                    };
                }
            }
        }
        let kind = StoredKind::DevTunnel(profile);
        match existing {
            Some(id) => {
                self.store()
                    .update(&id, name, kind)
                    .map_err(|error| describe(&error))?;
                Ok(id.as_str().to_owned())
            }
            None => self
                .store()
                .create(name, kind)
                .map(|id| id.as_str().to_owned())
                .map_err(|error| describe(&error)),
        }
    }

    /// A launchable snapshot of a saved SFTP profile.
    pub fn sftp_spec(&self, id: &str) -> Option<SftpSpec> {
        let id = Self::id(id)?;
        let store = self.store();
        let profile = store.get(&id)?;
        let StoredKind::Sftp(sftp) = &profile.kind else {
            return None;
        };
        Some(SftpSpec {
            profile: Some(id),
            name: profile.name.clone(),
            host: sftp.host.clone(),
            port: sftp.port,
            username: sftp.username.clone(),
            auth: sftp.auth.clone(),
            start_dir: sftp.start_dir.clone(),
        })
    }

    pub fn is_sftp(&self, id: &str) -> bool {
        self.sftp_spec(id).is_some()
    }

    pub fn host_files_spec(&self, id: &str) -> Option<HostFilesSpec> {
        let id = Self::id(id)?;
        let store = self.store();
        let profile = store.get(&id)?;
        let StoredKind::DevTunnelFiles(destination) = &profile.kind else {
            return None;
        };
        Some(HostFilesSpec {
            profile: id,
            name: profile.name.clone(),
            destination: destination.clone(),
            account_label: store
                .accounts()
                .iter()
                .find(|account| account.id == destination.account)
                .map(|account| format!("@{}", account.login))
                .unwrap_or_else(|| "Sign-in required".into()),
        })
    }

    pub fn save_host_files(
        &mut self,
        id: Option<&str>,
        name: &str,
        destination: festerm_mobile_profiles::DevTunnelFilesProfile,
    ) -> Result<String, String> {
        let kind = StoredKind::DevTunnelFiles(destination);
        match id {
            Some(id) => {
                let id = Self::id(id).ok_or("The Files profile is no longer available")?;
                let mut store = self.store();
                if !store.get(&id).is_some_and(|profile| profile.kind == kind) {
                    return Err("The Files profile changed. Open it again.".into());
                }
                store
                    .update(&id, name, kind)
                    .map_err(|error| describe(&error))?;
                Ok(id.as_str().to_owned())
            }
            None => self
                .store()
                .create(name, kind)
                .map(|id| id.as_str().to_owned())
                .map_err(|error| describe(&error)),
        }
    }

    pub fn save_sftp(
        &mut self,
        id: Option<&str>,
        name: &str,
        sftp: SftpProfile,
    ) -> Result<String, String> {
        match id.and_then(Self::id) {
            Some(id) => {
                self.store()
                    .update(&id, name, StoredKind::Sftp(sftp))
                    .map_err(|error| describe(&error))?;
                Ok(id.as_str().to_owned())
            }
            None => self
                .store()
                .create(name, StoredKind::Sftp(sftp))
                .map(|id| id.as_str().to_owned())
                .map_err(|error| describe(&error)),
        }
    }

    pub fn suggest_name(&self, base: &str) -> String {
        self.store().suggest_name(base)
    }

    pub fn save_ssh(
        &mut self,
        id: Option<&str>,
        name: &str,
        ssh: SshProfile,
    ) -> Result<String, String> {
        match id.and_then(Self::id) {
            Some(id) => {
                self.store()
                    .update(&id, name, StoredKind::Ssh(ssh))
                    .map_err(|error| describe(&error))?;
                Ok(id.as_str().to_owned())
            }
            None => self
                .store()
                .create(name, StoredKind::Ssh(ssh))
                .map(|id| id.as_str().to_owned())
                .map_err(|error| describe(&error)),
        }
    }

    pub fn delete(&mut self, id: &str) -> Result<(), String> {
        let id = Self::id(id).ok_or_else(|| "Profile not found".to_owned())?;
        self.store().delete(&id).map_err(|error| describe(&error))
    }

    /// Moves `id` to just before `before`, or to the end when `before` is
    /// `None`. Positions are resolved in the full store, so profiles the shell
    /// hides keep their places relative to each other.
    pub fn move_before(&mut self, id: &str, before: Option<&str>) -> Result<(), String> {
        let missing = || "Profile not found".to_owned();
        let moved = Self::id(id).ok_or_else(missing)?;
        let mut store = self.store();
        let position = |target: &str| {
            store
                .profiles()
                .iter()
                .position(|profile| profile.id.as_str() == target)
        };
        let from = position(id).ok_or_else(missing)?;
        let index = match before {
            Some(target) if target == id => return Ok(()),
            Some(target) => {
                let to = position(target).ok_or_else(missing)?;
                if from < to {
                    to - 1
                } else {
                    to
                }
            }
            None => usize::MAX,
        };
        store
            .move_profile(&moved, index)
            .map_err(|error| describe(&error))
    }

    pub fn mark_used(&mut self, id: &str) {
        if let Some(id) = Self::id(id) {
            // Recency is a convenience; a failed write must not block connecting.
            let _ = self.store().mark_used(&id);
        }
    }

    /// The name and settings of a saved SSH profile, for the editor.
    pub fn ssh_profile(&self, id: &str) -> Option<(String, SshProfile)> {
        let spec = self.spec(id)?;
        Some((spec.name, spec.ssh))
    }

    pub fn authentication(&self, auth: &SshAuth) -> SshAuthentication {
        self.store().ssh_authentication(auth)
    }

    pub fn credential_status(&self, auth: &SshAuth) -> CredentialStatus {
        self.store().credential_status(auth)
    }

    pub fn store_password(&self, password: String) -> Result<SshAuth, String> {
        self.store()
            .store_password(password)
            .map_err(|error| describe(&error))
    }

    pub fn import_key(
        &self,
        text: &str,
        passphrase: Option<&str>,
    ) -> Result<SshAuth, KeyImportFailure> {
        let parsed = keys::parse_private_key(text, passphrase).map_err(|error| match error {
            KeyImportError::PassphraseRequired => KeyImportFailure::PassphraseRequired,
            other => KeyImportFailure::Message(capitalized(&other.to_string())),
        })?;
        self.store()
            .store_key(parsed)
            .map_err(|error| KeyImportFailure::Message(describe(&error)))
    }

    pub fn generate_key(&self, comment: &str) -> Result<SshAuth, String> {
        let parsed =
            keys::generate_ed25519(comment).map_err(|error| capitalized(&error.to_string()))?;
        self.store()
            .store_key(parsed)
            .map_err(|error| describe(&error))
    }

    /// Deletes a credential that was stored but never attached to a profile.
    pub fn discard_credential(&self, auth: &SshAuth) {
        let secret = match auth {
            SshAuth::Ask => return,
            SshAuth::Password { secret } | SshAuth::Key { secret, .. } => secret,
        };
        let _ = self.store().discard_unused_secret(secret);
    }

    pub fn pinned_fingerprint(&self, identity: &HostIdentity) -> Option<String> {
        self.hosts.trusted_fingerprint(identity).map(str::to_owned)
    }

    pub fn trust_host(&mut self, identity: &HostIdentity, fingerprint: &str) -> Result<(), String> {
        self.hosts
            .trust(identity, fingerprint)
            .map_err(|error| error.to_string())
    }

    pub fn trusted_hosts(&self) -> Vec<TrustedHostRow> {
        self.hosts
            .hosts()
            .iter()
            .map(|known| TrustedHostRow {
                host: known.host.clone(),
                port: known.port,
                fingerprint: known.fingerprint.clone(),
            })
            .collect()
    }

    pub fn forget_host(&mut self, host: &str, port: u16) -> Result<(), String> {
        let identity =
            HostIdentity::new(host, port).map_err(|_| "Invalid trusted host".to_owned())?;
        self.hosts
            .forget(&identity)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

fn capitalized(text: &str) -> String {
    let mut characters = text.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + characters.as_str()
    })
}

/// A short message for the editor; secret values are never part of it.
fn describe(error: &ProfileError) -> String {
    match error {
        ProfileError::Validation(validation) => match validation.field {
            "name" => "Enter a valid profile name".to_owned(),
            "host" => "Enter a valid host".to_owned(),
            "username" => "Enter a valid username".to_owned(),
            "port" => "Enter a valid port".to_owned(),
            "remote_session.name" => {
                "Enter a valid session name (letters, digits, - _ .)".to_owned()
            }
            _ => capitalized(&validation.to_string()),
        },
        other => capitalized(&other.to_string()),
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A store in a unique directory under the workspace `target` dir, with
    /// an in-memory secret store.
    pub fn profiles() -> Profiles {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/mobile-profile-tests")
            .join(format!(
                "{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
        let _ = std::fs::remove_dir_all(&directory);
        Profiles::open(
            &directory,
            Arc::new(festerm_secret_store::MemorySecretStore::new()),
            true,
        )
        .expect("test profile store")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(feature = "live-ssh", unix))]
    #[test]
    fn background_transfers_default_on_honor_opt_out_and_refuse_invalid_storage() {
        let profiles = testing::profiles();
        assert!(profiles.background_transfers_enabled().unwrap());
        profiles.save_background_transfers_enabled(false).unwrap();
        assert!(!profiles.background_transfers_enabled().unwrap());
        profiles.save_background_transfers_enabled(true).unwrap();
        assert!(profiles.background_transfers_enabled().unwrap());
        std::fs::write(profiles.directory.join("background-transfers"), "invalid").unwrap();
        assert!(profiles.background_transfers_enabled().is_err());
    }

    #[test]
    fn default_keyboard_errors_are_reported_instead_of_overwriting_the_preference() {
        use crate::terminal_keyboard::KeyboardKind;
        let profiles = testing::profiles();
        let path = profiles.directory.join(KEYBOARD_FILE);
        std::fs::write(&path, "unknown-keyboard").unwrap();
        assert!(profiles.default_keyboard().unwrap_err().contains("invalid"));
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(profiles.default_keyboard().is_err());
        assert!(profiles
            .save_default_keyboard(KeyboardKind::ShellRow)
            .is_err());
    }

    #[test]
    fn recording_and_keyboard_haptics_preferences_default_off_and_persist() {
        let profiles = testing::profiles();
        assert!(!profiles.session_recording_enabled().unwrap());
        assert!(!profiles.keyboard_haptics_enabled().unwrap());

        profiles.save_session_recording_enabled(true).unwrap();
        profiles.save_keyboard_haptics_enabled(true).unwrap();
        assert!(profiles.session_recording_enabled().unwrap());
        assert!(profiles.keyboard_haptics_enabled().unwrap());
    }

    #[test]
    fn malformed_opt_in_preferences_fail_closed() {
        let profiles = testing::profiles();
        std::fs::write(
            profiles.directory.join(RECORDING_ENABLED_FILE),
            "unexpected",
        )
        .unwrap();
        std::fs::write(profiles.directory.join(KEYBOARD_HAPTICS_FILE), "unexpected").unwrap();
        assert!(profiles.session_recording_enabled().is_err());
        assert!(profiles.keyboard_haptics_enabled().is_err());
    }

    fn ssh(auth: SshAuth, remote_session: RemoteSession) -> SshProfile {
        SshProfile {
            host: "web.example.net".to_owned(),
            port: 22,
            username: "deploy".to_owned(),
            auth,
            remote_session,
            recovery: Default::default(),
        }
    }

    #[test]
    fn moving_a_profile_before_another_or_to_the_end_persists_the_order() {
        let mut profiles = testing::profiles();
        let ids: Vec<String> = ["alpha", "bravo", "charlie"]
            .iter()
            .map(|name| {
                profiles
                    .save_ssh(None, name, ssh(SshAuth::Ask, RemoteSession::Plain))
                    .unwrap()
            })
            .collect();
        let names = |profiles: &Profiles| -> Vec<String> {
            profiles
                .rows(Capabilities::production())
                .into_iter()
                .map(|row| row.name)
                .collect()
        };
        profiles.move_before(&ids[0], Some(&ids[2])).unwrap();
        assert_eq!(names(&profiles), ["bravo", "alpha", "charlie"]);
        profiles.move_before(&ids[2], Some(&ids[1])).unwrap();
        assert_eq!(names(&profiles), ["charlie", "bravo", "alpha"]);
        profiles.move_before(&ids[2], None).unwrap();
        assert_eq!(names(&profiles), ["bravo", "alpha", "charlie"]);
        profiles.move_before(&ids[1], Some(&ids[1])).unwrap();
        assert_eq!(names(&profiles), ["bravo", "alpha", "charlie"]);
        assert!(profiles.move_before(&ids[1], Some("missing")).is_err());
    }

    #[test]
    fn mobile_profiles_crud_recents_and_remote_session_strategy() {
        let mut profiles = testing::profiles();
        let id = profiles
            .save_ssh(
                None,
                "prod-web",
                ssh(
                    SshAuth::Ask,
                    RemoteSession::Tmux {
                        name: "work".to_owned(),
                    },
                ),
            )
            .unwrap();
        let spec = profiles.spec(&id).unwrap();
        assert_eq!(spec.persistent_label().as_deref(), Some("tmux · work"));
        assert!(matches!(
            spec.strategy(),
            Some(SessionStrategy::Persistent { .. })
        ));
        assert!(profiles.recents(Capabilities::production(), 2).is_empty());
        profiles.mark_used(&id);
        assert_eq!(profiles.recents(Capabilities::production(), 2).len(), 1);
        profiles
            .save_ssh(
                Some(&id),
                "prod-web",
                ssh(SshAuth::Ask, RemoteSession::Plain),
            )
            .unwrap();
        assert_eq!(profiles.spec(&id).unwrap().persistent_label(), None);
        assert!(profiles
            .save_ssh(
                None,
                "bad",
                ssh(
                    SshAuth::Ask,
                    RemoteSession::Tmux {
                        name: "a b; rm".to_owned()
                    }
                )
            )
            .is_err());
        profiles.delete(&id).unwrap();
        assert!(profiles.rows(Capabilities::production()).is_empty());
    }

    #[test]
    fn mobile_profiles_keys_are_generated_stored_and_rejected_when_invalid() {
        let profiles = testing::profiles();
        let generated = profiles.generate_key("fesTerm iPhone").unwrap();
        let SshAuth::Key { key, .. } = &generated else {
            panic!("generated credential is a key");
        };
        assert!(key.public_key.starts_with("ssh-ed25519 "));
        assert_eq!(
            profiles.credential_status(&generated),
            CredentialStatus::Present
        );
        profiles.discard_credential(&generated);
        assert_ne!(
            profiles.credential_status(&generated),
            CredentialStatus::Present
        );
        assert!(matches!(
            profiles.import_key("not a key", None),
            Err(KeyImportFailure::Message(_))
        ));
    }

    #[test]
    fn mobile_profiles_trusted_hosts_persist_and_can_be_forgotten() {
        let mut profiles = testing::profiles();
        let identity = HostIdentity::new("web.example.net", 22).unwrap();
        assert!(profiles.pinned_fingerprint(&identity).is_none());
        profiles
            .trust_host(
                &identity,
                "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            )
            .unwrap();
        assert!(profiles.pinned_fingerprint(&identity).is_some());
        assert_eq!(profiles.trusted_hosts().len(), 1);
        profiles.forget_host("web.example.net", 22).unwrap();
        assert!(profiles.pinned_fingerprint(&identity).is_none());
    }
}
