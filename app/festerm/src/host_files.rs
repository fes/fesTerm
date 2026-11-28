//! Desktop Files authentication/tab composition; the protocol adapter is shared.
pub(crate) use festerm_tunnel_bridge::files_endpoint::{
    DeleteObservation, DeleteOutcome, DirectorySnapshotError, FilesChannel, FilesEndpoint,
    FirstFailure,
};
use festerm_tunnel_bridge::{
    file_client::NavigationPreference,
    host_client::ordinary::{ExpectedHost, Files},
};
use std::{future::Future, pin::Pin};
use tokio_util::sync::CancellationToken;

/// The stable identity of an authenticated Files opening, held for foreground
/// recovery only. Current account and host authority are checked on reopening.
#[derive(Clone, Debug)]
pub(crate) struct FilesRecoveryPin {
    pub(crate) account_id: u64,
    pub(crate) expected_host: ExpectedHost,
}

/// Worker-only ownership handoff. These streams never enter configuration or
/// the tab's presentation state, and share the retained account lifetime.
pub(crate) struct FilesConnection {
    pub browsing: Files,
    pub transfer: Files,
    pub account_id: u64,
    pub lifetime: CancellationToken,
    pub navigation: NavigationPreference,
}
pub(crate) type ConnectFiles = Pin<
    Box<dyn Future<Output = Result<FilesConnection, super::host_browser::RequestFailure>> + Send>,
>;

// Keep synchronous privacy/vault preparation separate from protocol I/O.
async fn prepare_files_account<T: Send + 'static>(
    request: &CancellationToken,
    prepare: impl FnOnce() -> Result<T, super::host_browser::RequestFailure> + Send + 'static,
) -> Result<T, super::host_browser::RequestFailure> {
    if request.is_cancelled() {
        return Err("Files connection cancelled.".into());
    }
    // A started native call cannot be cancelled by dropping its JoinHandle.
    // The closure retains its existing connection permit until it really drains.
    let job = tokio::task::spawn_blocking(prepare);
    let prepared = tokio::select! {
        biased;
        _ = request.cancelled() => return Err("Files connection cancelled.".into()),
        result = job => result.map_err(|_| {
            super::host_browser::RequestFailure::from("Files account preparation could not complete.")
        })??,
    };
    if request.is_cancelled() {
        return Err("Files connection cancelled.".into());
    }
    Ok(prepared)
}

impl super::FesTermApp {
    pub(super) fn start_configured_files(
        &mut self,
        profile_id: &str,
        context: &eframe::egui::Context,
    ) {
        let Some(profile) = self
            .state
            .configuration()
            .profile(profile_id)
            .and_then(festerm_config::Profile::as_dev_tunnel_files)
        else {
            return;
        };
        let target = crate::sftp_file_manager::HostFilesLaunchTarget {
            label: profile.identifier().into(),
            profile_id: Some(profile.identifier().into()),
            account: profile.account().map(str::to_owned),
            locator: profile.host().into(),
        };
        self.start_host_files(target, context);
    }

    pub(super) fn start_host_files(
        &mut self,
        target: crate::sftp_file_manager::HostFilesLaunchTarget,
        context: &eframe::egui::Context,
    ) {
        self.open_host_files(target, None, context);
    }

    pub(super) fn reopen_host_files(
        &mut self,
        target: crate::sftp_file_manager::HostFilesLaunchTarget,
        pin: FilesRecoveryPin,
        navigation: NavigationPreference,
        context: &eframe::egui::Context,
    ) {
        self.open_host_files(target, Some((pin, navigation)), context);
    }

    fn open_host_files(
        &mut self,
        target: crate::sftp_file_manager::HostFilesLaunchTarget,
        recovery: Option<(FilesRecoveryPin, NavigationPreference)>,
        context: &eframe::egui::Context,
    ) {
        use festerm_tunnel_bridge::host_client::{
            self,
            ordinary::{
                open_files, open_files_pinned, open_files_pinned_reviewed, open_files_reviewed,
                OrdinaryKeyIndex,
            },
        };
        use festerm_tunnel_client::{host_control::ConnectionPermit, service};
        if !context.input(|input| input.focused) {
            return;
        }
        if festerm_config::Profile::dev_tunnel_files(
            &target.label,
            target.account.clone(),
            &target.locator,
        )
        .is_err()
        {
            self.secure_storage_feedback = Some(
                "The Files destination metadata is invalid. Review its name, account and host.",
            );
            return;
        }
        if service::locator(&target.locator).is_err() {
            self.secure_storage_feedback =
                Some("The selected Files host is invalid. Choose it again.");
            return;
        }
        if let Some(profile_id) = &target.profile_id {
            let current = self
                .state
                .configuration()
                .profile(profile_id)
                .and_then(festerm_config::Profile::as_dev_tunnel_files)
                .is_some_and(|profile| {
                    profile.host() == target.locator
                        && profile.account() == target.account.as_deref()
                });
            if !current {
                self.secure_storage_feedback =
                    Some("The Files profile changed. Review it again before connecting.");
                return;
            }
        }
        let Some(account) = target
            .account
            .as_deref()
            .and_then(|key| self.state.configuration().account(key))
            .cloned()
        else {
            self.secure_storage_feedback =
                Some("Choose a signed-in account in the Files profile before connecting.");
            return;
        };
        if recovery
            .as_ref()
            .is_some_and(|(pin, _)| pin.account_id != account.account_id())
        {
            self.secure_storage_feedback =
                Some("The original Files account changed. Choose the account and host again.");
            return;
        }
        let store = match &self.secret_store {
            Ok(store) => store.clone(),
            Err(_) => {
                self.secure_storage_feedback =
                    Some("Native secure storage is unavailable. No Files fallback was attempted.");
                return;
            }
        };
        let account_cancel = match self.state.ordinary_account_token(&account) {
            Ok(token) => token,
            Err(message) => {
                self.secure_storage_feedback = Some(message);
                return;
            }
        };
        let permit = match ConnectionPermit::reserve(&self.state.host_client_budgets) {
            Ok(permit) => std::sync::Arc::new(permit),
            Err(_) => {
                self.secure_storage_feedback =
                    Some("The HOST connection budget is busy. Retry Files explicitly.");
                return;
            }
        };
        let lifetime = account_cancel.child_token();
        let request = lifetime.clone();
        let owner_cancel = lifetime.clone();
        let budgets = self.state.host_client_budgets.clone();
        let locator = target.locator.clone();
        let wake = context.clone();
        let connect: ConnectFiles = Box::pin(async move {
            if request.is_cancelled() {
                return Err("Files connection cancelled.".into());
            }
            let prepared_account = account.clone();
            let preparation_cancel = request.clone();
            let (identity, guard) = prepare_files_account(&request, move || {
                super::host_browser::prepare_ordinary_account(
                    &prepared_account,
                    store.as_ref(),
                    account_cancel,
                    permit,
                    super::host_browser::PrivacyPreparationDiagnostic::new(1),
                    preparation_cancel,
                    wake,
                    #[cfg(test)]
                    std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                )
            })
            .await?;
            if request.is_cancelled() {
                return Err("Files connection cancelled.".into());
            }
            // Closing this tab fences only its two streams. The retained
            // parent guard still observes account/privacy retirement, while
            // closing one protocol client cannot cancel its sibling or account.
            let parent_guard = guard;
            let guard = host_client::ordinary::OrdinaryAccountGuard::new(
                request.clone(),
                std::sync::Arc::new(move || parent_guard.check()),
            );
            let index = OrdinaryKeyIndex::native()
                .map_err(|error| super::host_browser::RequestFailure::from(error.message()))?;
            let browsing = if let Some((pin, _)) = &recovery {
                open_files_pinned_reviewed(
                    &identity,
                    &locator,
                    index.clone(),
                    &budgets,
                    guard.clone(),
                    &request,
                    None,
                    &pin.expected_host,
                )
                .await
            } else {
                open_files_reviewed(
                    &identity,
                    &locator,
                    index.clone(),
                    &budgets,
                    guard.clone(),
                    &request,
                    None,
                )
                .await
            }
            .map_err(|error| super::host_browser::RequestFailure::from(error.to_string()))?
            .ok_or_else(|| {
                super::host_browser::RequestFailure::from(
                    "Files are disabled on the authenticated host.",
                )
            })?;
            let scope = browsing.scope().clone();
            let transfer = if let Some((pin, _)) = &recovery {
                open_files_pinned(
                    &identity,
                    &locator,
                    index,
                    &budgets,
                    guard.clone(),
                    &request,
                    Some(&scope),
                    &pin.expected_host,
                )
                .await
            } else {
                open_files(
                    &identity,
                    &locator,
                    index,
                    &budgets,
                    guard.clone(),
                    &request,
                    Some(&scope),
                )
                .await
            }
            .map_err(|error| super::host_browser::RequestFailure::from(error.to_string()))?
            .ok_or_else(|| {
                super::host_browser::RequestFailure::from(
                    "Files were disabled while opening the transfer stream.",
                )
            })?;
            guard
                .check()
                .map_err(|_| "OS privacy or account state changed.")?;
            if request.is_cancelled() {
                return Err("Files connection cancelled.".into());
            }
            Ok(FilesConnection {
                browsing,
                transfer,
                account_id: account.account_id(),
                lifetime: request,
                navigation: recovery.map_or(NavigationPreference::DefaultStart, |(_, mode)| mode),
            })
        });
        let settings = self.state.configuration().interface_settings();
        let local = settings
            .default_sftp_local_directory()
            .map(std::path::Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(crate::sftp_file_manager::local_home_directory);
        let tab = crate::sftp_file_manager::SftpFileManagerTab::new_files(
            target,
            connect,
            owner_cancel,
            local,
            settings.sftp_pane_order(),
            context,
        );
        self.state.place_sftp_file_manager(tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{app::FesTermApp, sftp_file_manager::HostFilesLaunchTarget};
    use festerm_config::{AccountProvider, Configuration, DevTunnelAccount};
    use festerm_secret_store::{SecretReference, SecretStoreError};
    use festerm_tunnel_bridge::owner_auth::PinnedHost;

    #[test]
    fn desktop_files_recovery_refuses_remapped_provider_account_before_preparation() {
        let label = "owned-account";
        let pin = FilesRecoveryPin {
            account_id: 42,
            expected_host: ExpectedHost {
                host: PinnedHost {
                    host: Default::default(),
                    host_key_fingerprint: format!("SHA256:{}", "A".repeat(43)),
                },
                installation: Default::default(),
                principal: Default::default(),
            },
        };
        let target = HostFilesLaunchTarget {
            label: "Owned Files".into(),
            profile_id: None,
            account: Some(label.into()),
            locator: "owned.use".into(),
        };
        let context = eframe::egui::Context::default();
        for (account_id, feedback) in [
            (
                43,
                "The original Files account changed. Choose the account and host again.",
            ),
            (
                42,
                "Native secure storage is unavailable. No Files fallback was attempted.",
            ),
        ] {
            let account = DevTunnelAccount::new(
                label,
                AccountProvider::Github,
                account_id,
                "owned-login",
                SecretReference::generate(),
            )
            .unwrap();
            let (configuration, stored_label) =
                Configuration::empty().with_account(account).unwrap();
            assert_eq!(stored_label, label);
            let mut app = FesTermApp::for_test_with_configuration(configuration);
            // The unchanged account should reach this sentinel. A replacement
            // must refuse before this check or any account preparation.
            app.secret_store = Err(SecretStoreError::LockedOrUnavailable);
            let tab_count = app.state.tabs().len();
            for navigation in [
                NavigationPreference::ChooseLocation,
                NavigationPreference::DefaultStart,
            ] {
                app.secure_storage_feedback = None;
                let mut output = context.run_ui(
                    eframe::egui::RawInput {
                        focused: true,
                        ..Default::default()
                    },
                    |_| app.reopen_host_files(target.clone(), pin.clone(), navigation, &context),
                );
                output.textures_delta.clear();
                assert_eq!(app.secure_storage_feedback, Some(feedback));
                assert_eq!(app.state.tabs().len(), tab_count);
            }
        }
    }

    struct PreparationStore {
        entered: std::sync::mpsc::Sender<()>,
        release: std::sync::Mutex<Option<std::sync::mpsc::Receiver<()>>>,
    }

    impl festerm_secret_store::SecretStore for PreparationStore {
        fn put(
            &self,
            _: &festerm_secret_store::SecretBytes,
        ) -> Result<SecretReference, SecretStoreError> {
            Err(SecretStoreError::Unsupported)
        }
        fn get(
            &self,
            _: &SecretReference,
        ) -> Result<festerm_secret_store::SecretBytes, SecretStoreError> {
            // Native blocking APIs and expired-identity renewal may drive their
            // own runtime. This must not execute inside the Files async poll.
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            runtime.block_on(async {});
            self.entered.send(()).unwrap();
            if let Some(release) = self.release.lock().unwrap().take() {
                release
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap();
            }
            Err(SecretStoreError::Missing)
        }
        fn update(
            &self,
            _: &SecretReference,
            _: &festerm_secret_store::SecretBytes,
        ) -> Result<(), SecretStoreError> {
            Err(SecretStoreError::Unsupported)
        }
        fn delete(&self, _: &SecretReference) -> Result<bool, SecretStoreError> {
            Err(SecretStoreError::Unsupported)
        }
    }

    fn preparation(
        store: PreparationStore,
        request: CancellationToken,
        permit: std::sync::Arc<festerm_tunnel_client::host_control::ConnectionPermit>,
    ) -> impl FnOnce() -> Result<(), super::super::host_browser::RequestFailure> + Send {
        move || {
            let account = DevTunnelAccount::new(
                "owned-preparation",
                AccountProvider::Github,
                42,
                "owned-login",
                SecretReference::generate(),
            )
            .unwrap();
            super::super::host_browser::prepare_ordinary_account(
                &account,
                &store,
                CancellationToken::new(),
                permit,
                super::super::host_browser::PrivacyPreparationDiagnostic::new(1),
                request,
                eframe::egui::Context::default(),
                std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            )
            .map(|_| ())
        }
    }

    #[test]
    fn desktop_files_preparation_runs_native_store_outside_async_context() {
        let (entered, observed) = std::sync::mpsc::channel();
        let budgets = festerm_host_protocol::Budgets::default();
        let permit = std::sync::Arc::new(
            festerm_tunnel_client::host_control::ConnectionPermit::reserve(&budgets).unwrap(),
        );
        let request = CancellationToken::new();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let result = runtime.block_on(prepare_files_account(
            &request,
            preparation(
                PreparationStore {
                    entered,
                    release: std::sync::Mutex::new(None),
                },
                request.clone(),
                permit,
            ),
        ));
        assert!(result.is_err()); // Missing fixture credentials never reach a resolver.
        observed.try_recv().unwrap();
    }

    struct ReleaseOnDrop(Option<std::sync::mpsc::Sender<()>>);
    impl Drop for ReleaseOnDrop {
        fn drop(&mut self) {
            if let Some(sender) = self.0.take() {
                let _ = sender.send(());
            }
        }
    }
    struct SignalOnDrop(std::sync::mpsc::Sender<()>);
    impl Drop for SignalOnDrop {
        fn drop(&mut self) {
            let _ = self.0.send(());
        }
    }

    #[test]
    fn desktop_files_preparation_owner_close_keeps_blocked_job_budget_until_drain() {
        use festerm_tunnel_client::host_control::ConnectionPermit;
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            mpsc, Arc,
        };
        let budgets = festerm_host_protocol::Budgets::default();
        let permit = Arc::new(ConnectionPermit::reserve(&budgets).unwrap());
        let retained = Arc::downgrade(&permit);
        let others: Vec<_> = (1..festerm_host_protocol::MAX_CLIENTS)
            .map(|_| ConnectionPermit::reserve(&budgets).unwrap())
            .collect();
        let (entered, observed) = mpsc::channel();
        let (release, blocked) = mpsc::channel();
        let release = ReleaseOnDrop(Some(release));
        let (closed, closed_observed) = mpsc::channel();
        let request = CancellationToken::new();
        let pending = request.clone();
        let resolver_called = Arc::new(AtomicBool::new(false));
        let resolver = resolver_called.clone();
        let connect: ConnectFiles = Box::pin(async move {
            let _closed = SignalOnDrop(closed);
            prepare_files_account(
                &pending,
                preparation(
                    PreparationStore {
                        entered,
                        release: std::sync::Mutex::new(Some(blocked)),
                    },
                    pending.clone(),
                    permit,
                ),
            )
            .await?;
            resolver.store(true, Ordering::Release);
            Err("Owned resolver sentinel must remain unused.".into())
        });
        let tab = crate::sftp_file_manager::SftpFileManagerTab::new_files(
            HostFilesLaunchTarget {
                label: "Owned preparation".into(),
                profile_id: None,
                account: None,
                locator: "owned.use".into(),
            },
            connect,
            request.clone(),
            std::env::temp_dir(),
            Default::default(),
            &eframe::egui::Context::default(),
        );
        observed
            .recv_timeout(std::time::Duration::from_secs(3))
            .unwrap();
        drop(tab); // Actual tab Drop signals its owner and cancels this request.
        closed_observed
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap();
        assert!(request.is_cancelled());
        assert!(retained.upgrade().is_some());
        assert!(ConnectionPermit::reserve(&budgets).is_err());
        assert!(!resolver_called.load(Ordering::Acquire));
        drop(release);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while retained.upgrade().is_some() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(retained.upgrade().is_none());
        assert!(ConnectionPermit::reserve(&budgets).is_ok());
        assert!(!resolver_called.load(Ordering::Acquire));
        drop(others);
    }

    #[test]
    fn desktop_files_preparation_rejects_late_success_and_sanitizes_worker_failure() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let request = CancellationToken::new();
            let retired = request.clone();
            let result = prepare_files_account(&request, move || {
                retired.cancel();
                Ok(())
            })
            .await;
            assert_eq!(result.unwrap_err().message, "Files connection cancelled.");
            let result = prepare_files_account::<()>(&CancellationToken::new(), || {
                panic!("OWNED_PANIC_PAYLOAD_MUST_NOT_ENTER_CONNECTION_FEEDBACK")
            })
            .await;
            let error = result.unwrap_err();
            assert_eq!(
                error.message,
                "Files account preparation could not complete."
            );
            assert!(!error.needs_sign_in);
            let cancelled = CancellationToken::new();
            cancelled.cancel();
            let result = prepare_files_account::<()>(&cancelled, || {
                panic!("Cancelled preparation must not start")
            })
            .await;
            assert_eq!(result.unwrap_err().message, "Files connection cancelled.");
        });
    }
}
