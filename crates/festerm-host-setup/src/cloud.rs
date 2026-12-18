//! Foreground account scope and zero-shell cloud provisioning. Optional runtime
//! relay admission reuses only the exact existing protected identity/receipt;
//! the lifecycle journal remains consent authority.

use crate::{
    lifecycle::{Binding, Origin, Phase, Snapshot, Store, Ticket},
    protected_state::Lease,
};
use festerm_secret_store::{SecretBytes, SecretReference, SecretStore};
use festerm_sessiond::private_storage as storage;
use festerm_tunnel_bridge::host_identity::HostIdentity;
use festerm_tunnel_client::{
    host::{
        CreateAccess, CreateError, CreateProtocol, Management, Observation, PreparedCreate,
        Receipt, Resource, HOST_LABEL, HOST_PORT,
    },
    identity::{self, DevicePrompt, Identity},
    Error as AccountError, Https,
};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
};
use tokio_util::sync::CancellationToken;

/// No-UI process boundary for the dedicated owner-readiness CLI only.
#[cfg(target_os = "macos")]
pub fn initialize_owner_readiness_store() -> io::Result<()> {
    festerm_secret_store::initialize_headless_keychain()
        .map_err(|_| io::Error::other("host.owner_readiness_storage_unavailable"))
}

/// Dedicated serving/start process only, before threads or native stores.
#[cfg(target_os = "macos")]
pub fn initialize_headless_account_store() -> io::Result<()> {
    festerm_secret_store::initialize_headless_keychain()
        .map_err(|_| refused("host.headless_keychain_ui_fence_unavailable"))
}

#[cfg(feature = "host-runtime")]
pub(crate) fn cancelled_account_work() -> io::Error {
    refused("host.cloud_cancelled")
}

#[cfg(feature = "host-runtime")]
pub(crate) fn terminal_ordinary_renewal(error: io::Error) -> io::Error {
    if crate::diagnostics::contains_source_type::<CloudCancelled>(&error) {
        return error;
    }
    // Provider refresh may already have rotated credentials. Preserve only the
    // content-free diagnostic, not a TransientRelay marker that would replay
    // refresh against the old/uncertain native value.
    let terminal = refused("host.ordinary_account_renewal_failed");
    match crate::diagnostics::from_io_error(&error) {
        Some(diagnostic) => crate::diagnostics::attach(terminal, diagnostic),
        None => terminal,
    }
}

const RECORD: &str = "host-cloud.json";
const LOCK: &str = "host-cloud.lock";
pub const HOST_IDENTITY_FILE: &str = "host-identity";

mod initial_authorization_history;

fn refused(stage: &'static str) -> io::Error {
    match stage {
        "host.cloud_cancelled" => io::Error::other(CloudCancelled(stage)),
        _ => io::Error::other(stage),
    }
}

#[cfg(feature = "host-runtime")]
#[derive(Debug)]
struct TransientRelay(&'static str);

#[cfg(feature = "host-runtime")]
impl std::fmt::Display for TransientRelay {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

#[cfg(feature = "host-runtime")]
impl std::error::Error for TransientRelay {}

#[cfg(feature = "host-runtime")]
pub(crate) fn transient_relay(stage: &'static str) -> io::Error {
    io::Error::other(TransientRelay(stage))
}

#[cfg(all(feature = "host-runtime", any(feature = "native-services", test)))]
pub(crate) fn is_transient_relay(error: &io::Error) -> bool {
    crate::diagnostics::contains_source_type::<TransientRelay>(error)
}

#[derive(Debug)]
struct CloudCancelled(&'static str);

impl std::fmt::Display for CloudCancelled {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0)
    }
}

impl std::error::Error for CloudCancelled {}

#[cfg(all(feature = "host-runtime", feature = "native-services"))]
pub(crate) fn is_cancelled(error: &io::Error) -> bool {
    crate::diagnostics::contains_source_type::<CloudCancelled>(error)
}

fn account_error(error: AccountError) -> io::Error {
    let diagnostic = crate::diagnostics::from_bare_account_error(error);
    let original = error.original_error();
    #[cfg(feature = "host-runtime")]
    if original == AccountError::RateLimited {
        return crate::diagnostics::attach(transient_relay("host.cloud_rate_limited"), diagnostic);
    }
    crate::diagnostics::attach(
        refused(match original {
            AccountError::Cancelled => "host.cloud_cancelled",
            AccountError::Expired | AccountError::Store => "host.sign_in_required",
            AccountError::Denied => "host.cloud_denied",
            AccountError::AccountChanged => "host.cloud_account_changed",
            AccountError::IdentityChanged => "host.cloud_identity_changed",
            AccountError::Network => "host.cloud_offline_or_unknown",
            AccountError::RateLimited => "host.cloud_rate_limited",
            _ => "host.cloud_response_refused",
        }),
        diagnostic,
    )
}

fn os_user() -> io::Result<String> {
    #[cfg(unix)]
    return festerm_unix_security::current_user_id().map(|id| format!("uid:{id}"));
    #[cfg(windows)]
    return festerm_windows_security::current_user_service_context().map(|(sid, _)| sid);
    #[cfg(not(any(unix, windows)))]
    Err(refused("host.cloud_platform_unavailable"))
}

pub(crate) fn subject(id: u64) -> String {
    format!("github:{id}")
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    version: u16,
    installation: String,
    origin: Origin,
    os_user: String,
    ticket: Ticket,
    account_id: u64,
    credential: String,
    authenticated: bool,
    host_id: String,
    fingerprint: String,
    resource: Option<Resource>,
    creation_name: Option<String>,
    submitted: bool,
    receipt: Option<Receipt>,
}

/// Nonportable foreground intent. Only this live handle can initiate sign-in.
/// It carries no token and cannot be deserialized from a configuration file.
pub struct Foreground {
    record: Record,
    // Only the handle that published this reference may attempt native create.
    // A failed/unknown create consumes it permanently; reopening never rearms.
    fresh_creation: std::sync::atomic::AtomicBool,
}

/// Foreground acknowledgement of retained cloud uncertainty, not absence,
/// deletion, creation consent or native-stop evidence. Not deserializable.
pub struct UncertainRecovery {
    record: Record,
    epoch: u64,
}

/// Live review of an exact retained-bound interrupted Enable. No credential,
/// provider observation or Enable authority; never serialized or logged.
#[derive(Clone)]
pub struct BoundEnableDiscardReview {
    snapshot: Snapshot,
    cloud_bytes: Vec<u8>,
    used: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl std::fmt::Debug for BoundEnableDiscardReview {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("BoundEnableDiscardReview { .. }")
    }
}

/// Cloud presence is not endpoint readiness. No variant claims Ready until
/// service/channel/principal checks are composed by their separate owners.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Health {
    PresentEndpointUnqualified { receipt: Receipt },
    Absent,
}

/// Sanitized, display-only protected receipt metadata, never deletion authority.
/// A stored context alone does not establish current provider ownership.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct CleanupContext {
    pub installation: String,
    pub epoch: u64,
    pub account_id: u64,
    pub cluster: String,
    pub tunnel_id: String,
    pub ownership_label: String,
    pub incarnation: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Cleanup {
    /// Exact authenticated absence was observed; the tombstone was committed.
    Removed,
    /// The official API has no documented generation-atomic delete contract.
    /// No DELETE was sent and the protected receipt remains pending.
    GenerationConditionalDeleteUnavailable { context: CleanupContext },
}

/// Desktop and headless share this adapter. Construction has no side effects.
pub struct CloudHostAdapter<'a> {
    store: &'a Store,
    #[cfg(test)]
    fixture_user: Option<&'static str>,
}

/// Provider credentials are ready before ordinary wire admission begins.
#[cfg(feature = "host-runtime")]
pub(crate) struct PreparedOrdinaryObserver {
    identity: Identity,
    exact: Receipt,
    network: NativeNetwork,
    pub(crate) record_digest: [u8; 32],
}

#[cfg(feature = "host-runtime")]
impl PreparedOrdinaryObserver {
    #[cfg(test)]
    pub(crate) fn expired_fixture(resource: Resource) -> Self {
        let mut encoded = b"FESTERM_GITHUB_IDENTITY_V2\0".to_vec();
        encoded.extend(
            serde_json::to_vec(&serde_json::json!({
                "account": {"id":resource.account_id,"login":"fixture"},
                "client_id":identity::SERVICE_CLIENT_ID,
                "access_token":"fixture-only",
                "refresh_token":null,
                "expires_at":1,
                "refresh_expires_at":null,
            }))
            .unwrap(),
        );
        Self {
            identity: Identity::decode_private(
                &encoded,
                resource.account_id,
                identity::SERVICE_CLIENT_ID,
            )
            .unwrap(),
            exact: Receipt {
                resource,
                created: "2026-01-01T00:00:00Z".into(),
            },
            network: NativeNetwork::new().unwrap(),
            record_digest: [0; 32],
        }
    }

    pub(crate) fn is_ready(&self) -> bool {
        !self.identity.needs_sign_in()
    }
    pub(crate) fn same_scope(&self, other: &Self) -> bool {
        self.exact == other.exact && self.record_digest == other.record_digest
    }
    pub(crate) fn resource(&self) -> &Resource {
        &self.exact.resource
    }
    pub(crate) async fn observe(&self, cancel: &CancellationToken) -> io::Result<()> {
        require_ready_ordinary_identity(&self.identity)?;
        match self
            .network
            .observe(&self.identity, &self.exact.resource, cancel)
            .await
            .map_err(account_error)?
        {
            Observation::Present(receipt) if receipt == self.exact => {
                require_ready_ordinary_identity(&self.identity)
            }
            _ => Err(refused("host.ordinary_cloud_resource_or_acl_changed")),
        }
    }
}

#[cfg(feature = "host-runtime")]
fn require_ready_ordinary_identity(identity: &Identity) -> io::Result<()> {
    if identity.needs_sign_in() {
        Err(refused("host.ordinary_observer_expired_reconnect_required"))
    } else {
        Ok(())
    }
}

trait Network {
    #[cfg(feature = "host-runtime")]
    async fn host_token(
        &self,
        identity: &Identity,
        exact: &Receipt,
        cancel: &CancellationToken,
    ) -> Result<zeroize::Zeroizing<String>, AccountError>;

    async fn sign_in(
        &self,
        account: u64,
        cancel: &CancellationToken,
        prompt: impl FnOnce(DevicePrompt),
    ) -> Result<Identity, AccountError>;
    async fn confirm(
        &self,
        identity: &Identity,
        cancel: &CancellationToken,
    ) -> Result<(), AccountError>;
    async fn refresh(
        &self,
        identity: &Identity,
        cancel: &CancellationToken,
    ) -> Result<Identity, AccountError>;
    async fn recommend(
        &self,
        identity: &Identity,
        cancel: &CancellationToken,
    ) -> Result<String, AccountError>;
    fn prepare_create(
        &self,
        identity: &Identity,
        resource: &Resource,
        name: &str,
    ) -> Result<PreparedCreate, AccountError> {
        Management::prepare_create(identity, resource, name)
    }
    async fn create(
        &self,
        prepared: PreparedCreate,
        cancel: &CancellationToken,
    ) -> Result<Receipt, CreateError>;
    async fn observe(
        &self,
        identity: &Identity,
        resource: &Resource,
        cancel: &CancellationToken,
    ) -> Result<Observation, AccountError>;
}

struct NativeNetwork {
    identity: Https,
    management: Management,
}
impl NativeNetwork {
    fn new() -> io::Result<Self> {
        Ok(Self {
            identity: Https::new().map_err(account_error)?,
            management: Management::new().map_err(account_error)?,
        })
    }
}
impl Network for NativeNetwork {
    #[cfg(feature = "host-runtime")]
    async fn host_token(
        &self,
        identity: &Identity,
        exact: &Receipt,
        cancel: &CancellationToken,
    ) -> Result<zeroize::Zeroizing<String>, AccountError> {
        self.management.host_token(identity, exact, cancel).await
    }

    async fn sign_in(
        &self,
        account: u64,
        cancel: &CancellationToken,
        prompt: impl FnOnce(DevicePrompt),
    ) -> Result<Identity, AccountError> {
        identity::sign_in(
            &self.identity,
            identity::registered_client_id().ok_or(AccountError::Registration)?,
            Some(account),
            cancel,
            prompt,
        )
        .await
    }
    async fn confirm(
        &self,
        identity: &Identity,
        cancel: &CancellationToken,
    ) -> Result<(), AccountError> {
        identity.confirm_account(&self.identity, cancel).await
    }
    async fn refresh(
        &self,
        identity: &Identity,
        cancel: &CancellationToken,
    ) -> Result<Identity, AccountError> {
        identity
            .refresh(
                &self.identity,
                identity::registered_client_id().ok_or(AccountError::Registration)?,
                cancel,
            )
            .await
    }
    async fn recommend(
        &self,
        identity: &Identity,
        cancel: &CancellationToken,
    ) -> Result<String, AccountError> {
        self.management.recommend_cluster(identity, cancel).await
    }
    async fn create(
        &self,
        prepared: PreparedCreate,
        cancel: &CancellationToken,
    ) -> Result<Receipt, CreateError> {
        self.management.submit(prepared, cancel).await
    }
    async fn observe(
        &self,
        identity: &Identity,
        resource: &Resource,
        cancel: &CancellationToken,
    ) -> Result<Observation, AccountError> {
        self.management.observe(identity, resource, cancel).await
    }
}

#[cfg(feature = "host-runtime")]
async fn ready_observer_identity(
    mut identity: Identity,
    account: u64,
    network: &impl Network,
    cancel: &CancellationToken,
    persist: impl std::ops::AsyncFnOnce(SecretBytes) -> io::Result<()>,
) -> io::Result<Identity> {
    if cancel.is_cancelled() {
        return Err(refused("host.cloud_cancelled"));
    }
    if identity.needs_sign_in() {
        identity = network
            .refresh(&identity, cancel)
            .await
            .map_err(account_error)?;
        if identity.account.id != account {
            return Err(refused("host.cloud_account_changed"));
        }
        let encoded = identity.encode_private().map_err(account_error)?;
        // A provider may have rotated the old refresh token already. A failed
        // or uncertain persistence result must never publish/replay readiness.
        persist(SecretBytes::copy_from_slice(&encoded)).await?;
    }
    if cancel.is_cancelled() {
        return Err(refused("host.cloud_cancelled"));
    }
    network
        .confirm(&identity, cancel)
        .await
        .map_err(account_error)?;
    require_ready_ordinary_identity(&identity)?;
    if cancel.is_cancelled() {
        return Err(refused("host.cloud_cancelled"));
    }
    Ok(identity)
}

#[cfg(feature = "host-runtime")]
pub(crate) async fn owned_blocking<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    // Do not select cancellation/timeout against the JoinHandle: running
    // native mutations cannot be aborted, so their owner always drains them.
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| refused("host.native_account_work_failed"))?
}

#[cfg(feature = "host-runtime")]
fn ordinary_record_digest(
    store: &Store,
    expected: &Snapshot,
    owner_digest: Option<[u8; 32]>,
    cancel: &CancellationToken,
) -> io::Result<[u8; 32]> {
    use sha2::Digest;
    store.with_locked(|directory, current| {
        if cancel.is_cancelled() {
            return Err(refused("host.cloud_cancelled"));
        }
        if current != expected {
            return Err(refused("host.runtime_consent_changed"));
        }
        if let Some(owner_digest) = owner_digest {
            let owner: [u8; 32] = sha2::Sha256::digest(storage::read_private(
                directory,
                Path::new("owner-enrollment.json"),
                16 * 1024,
            )?)
            .into();
            if owner != owner_digest {
                return Err(refused("host.ordinary_policy_changed"));
            }
        }
        Ok(sha2::Sha256::digest(storage::read_private(
            directory,
            Path::new(RECORD),
            16 * 1024,
        )?)
        .into())
    })
}

impl<'a> CloudHostAdapter<'a> {
    /// Native work is owned and drained, never polled on the relay executor or
    /// abandoned on cancellation. The caller must likewise await this future.
    #[cfg(feature = "host-runtime")]
    pub(crate) async fn prepare_ordinary_observer(
        store: std::sync::Arc<Store>,
        expected: Snapshot,
        expected_digest: Option<[u8; 32]>,
        owner_digest: Option<[u8; 32]>,
        cancel: &CancellationToken,
    ) -> io::Result<PreparedOrdinaryObserver> {
        let input_store = store.clone();
        let input_expected = expected.clone();
        let input_cancel = cancel.clone();
        let (_operation, record, secrets, mut identity, exact, before) =
            owned_blocking(move || {
                let adapter = CloudHostAdapter::new(&input_store);
                let operation = adapter.operation()?;
                if input_expected.phase != Phase::Provisioned
                    || input_expected.settings.ordinary_access
                        != crate::lifecycle::OrdinaryAccess::ProviderOwner
                {
                    return Err(refused("host.ordinary_policy_not_enabled"));
                }
                let before = ordinary_record_digest(
                    &input_store,
                    &input_expected,
                    owner_digest,
                    &input_cancel,
                )?;
                if expected_digest.is_some_and(|expected| expected != before) {
                    return Err(refused("host.ordinary_policy_changed"));
                }
                let record = adapter.load()?;
                let exact = record
                    .receipt
                    .clone()
                    .ok_or_else(|| refused("host.cloud_receipt_missing"))?;
                if !record.authenticated
                    || exact.resource.create_access != CreateAccess::OwnerDefault
                    || input_expected.binding.as_ref() != Some(&binding(&record, &exact))
                {
                    return Err(refused("host.ordinary_creator_only_resource_required"));
                }
                let secrets = adapter
                    .secret_store()
                    .map_err(|_| refused("host.secure_store_unavailable"))?;
                let secret = secrets
                    .get_noninteractive(&reference(&record)?)
                    .map_err(|_| refused("host.sign_in_required"))?;
                let identity = secret
                    .with_bytes(|bytes| {
                        Identity::decode_private(
                            bytes,
                            record.account_id,
                            identity::SERVICE_CLIENT_ID,
                        )
                    })
                    .map_err(account_error)?;
                Ok((operation, record, secrets, identity, exact, before))
            })
            .await?;
        let network = NativeNetwork::new()?;
        if cancel.is_cancelled() {
            return Err(refused("host.cloud_cancelled"));
        }
        let persist_store = store.clone();
        let persist_expected = expected.clone();
        let persist_cancel = cancel.clone();
        identity = ready_observer_identity(
            identity,
            record.account_id,
            &network,
            cancel,
            async move |bytes| {
                owned_blocking(move || {
                    if ordinary_record_digest(
                        &persist_store,
                        &persist_expected,
                        owner_digest,
                        &persist_cancel,
                    )? != before
                    {
                        return Err(refused("host.ordinary_policy_changed"));
                    }
                    secrets
                        .update_noninteractive(&reference(&record)?, &bytes)
                        .map_err(|_| refused("host.secure_store_unavailable"))
                })
                .await
            },
        )
        .await?;
        let final_cancel = cancel.clone();
        let record_digest = owned_blocking(move || {
            let digest = ordinary_record_digest(&store, &expected, owner_digest, &final_cancel)?;
            if digest != before {
                return Err(refused("host.ordinary_policy_changed"));
            }
            Ok(digest)
        })
        .await?;
        Ok(PreparedOrdinaryObserver {
            identity,
            exact,
            network,
            record_digest,
        })
    }
    pub fn new(store: &'a Store) -> Self {
        Self {
            store,
            #[cfg(test)]
            fixture_user: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn fixture(store: &'a Store) -> Self {
        // Fake network fixtures must not require or authorize a native process token.
        Self {
            store,
            fixture_user: Some("fixture:ordinary-account"),
        }
    }

    fn os_user(&self) -> io::Result<String> {
        #[cfg(test)]
        if let Some(user) = self.fixture_user {
            return Ok(user.into());
        }
        os_user()
    }

    /// Open only the pinned zero-shell endpoint using its stable protected key.
    /// No account prompt, creation, owner enrollment or readiness claim occurs.
    #[cfg(feature = "host-runtime")]
    pub async fn open_relay(
        &self,
        cancel: &CancellationToken,
    ) -> io::Result<festerm_tunnel_bridge::relay::HostConnection> {
        let network = NativeNetwork::new()?;
        let secrets = self
            .secret_store()
            .map_err(|_| refused("host.secure_store_unavailable"))?;
        let (snapshot, exact, token, identity) = self
            .relay_authorization_with(cancel, &network, &*secrets)
            .await?;
        let mut connection = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(refused("host.cloud_cancelled")),
            result = tokio::time::timeout(
                std::time::Duration::from_secs(30),
                festerm_tunnel_bridge::relay::host_with_identity(
                    &exact.resource.tunnel_id,
                    &exact.resource.cluster,
                    exact.resource.port,
                    &token,
                    identity,
                )
            ) => result.map_err(|_| transient_relay("host.relay_establishment_timeout"))?
                .map_err(|error| {
                    if festerm_tunnel_bridge::relay::is_transient_failure(&error) {
                        transient_relay("host.relay_establishment_failed")
                    } else {
                        refused("host.relay_establishment_failed")
                    }
                })?,
        };
        if cancel.is_cancelled() {
            connection.close().await?;
            return Err(io::Error::other(CloudCancelled(
                "host.service_stale_or_unapproved_operation",
            )));
        }
        let current = self.store.snapshot();
        if current.as_ref().is_err() || current.as_ref().is_ok_and(|current| *current != snapshot) {
            connection.close().await?;
            current?;
            return Err(refused("host.service_stale_or_unapproved_operation"));
        }
        Ok(connection)
    }

    #[cfg(feature = "host-runtime")]
    async fn relay_authorization_with(
        &self,
        cancel: &CancellationToken,
        network: &impl Network,
        secrets: &dyn SecretStore,
    ) -> io::Result<(Snapshot, Receipt, zeroize::Zeroizing<String>, HostIdentity)> {
        let _operation = self.operation()?;
        let snapshot = self.store.snapshot()?;
        if snapshot.phase != Phase::Provisioned {
            return Err(refused("host.relay_current_provisioned_consent_required"));
        }
        let mut record = self.load()?;
        let exact = record
            .receipt
            .clone()
            .ok_or_else(|| refused("host.cloud_receipt_missing"))?;
        if snapshot.binding.as_ref() != Some(&binding(&record, &exact)) {
            return Err(refused("host.cloud_binding_changed"));
        }
        let account = self
            .load_identity(&mut record, network, secrets, cancel)
            .await?;
        let token = network
            .host_token(&account, &exact, cancel)
            .await
            .map_err(account_error)?;
        network
            .confirm(&account, cancel)
            .await
            .map_err(account_error)?;
        let identity = self.store.with_locked(|directory, current| {
            if cancel.is_cancelled() {
                return Err(io::Error::other(CloudCancelled(
                    "host.service_stale_or_unapproved_operation",
                )));
            }
            if current != &snapshot {
                return Err(refused("host.service_stale_or_unapproved_operation"));
            }
            let identity = HostIdentity::load_from_private_directory(
                directory,
                Path::new(HOST_IDENTITY_FILE),
            )?;
            if identity.host_id() != record.host_id || identity.fingerprint()? != record.fingerprint
            {
                return Err(refused("host.cloud_identity_changed"));
            }
            Ok(identity)
        })?;
        Ok((snapshot, exact, token, identity))
    }

    fn operation(&self) -> io::Result<Lease> {
        self.store.with_locked(|directory, _| {
            let file = match storage::open_private_file(directory, Path::new(LOCK), false) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    match storage::open_private_file(directory, Path::new(LOCK), true) {
                        Ok(file) => file,
                        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                            storage::open_private_file(directory, Path::new(LOCK), false)?
                        }
                        Err(error) => return Err(error),
                    }
                }
                Err(error) => return Err(error),
            };
            Lease::exclusive(file)
        })
    }

    #[cfg(all(
        target_os = "macos",
        feature = "native-services",
        feature = "host-runtime"
    ))]
    pub(crate) fn is_desktop(&self) -> io::Result<bool> {
        Ok(self.store.snapshot()?.origin == Origin::Desktop)
    }

    fn secret_store(&self) -> Result<Box<dyn SecretStore>, festerm_secret_store::SecretStoreError> {
        #[cfg(target_os = "macos")]
        if self
            .store
            .snapshot()
            .map_err(|_| festerm_secret_store::SecretStoreError::BackendFailure)?
            .origin
            == Origin::Desktop
        {
            return Ok(Box::new(crate::host_items::HostPurposeStore::open(
                festerm_secret_store::HostSecretPurpose::OAuthIdentity,
            )?));
        }
        festerm_secret_store::native_store()
    }

    /// Call only from explicit foreground account approval for the exact
    /// request_enable ticket/settings shown to this OS user. Login/display name
    /// is deliberately not an account identifier.
    pub fn foreground(
        &self,
        ticket: &Ticket,
        expected_github_subject: u64,
    ) -> io::Result<Foreground> {
        self.foreground_using(
            ticket,
            expected_github_subject,
            initial_authorization_history::preserve_then_replace,
        )
    }

    fn foreground_using(
        &self,
        ticket: &Ticket,
        expected_github_subject: u64,
        rotate_initial: impl FnOnce(&File, &Record, &Record) -> io::Result<()>,
    ) -> io::Result<Foreground> {
        let _operation = self.operation()?;
        if expected_github_subject == 0 {
            return Err(refused("host.cloud_account_required"));
        }
        self.store.with_locked(|directory, snapshot| {
            current_ticket(snapshot, ticket, true)?;
            let user = self.os_user()?;
            if let Some(mut record) = read(directory)? {
                if record.account_id != expected_github_subject {
                    return Err(refused("host.cloud_account_changed"));
                }
                if retired_original(directory, &record)?.is_some()
                    && (record.resource.is_some() || ticket.epoch() <= record.ticket.epoch())
                {
                    return Err(refused(
                        "host.cloud_protocol_retirement_requires_new_enable",
                    ));
                }
                let previous = record.clone();
                // A new foreground ticket may reuse the same disabled identity,
                // resource and protected credential, never another account.
                record.ticket = ticket.clone();
                validate(&record, snapshot, directory, || self.os_user())?;
                if snapshot.binding.is_none()
                    && previous.ticket.epoch() < ticket.epoch()
                    && initial_authorization_history::initial(&previous)
                {
                    // This is new foreground approval, not a retry of an old
                    // unknown native creation. Preserve that exact reference
                    // before publishing a distinct reservation. Reopening the
                    // new ticket still cannot reconstruct this live grant.
                    record.credential = SecretReference::generate().to_persisted_string();
                    if retired_original(directory, &record)?.is_some() {
                        return Err(refused(
                            "host.cloud_initial_authorization_history_requires_reconciliation",
                        ));
                    }
                    rotate_initial(directory, &previous, &record)?;
                    if read(directory)?.as_ref() != Some(&record) {
                        return Err(refused(
                            "host.cloud_initial_authorization_history_requires_reconciliation",
                        ));
                    }
                    return Ok(Foreground {
                        record,
                        fresh_creation: std::sync::atomic::AtomicBool::new(true),
                    });
                }
                write(directory, &record)?;
                return Ok(Foreground {
                    record,
                    fresh_creation: std::sync::atomic::AtomicBool::new(false),
                });
            }
            if snapshot.binding.is_some() {
                return Err(refused(
                    "host.cloud_receipt_missing_reconciliation_required",
                ));
            }
            let identity = HostIdentity::load_or_create_from_private_directory(
                directory,
                Path::new(HOST_IDENTITY_FILE),
            )?;
            let record = Record {
                version: 1,
                installation: snapshot.installation.clone(),
                origin: snapshot.origin,
                os_user: user,
                ticket: ticket.clone(),
                account_id: expected_github_subject,
                credential: SecretReference::generate().to_persisted_string(),
                authenticated: false,
                host_id: identity.host_id(),
                fingerprint: identity.fingerprint()?,
                resource: None,
                creation_name: None,
                submitted: false,
                receipt: None,
            };
            crate::protected_state::publish_new(directory, Path::new(RECORD), &encode(&record)?)?;
            Ok(Foreground {
                record,
                fresh_creation: std::sync::atomic::AtomicBool::new(true),
            })
        })
    }

    /// Prepare explicit foreground recovery for the exact cancelled ticket,
    /// currently displayed lifecycle epoch and selected verified account.
    pub fn foreground_recovery(
        &self,
        ticket: &Ticket,
        expected_epoch: u64,
        expected_github_subject: u64,
    ) -> io::Result<UncertainRecovery> {
        let _operation = self.operation()?;
        let record = self.load()?;
        if record.account_id != expected_github_subject || &record.ticket != ticket {
            return Err(refused("host.cloud_recovery_scope_changed"));
        }
        let snapshot = self.store.snapshot()?;
        recovery_scope(&record, &snapshot, expected_epoch)?;
        Ok(UncertainRecovery {
            record,
            epoch: expected_epoch,
        })
    }

    /// Call only after explicit foreground acknowledgement that an unbound
    /// cloud resource may still exist. Retains the submitted journal, immutable
    /// reservation and credential reference; never asserts cloud absence.
    pub fn acknowledge_uncertain_submission(
        &self,
        recovery: &UncertainRecovery,
    ) -> io::Result<Phase> {
        let _operation = self.operation()?;
        let record = self.load()?;
        if record != recovery.record {
            return Err(refused("host.cloud_recovery_scope_changed"));
        }
        recovery_scope(&record, &self.store.snapshot()?, recovery.epoch)?;
        self.store
            .release_uncertain_enable(&record.ticket, recovery.epoch)?;
        Ok(Phase::Disabled)
    }

    /// Read-only proposal for a separate owner review. Initial credential history
    /// is neither decoded nor retired; the cloud journal is captured byte-for-byte.
    pub fn review_bound_enable_discard(
        &self,
        expected: &Snapshot,
    ) -> io::Result<BoundEnableDiscardReview> {
        self.store.with_locked(|directory, current| {
            if current != expected {
                return Err(refused("host.bound_enable_discard_scope_changed"));
            }
            let cloud_bytes = storage::read_private(directory, Path::new(RECORD), 16 * 1024)?;
            self.require_bound_enable_discard(directory, current, &cloud_bytes)?;
            Ok(BoundEnableDiscardReview {
                snapshot: current.clone(),
                cloud_bytes: cloud_bytes.to_vec(),
                used: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            })
        })
    }

    /// Explicit local discard only. Never opens a credential store or provider,
    /// changes cloud facts, stops a process, or composes a new Enable.
    pub fn discard_bound_enable(
        &self,
        reviewed: &BoundEnableDiscardReview,
        cancel: &CancellationToken,
    ) -> io::Result<Snapshot> {
        if reviewed
            .used
            .swap(true, std::sync::atomic::Ordering::AcqRel)
        {
            return Err(refused("host.bound_enable_discard_review_consumed"));
        }
        if cancel.is_cancelled() {
            return Err(refused("host.cloud_cancelled"));
        }
        // Missing operation history is not permission to create a new lock.
        let _operation = self.store.with_locked(|directory, _| {
            Lease::exclusive(storage::open_private_file(
                directory,
                Path::new(LOCK),
                false,
            )?)
        })?;
        self.store
            .discard_bound_enable_if_current(&reviewed.snapshot, |directory, current| {
                if cancel.is_cancelled() {
                    return Err(refused("host.cloud_cancelled"));
                }
                let bytes = storage::read_private(directory, Path::new(RECORD), 16 * 1024)?;
                if bytes.as_slice() != reviewed.cloud_bytes.as_slice() {
                    return Err(refused("host.bound_enable_discard_scope_changed"));
                }
                self.require_bound_enable_discard(directory, current, &bytes)
            })
    }

    fn require_bound_enable_discard(
        &self,
        directory: &File,
        snapshot: &Snapshot,
        bytes: &[u8],
    ) -> io::Result<()> {
        if snapshot.origin != Origin::Desktop
            || snapshot.phase != Phase::Reconciling
            || snapshot
                .pending_ticket()
                .is_none_or(|ticket| ticket.epoch() >= snapshot.epoch)
        {
            return Err(refused("host.bound_enable_discard_unavailable"));
        }
        let record: Record =
            serde_json::from_slice(bytes).map_err(|_| refused("host.cloud_journal_invalid"))?;
        validate(&record, snapshot, directory, || self.os_user())?;
        let exact = record
            .receipt
            .as_ref()
            .ok_or_else(|| refused("host.bound_enable_discard_unavailable"))?;
        if !record.authenticated
            || !record.submitted
            || record.resource.as_ref() != Some(&exact.resource)
            || exact.resource.create_protocol != CreateProtocol::Auto
            || exact.resource.create_access != CreateAccess::OwnerDefault
            || snapshot.binding.as_ref() != Some(&binding(&record, exact))
            || snapshot.pending_ticket() != Some(&record.ticket)
            || legacy_create_intent(&record)
            || retired_original(directory, &record)?.is_some()
        {
            return Err(refused("host.bound_enable_discard_unavailable"));
        }
        crate::owned_migration::admit_enable(directory, snapshot)?;
        Ok(())
    }

    /// The prompt is short-lived foreground display only; never log it or put
    /// it in arguments, environment, portable config or a persisted UI model.
    pub async fn sign_in(
        &self,
        foreground: &Foreground,
        cancel: &CancellationToken,
        prompt: impl FnOnce(DevicePrompt),
    ) -> io::Result<()> {
        let network = NativeNetwork::new()?;
        let secrets = self
            .secret_store()
            .map_err(|_| refused("host.secure_store_unavailable"))?;
        self.sign_in_with(foreground, cancel, prompt, &network, &*secrets)
            .await
    }

    async fn sign_in_with(
        &self,
        foreground: &Foreground,
        cancel: &CancellationToken,
        prompt: impl FnOnce(DevicePrompt),
        network: &impl Network,
        secrets: &dyn SecretStore,
    ) -> io::Result<()> {
        self.sign_in_using(
            foreground,
            cancel,
            prompt,
            network,
            secrets,
            false,
            |reference, secret| secrets.create_reserved(reference, secret),
        )
        .await
    }

    #[cfg(all(
        target_os = "macos",
        feature = "native-services",
        feature = "host-runtime"
    ))]
    pub(crate) async fn sign_in_desktop(
        &self,
        foreground: &Foreground,
        cancel: &CancellationToken,
        prompt: impl FnOnce(DevicePrompt),
        stage: &crate::services::TrustedStage,
    ) -> io::Result<()> {
        if self.store.snapshot()?.origin != Origin::Desktop {
            return Err(refused("host.desktop_consent_required"));
        }
        let network = NativeNetwork::new()?;
        let secrets = self
            .secret_store()
            .map_err(|_| refused("host.secure_store_unavailable"))?;
        self.sign_in_using(
            foreground,
            cancel,
            prompt,
            &network,
            &*secrets,
            true,
            |reference, secret| {
                stage
                    .create_host_item(
                        festerm_secret_store::HostSecretPurpose::OAuthIdentity,
                        reference,
                        secret,
                    )
                    .map_err(|_| festerm_secret_store::SecretStoreError::BackendFailure)
            },
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn sign_in_using(
        &self,
        foreground: &Foreground,
        cancel: &CancellationToken,
        prompt: impl FnOnce(DevicePrompt),
        network: &impl Network,
        secrets: &dyn SecretStore,
        require_fresh: bool,
        create: impl FnOnce(
            &SecretReference,
            &SecretBytes,
        ) -> Result<(), festerm_secret_store::SecretStoreError>,
    ) -> io::Result<()> {
        let _operation = self.operation()?;
        let mut record = self.load()?;
        self.require_foreground(&record, foreground, cancel)?;
        // Existing authority must be opened/refreshed, not silently replaced.
        if record.authenticated {
            let result = self
                .load_identity(&mut record, network, secrets, cancel)
                .await;
            self.check_cancelled(&record, cancel)?;
            match result {
                Ok(_) => return self.require_foreground(&record, foreground, cancel),
                Err(error)
                    if matches!(
                        error.to_string().as_str(),
                        "host.sign_in_required" | "host.cloud_denied"
                    ) => {}
                Err(error) => return Err(error),
            }
        }
        let reference = reference(&record)?;
        let existing = match secrets.get(&reference) {
            Ok(secret) => {
                let identity = secret
                    .with_bytes(|bytes| {
                        Identity::decode_private(
                            bytes,
                            record.account_id,
                            identity::SERVICE_CLIENT_ID,
                        )
                    })
                    .map_err(account_error)?;
                if !identity.needs_sign_in() {
                    let result = network.confirm(&identity, cancel).await;
                    self.check_cancelled(&record, cancel)?;
                    match result {
                        Ok(()) => {
                            self.require_foreground(&record, foreground, cancel)?;
                            record.authenticated = true;
                            return self.save(&record);
                        }
                        Err(AccountError::Denied | AccountError::Expired) => {}
                        Err(error) => return Err(account_error(error)),
                    }
                }
                true
            }
            Err(festerm_secret_store::SecretStoreError::Missing) => false,
            Err(_) => return Err(refused("host.secure_store_unavailable")),
        };
        if require_fresh
            && !existing
            && !foreground
                .fresh_creation
                .load(std::sync::atomic::Ordering::Acquire)
        {
            return Err(refused("host.cloud_credential_requires_reconciliation"));
        }
        let result = network.sign_in(record.account_id, cancel, prompt).await;
        self.check_cancelled(&record, cancel)?;
        let identity = result.map_err(account_error)?;
        if identity.account.id != record.account_id {
            return Err(refused("host.cloud_account_changed"));
        }
        self.require_foreground(&record, foreground, cancel)?;
        let encoded = identity.encode_private().map_err(account_error)?;
        // The reference was committed before network I/O; no orphan on crash.
        // create_reserved also refuses a concurrently occupied reference.
        self.store.with_locked(|directory, snapshot| {
            current_ticket(snapshot, &record.ticket, true)?;
            let secret = SecretBytes::copy_from_slice(&encoded);
            if existing {
                secrets.update(&reference, &secret)
            } else {
                if require_fresh
                    && !foreground
                        .fresh_creation
                        .swap(false, std::sync::atomic::Ordering::AcqRel)
                {
                    return Err(refused("host.cloud_credential_requires_reconciliation"));
                }
                create(&reference, &secret)
            }
            .map_err(|_| refused("host.secure_store_unavailable"))?;
            record.authenticated = true;
            write(directory, &record)
        })
    }

    fn require_foreground(
        &self,
        record: &Record,
        foreground: &Foreground,
        cancel: &CancellationToken,
    ) -> io::Result<()> {
        self.require_scope(record, foreground)?;
        self.check_cancelled(record, cancel)?;
        self.store.with_locked(|directory, snapshot| {
            validate(record, snapshot, directory, || self.os_user())?;
            current_ticket(snapshot, &record.ticket, true)
        })
    }

    fn require_scope(&self, record: &Record, foreground: &Foreground) -> io::Result<()> {
        if record.installation != foreground.record.installation
            || record.ticket != foreground.record.ticket
            || record.account_id != foreground.record.account_id
            || record.credential != foreground.record.credential
        {
            return Err(refused("host.cloud_foreground_scope_changed"));
        }
        Ok(())
    }

    fn check_cancelled(&self, record: &Record, cancel: &CancellationToken) -> io::Result<()> {
        if cancel.is_cancelled() {
            self.store.cancel_enable(&record.ticket)?;
            return Err(refused("host.cloud_cancelled"));
        }
        Ok(())
    }

    /// Explicit foreground provisioning/retry. An authenticated exact absence
    /// may retry only the same unpinned conditional reservation and body.
    pub async fn provision(
        &self,
        foreground: &Foreground,
        cancel: &CancellationToken,
    ) -> io::Result<Phase> {
        let network = NativeNetwork::new()?;
        let secrets = self
            .secret_store()
            .map_err(|_| refused("host.secure_store_unavailable"))?;
        self.provision_with(foreground, cancel, &network, &*secrets)
            .await
    }

    async fn provision_with(
        &self,
        foreground: &Foreground,
        cancel: &CancellationToken,
        network: &impl Network,
        secrets: &dyn SecretStore,
    ) -> io::Result<Phase> {
        let _operation = self.operation()?;
        let mut record = self.load()?;
        self.require_scope(&record, foreground)?;
        self.store.with_locked(|directory, _| {
            if retired_original(directory, &record)?.is_some() {
                return Err(refused("host.cloud_protocol_retirement_requires_reconcile"));
            }
            Ok(())
        })?;
        // Never change an old (possibly uncertain) request body by applying
        // today's protocol default. Recovery/retirement needs separate proof.
        if legacy_create_intent(&record) {
            use crate::diagnostics::{Category, HostSetupDiagnostic, Recovery, Stage};
            let protocol = record
                .resource
                .as_ref()
                .is_some_and(|resource| resource.create_protocol == CreateProtocol::LegacyTcp);
            return Err(crate::diagnostics::attach(
                refused(if protocol {
                    "host.cloud_legacy_protocol_requires_reconciliation"
                } else {
                    "host.cloud_legacy_acl_requires_reconciliation"
                }),
                HostSetupDiagnostic {
                    stage: Stage::Creation,
                    http_status: None,
                    category: if protocol {
                        Category::UnsupportedProtocol
                    } else {
                        Category::UnsupportedUserAcl
                    },
                    recovery: Recovery::Reconcile,
                },
            ));
        }
        // A cancelled pending request may be observed for late cleanup, but
        // can never reach the submission branch.
        if !record.submitted {
            self.require_foreground(&record, foreground, cancel)?;
        }
        let result = self
            .load_identity(&mut record, network, secrets, cancel)
            .await;
        self.check_cancelled(&record, cancel)?;
        let identity = result?;
        if record.resource.is_none() {
            let result = network.recommend(&identity, cancel).await;
            self.check_cancelled(&record, cancel)?;
            let cluster = result.map_err(account_error)?;
            self.require_foreground(&record, foreground, cancel)?;
            let ownership_label = format!("festerm-owned-{}", uuid::Uuid::new_v4().simple());
            let resource = Resource {
                tunnel_id: format!("festerm-{}", uuid::Uuid::new_v4().simple()),
                cluster,
                account_id: record.account_id,
                labels: vec![HOST_LABEL.into(), ownership_label.clone()],
                ownership_label,
                port: HOST_PORT,
                create_protocol: CreateProtocol::Auto,
                create_access: CreateAccess::OwnerDefault,
            };
            resource.validate().map_err(account_error)?;
            record.resource = Some(resource);
            record.creation_name = Some(record.ticket.approved_settings().friendly_name.clone());
            self.save(&record)?;
        }
        let resource = record
            .resource
            .as_ref()
            .ok_or_else(|| refused("host.cloud_reservation_missing"))?
            .clone();
        let result = network.observe(&identity, &resource, cancel).await;
        self.check_cancelled(&record, cancel)?;
        let observed = result.map_err(account_error)?;
        let receipt = match observed {
            Observation::Present(receipt) => {
                // A collision before submission can never be adopted.
                if !record.submitted {
                    return Err(refused("host.cloud_resource_collision"));
                }
                receipt
            }
            Observation::Absent if record.receipt.is_some() => {
                let result = network.confirm(&identity, cancel).await;
                self.check_cancelled(&record, cancel)?;
                result.map_err(account_error)?;
                return self.missing_resource(&record);
            }
            Observation::Absent => {
                self.require_foreground(&record, foreground, cancel)?;
                let result = network.confirm(&identity, cancel).await;
                self.check_cancelled(&record, cancel)?;
                result.map_err(account_error)?;
                // Earlier journals did not pin the create description. Only
                // proven unsubmitted intent may acquire it; never guess a
                // possibly submitted request's immutable body.
                if record.creation_name.is_none() && !record.submitted {
                    record.creation_name =
                        Some(record.ticket.approved_settings().friendly_name.clone());
                    self.save(&record)?;
                }
                let prepared = network
                    .prepare_create(
                        &identity,
                        &resource,
                        record
                            .creation_name
                            .as_deref()
                            .ok_or_else(|| refused("host.cloud_reservation_missing"))?,
                    )
                    .map_err(account_error)?;
                let was_submitted = record.submitted;
                record.submitted = true;
                // Fence submission under the same lifecycle lease as revoke.
                // Do not hold it across the following network operation.
                self.store.with_locked(|directory, snapshot| {
                    current_ticket(snapshot, &record.ticket, true)?;
                    write(directory, &record)
                })?;
                let result = network.create(prepared, cancel).await;
                if matches!(
                    result,
                    Err(CreateError::NotSent(_) | CreateError::Rejected(_))
                ) {
                    // This attempt provably created nothing. Earlier uncertain
                    // attempts, if any, still retain their reservation.
                    record.submitted = was_submitted;
                    self.save(&record)?;
                }
                if cancel.is_cancelled() {
                    self.store.cancel_enable(&record.ticket)?;
                }
                match result {
                    Ok(_) => {
                        // PUT timestamp precision is not a generation contract.
                        // Read-only, bounded GET completes late receipt capture
                        // even if the initiating foreground token was cancelled.
                        let verification = CancellationToken::new();
                        let observed = network.observe(&identity, &resource, &verification).await;
                        if cancel.is_cancelled() {
                            self.store.cancel_enable(&record.ticket)?;
                        }
                        match observed.map_err(account_error)? {
                            Observation::Present(receipt) => receipt,
                            Observation::Absent => {
                                return Err(refused("host.cloud_created_resource_not_observed"));
                            }
                        }
                    }
                    Err(
                        CreateError::NotSent(error)
                        | CreateError::Rejected(error)
                        | CreateError::Uncertain(error),
                    ) => return Err(account_error(error)),
                    Err(CreateError::Conflict) => {
                        let observed = network.observe(&identity, &resource, cancel).await;
                        if cancel.is_cancelled() {
                            self.store.cancel_enable(&record.ticket)?;
                        }
                        match observed.map_err(account_error)? {
                            Observation::Present(receipt) => receipt,
                            Observation::Absent => {
                                return Err(refused("host.cloud_conditional_conflict_unresolved"));
                            }
                        }
                    }
                }
            }
        };
        pin_receipt(&mut record, receipt)?;
        // Commit late success BEFORE any cancellable post-network verification.
        // Revocation cannot erase the resource receipt or restore enable intent.
        self.save(&record)?;
        self.publish(&record)?;
        let result = network.confirm(&identity, cancel).await;
        self.check_cancelled(&record, cancel)?;
        result.map_err(account_error)?;
        Ok(self.store.snapshot()?.phase)
    }

    /// Explicitly reviewed recovery without interactive authentication or
    /// another create. Legacy retirement requires authenticated exact absence;
    /// other proven unsubmitted reservations need no credential store.
    /// Acknowledged Disabled uncertainty is retained until separate enable
    /// consent; reporting that lifecycle phase is not cloud absence.
    pub async fn reconcile(&self, cancel: &CancellationToken) -> io::Result<Phase> {
        {
            let _operation = self.operation()?;
            let record = self.load()?;
            if !record.submitted
                && !legacy_create_intent(&record)
                && !self.store.with_locked(|directory, _| {
                    Ok(retired_original(directory, &record)?.is_some())
                })?
            {
                return self.resolve_no_submission(&record);
            }
            if !legacy_create_intent(&record) && retained_unbound(&record, &self.store.snapshot()?)
            {
                return Ok(Phase::Disabled);
            }
        }
        let network = NativeNetwork::new()?;
        let secrets = self
            .secret_store()
            .map_err(|_| refused("host.secure_store_unavailable"))?;
        self.reconcile_with(cancel, &network, &*secrets).await
    }

    async fn reconcile_with(
        &self,
        cancel: &CancellationToken,
        network: &impl Network,
        secrets: &dyn SecretStore,
    ) -> io::Result<Phase> {
        let _operation = self.operation()?;
        let mut record = self.load()?;
        if self
            .store
            .with_locked(|directory, _| Ok(retired_original(directory, &record)?.is_some()))?
            || legacy_create_intent(&record)
        {
            return self
                .retire_legacy_create_intent(&mut record, cancel, network, secrets)
                .await;
        }
        if !record.submitted {
            return self.resolve_no_submission(&record);
        }
        if retained_unbound(&record, &self.store.snapshot()?) {
            return Ok(Phase::Disabled);
        }
        let identity = self
            .load_identity(&mut record, network, secrets, cancel)
            .await?;
        let resource = record
            .resource
            .as_ref()
            .ok_or_else(|| refused("host.cloud_reservation_missing"))?;
        let receipt = match network
            .observe(&identity, resource, cancel)
            .await
            .map_err(account_error)?
        {
            Observation::Present(receipt) => receipt,
            Observation::Absent if record.receipt.is_some() => {
                let result = network.confirm(&identity, cancel).await;
                self.check_cancelled(&record, cancel)?;
                result.map_err(account_error)?;
                return self.missing_resource(&record);
            }
            Observation::Absent => return Err(refused("host.cloud_creation_outcome_uncertain")),
        };
        pin_receipt(&mut record, receipt)?;
        self.save(&record)?;
        self.publish(&record)?;
        network
            .confirm(&identity, cancel)
            .await
            .map_err(account_error)?;
        Ok(self.store.snapshot()?.phase)
    }

    // Both callers hold the operation lease: no local create can still be
    // in flight when the durable journal proves submission never happened.
    /// Explicit Reconcile only: an exact authenticated absence may retire an
    /// unbound, unsubmitted legacy intent. An archive fences the old ticket even
    /// if a crash leaves the cleared journal before lifecycle release.
    async fn retire_legacy_create_intent(
        &self,
        record: &mut Record,
        cancel: &CancellationToken,
        network: &impl Network,
        secrets: &dyn SecretStore,
    ) -> io::Result<Phase> {
        let before = self.store.snapshot()?;
        retirement_scope(record, &before)?;
        let original = self.store.with_locked(|directory, current| {
            if current != &before {
                return Err(refused("host.cloud_retirement_scope_changed"));
            }
            retired_original(directory, record)
        })?;
        if let Some(original) = original.as_ref().filter(|_| record.resource.is_none()) {
            self.store.with_locked(|directory, current| {
                if cancel.is_cancelled() || current != &before {
                    return Err(refused("host.cloud_retirement_scope_changed"));
                }
                validate(original, current, directory, || self.os_user())?;
                let current_record =
                    read(directory)?.ok_or_else(|| refused("host.cloud_not_configured"))?;
                if &current_record != record
                    || retired_original(directory, &current_record)?.as_ref() != Some(original)
                {
                    return Err(refused("host.cloud_retirement_scope_changed"));
                }
                Ok(())
            })?;
            if before.phase != Phase::Disabled {
                self.store
                    .confirm_no_resources_if_current(&before, &record.ticket)?;
            }
            return Ok(Phase::Disabled);
        }
        if !legacy_create_intent(record) {
            return Err(refused("host.cloud_retirement_scope_changed"));
        }
        let identity = self.load_identity(record, network, secrets, cancel).await?;
        let resource = record
            .resource
            .as_ref()
            .ok_or_else(|| refused("host.cloud_reservation_missing"))?;
        let observed = network
            .observe(&identity, resource, cancel)
            .await
            .map_err(account_error)?;
        network
            .confirm(&identity, cancel)
            .await
            .map_err(account_error)?;
        if observed != Observation::Absent {
            return Err(refused("host.cloud_legacy_resource_still_present"));
        }
        self.store.with_locked(|directory, current| {
            if cancel.is_cancelled() || current != &before {
                return Err(refused("host.cloud_retirement_scope_changed"));
            }
            validate(record, current, directory, || self.os_user())?;
            retirement_scope(record, current)?;
            let bytes = storage::read_private(directory, Path::new(RECORD), 16 * 1024)?;
            let existing: Record = serde_json::from_slice(&bytes)
                .map_err(|_| refused("host.cloud_journal_invalid"))?;
            if &existing != record {
                return Err(refused("host.cloud_retirement_scope_changed"));
            }
            if let Some(archived) = retired_original(directory, record)? {
                if archived != *record {
                    return Err(refused("host.cloud_retirement_archive_changed"));
                }
            } else {
                crate::protected_state::publish_new(directory, &retirement_path(record), &bytes)?;
            }
            // Archive is durable first. It bars every old-ticket provision,
            // including a restart between this write and lifecycle release.
            let mut cleared = record.clone();
            cleared.resource = None;
            cleared.creation_name = None;
            write(directory, &cleared)?;
            *record = cleared;
            Ok(())
        })?;
        if before.phase != Phase::Disabled {
            self.store
                .confirm_no_resources_if_current(&before, &record.ticket)?;
        } else if self.store.snapshot()? != before {
            return Err(refused("host.cloud_retirement_scope_changed"));
        }
        Ok(Phase::Disabled)
    }

    fn resolve_no_submission(&self, record: &Record) -> io::Result<Phase> {
        let snapshot = self.store.snapshot()?;
        if snapshot.phase == Phase::Disabled
            && snapshot.binding.is_none()
            && snapshot.pending_ticket().is_none()
        {
            return Ok(Phase::Disabled);
        }
        self.store.confirm_no_resources(&record.ticket)?;
        Ok(Phase::Disabled)
    }

    fn publish(&self, record: &Record) -> io::Result<Phase> {
        let receipt = record
            .receipt
            .as_ref()
            .ok_or_else(|| refused("host.cloud_receipt_missing"))?;
        let binding = binding(record, receipt);
        let snapshot = self.store.snapshot()?;
        if snapshot.binding.as_ref() == Some(&binding) && snapshot.pending_ticket().is_none() {
            return Ok(snapshot.phase);
        }
        self.store.record_provisioned(&record.ticket, binding)
    }

    fn missing_resource(&self, record: &Record) -> io::Result<Phase> {
        let receipt = record
            .receipt
            .as_ref()
            .ok_or_else(|| refused("host.cloud_receipt_missing"))?;
        self.store
            .record_missing_resource(&record.ticket, binding(record, receipt))
    }

    pub async fn health(&self, cancel: &CancellationToken) -> io::Result<Health> {
        let network = NativeNetwork::new()?;
        let secrets = self
            .secret_store()
            .map_err(|_| refused("host.secure_store_unavailable"))?;
        self.health_with(cancel, &network, &*secrets).await
    }

    /// Read-only adoption of an acknowledged uncertain submission for removal.
    /// Never enables access, requests sign-in, creates a resource or asserts
    /// absence after an uncertain submission. Native stop remains required.
    pub async fn adopt_uncertain_for_cleanup(
        &self,
        cancel: &CancellationToken,
    ) -> io::Result<Phase> {
        let network = NativeNetwork::new()?;
        let secrets = self
            .secret_store()
            .map_err(|_| refused("host.sign_in_required"))?;
        self.adopt_uncertain_for_cleanup_with(cancel, &network, &*secrets)
            .await
    }

    async fn adopt_uncertain_for_cleanup_with(
        &self,
        cancel: &CancellationToken,
        network: &impl Network,
        secrets: &dyn SecretStore,
    ) -> io::Result<Phase> {
        let _operation = self.operation()?;
        let mut record = self.load()?;
        let snapshot = self.store.snapshot()?;
        if snapshot.phase != Phase::Disabled
            || snapshot.binding.is_some()
            || snapshot.pending_ticket().is_some()
            || snapshot.epoch <= record.ticket.epoch()
            || !record.submitted
        {
            return Err(refused("host.cloud_cleanup_adoption_unavailable"));
        }
        let identity = self
            .load_identity(&mut record, network, secrets, cancel)
            .await?;
        let resource = record
            .resource
            .as_ref()
            .ok_or_else(|| refused("host.cloud_reservation_missing"))?;
        let observed = network
            .observe(&identity, resource, cancel)
            .await
            .map_err(account_error)?;
        network
            .confirm(&identity, cancel)
            .await
            .map_err(account_error)?;
        if cancel.is_cancelled() {
            return Err(refused("host.cloud_cancelled"));
        }
        let Observation::Present(receipt) = observed else {
            return Err(refused("host.cloud_creation_outcome_uncertain"));
        };
        pin_receipt(&mut record, receipt.clone())?;
        // Retain authoritative identity before changing the lifecycle. A crash
        // or epoch race retries this same receipt, never new creation consent.
        self.save(&record)?;
        self.store
            .adopt_for_cleanup(&record.ticket, snapshot.epoch, binding(&record, &receipt))
    }

    async fn health_with(
        &self,
        cancel: &CancellationToken,
        network: &impl Network,
        secrets: &dyn SecretStore,
    ) -> io::Result<Health> {
        let _operation = self.operation()?;
        let mut record = self.load()?;
        let identity = self
            .load_identity(&mut record, network, secrets, cancel)
            .await?;
        let exact = record
            .receipt
            .as_ref()
            .ok_or_else(|| refused("host.cloud_receipt_missing"))?;
        let observation = network
            .observe(&identity, &exact.resource, cancel)
            .await
            .map_err(account_error)?;
        network
            .confirm(&identity, cancel)
            .await
            .map_err(account_error)?;
        match observation {
            Observation::Present(receipt) if &receipt == exact => {
                Ok(Health::PresentEndpointUnqualified { receipt })
            }
            Observation::Present(_) => Err(refused("host.cloud_generation_changed")),
            Observation::Absent => Ok(Health::Absent),
        }
    }

    /// Cloud cleanup is distinct from native stop. The caller must first
    /// obtain exact native stop evidence and request_cleanup in the lifecycle.
    pub async fn cleanup(&self, cancel: &CancellationToken) -> io::Result<Cleanup> {
        let network = NativeNetwork::new()?;
        let secrets = self
            .secret_store()
            .map_err(|_| refused("host.secure_store_unavailable"))?;
        self.cleanup_with(cancel, &network, &*secrets).await
    }

    /// Read local receipt context only, without credentials or network access.
    /// Callers must label it unverified and must not offer removal instructions.
    pub fn pending_cleanup_context(&self, expected: &Snapshot) -> io::Result<CleanupContext> {
        self.cleanup_context(expected, None)
    }

    fn cleanup_context(
        &self,
        expected: &Snapshot,
        original: Option<&Record>,
    ) -> io::Result<CleanupContext> {
        self.store.with_locked(|directory, current| {
            if current != expected || current.phase != Phase::CleanupPending {
                return Err(refused("host.cloud_cleanup_scope_changed"));
            }
            let record = read(directory)?.ok_or_else(|| refused("host.cloud_not_configured"))?;
            validate(&record, current, directory, || self.os_user())?;
            if original.is_some_and(|original| original != &record) {
                return Err(refused("host.cloud_cleanup_scope_changed"));
            }
            let exact = record
                .receipt
                .as_ref()
                .ok_or_else(|| refused("host.cloud_receipt_missing"))?;
            if !record.authenticated || current.binding.as_ref() != Some(&binding(&record, exact)) {
                return Err(refused("host.cloud_binding_changed"));
            }
            if exact.created.len() > 64
                || !exact
                    .created
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || b"-:TZ.+".contains(&byte))
            {
                return Err(refused("host.cloud_cleanup_context_unavailable"));
            }
            Ok(CleanupContext {
                installation: current.installation.clone(),
                epoch: current.epoch,
                account_id: record.account_id,
                cluster: exact.resource.cluster.clone(),
                tunnel_id: exact.resource.tunnel_id.clone(),
                ownership_label: exact.resource.ownership_label.clone(),
                incarnation: exact.created.clone(),
            })
        })
    }

    async fn cleanup_with(
        &self,
        cancel: &CancellationToken,
        network: &impl Network,
        secrets: &dyn SecretStore,
    ) -> io::Result<Cleanup> {
        let _operation = self.operation()?;
        let snapshot = self.store.snapshot()?;
        let (observed, context) = self
            .observe_cleanup(&snapshot, cancel, network, secrets)
            .await?;
        match observed {
            Observation::Present(_) => {
                Ok(Cleanup::GenerationConditionalDeleteUnavailable { context })
            }
            Observation::Absent => {
                self.store.confirm_removed(
                    snapshot.epoch,
                    snapshot
                        .binding
                        .as_ref()
                        .ok_or_else(|| refused("host.cloud_binding_changed"))?,
                )?;
                Ok(Cleanup::Removed)
            }
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    pub(crate) async fn with_retained_cleanup_tunnel<T>(
        &self,
        expected: &Snapshot,
        cancel: &CancellationToken,
        restore: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        let network = NativeNetwork::new()?;
        let secrets = self
            .secret_store()
            .map_err(|_| refused("host.secure_store_unavailable"))?;
        self.with_retained_cleanup_tunnel_using(expected, cancel, &network, &*secrets, restore)
            .await
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    async fn with_retained_cleanup_tunnel_using<T>(
        &self,
        expected: &Snapshot,
        cancel: &CancellationToken,
        network: &impl Network,
        secrets: &dyn SecretStore,
        restore: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        // Keep cleanup and other cloud writers out through the local commit.
        let _operation = self.operation()?;
        if expected.origin != Origin::Desktop {
            return Err(refused("host.desktop_consent_required"));
        }
        match self
            .observe_cleanup(expected, cancel, network, secrets)
            .await?
            .0
        {
            Observation::Present(_) => restore(),
            Observation::Absent => Err(refused("host.cleanup_restore_tunnel_absent")),
        }
    }

    async fn observe_cleanup(
        &self,
        expected: &Snapshot,
        cancel: &CancellationToken,
        network: &impl Network,
        secrets: &dyn SecretStore,
    ) -> io::Result<(Observation, CleanupContext)> {
        if expected.phase != Phase::CleanupPending {
            return Err(refused("host.cleanup_not_requested"));
        }
        if self.store.snapshot()? != *expected {
            return Err(refused("host.foreground_scope_changed"));
        }
        let mut record = self.load()?;
        let exact = record
            .receipt
            .clone()
            .ok_or_else(|| refused("host.cloud_receipt_missing"))?;
        if expected.binding.as_ref() != Some(&binding(&record, &exact)) {
            return Err(refused("host.cloud_binding_changed"));
        }
        let identity = self
            .load_identity(&mut record, network, secrets, cancel)
            .await?;
        let observed = network
            .observe(&identity, &exact.resource, cancel)
            .await
            .map_err(account_error)?;
        network
            .confirm(&identity, cancel)
            .await
            .map_err(account_error)?;
        if cancel.is_cancelled() {
            return Err(refused("host.cloud_cancelled"));
        }
        let context = self.cleanup_context(expected, Some(&record))?;
        if matches!(&observed, Observation::Present(receipt) if receipt != &exact) {
            return Err(refused("host.cloud_generation_changed"));
        }
        Ok((observed, context))
    }

    async fn load_identity(
        &self,
        record: &mut Record,
        network: &impl Network,
        secrets: &dyn SecretStore,
        cancel: &CancellationToken,
    ) -> io::Result<Identity> {
        if cancel.is_cancelled() {
            return Err(refused("host.cloud_cancelled"));
        }
        if !record.authenticated {
            return Err(refused("host.sign_in_required"));
        }
        let reference = reference(record)?;
        let secret = secrets
            .get(&reference)
            .map_err(|_| refused("host.sign_in_required"))?;
        let mut identity = secret
            .with_bytes(|bytes| {
                Identity::decode_private(bytes, record.account_id, identity::SERVICE_CLIENT_ID)
            })
            .map_err(account_error)?;
        if identity.needs_sign_in() {
            identity = network
                .refresh(&identity, cancel)
                .await
                .map_err(account_error)?;
            if identity.account.id != record.account_id {
                return Err(refused("host.cloud_account_changed"));
            }
            // Same reserved reference; a failed refresh/persistence never
            // authenticates absence or falls back to plaintext credentials.
            let bytes = identity.encode_private().map_err(account_error)?;
            secrets
                .update(&reference, &SecretBytes::copy_from_slice(&bytes))
                .map_err(|_| refused("host.secure_store_unavailable"))?;
        }
        network
            .confirm(&identity, cancel)
            .await
            .map_err(account_error)?;
        Ok(identity)
    }

    fn load(&self) -> io::Result<Record> {
        self.store.with_locked(|directory, snapshot| {
            let record = read(directory)?.ok_or_else(|| refused("host.cloud_not_configured"))?;
            validate(&record, snapshot, directory, || self.os_user())?;
            Ok(record)
        })
    }

    fn save(&self, record: &Record) -> io::Result<()> {
        self.store.with_locked(|directory, snapshot| {
            validate(record, snapshot, directory, || self.os_user())?;
            write(directory, record)
        })
    }
}

fn current_ticket(snapshot: &Snapshot, ticket: &Ticket, active: bool) -> io::Result<()> {
    if snapshot.pending_ticket() != Some(ticket)
        || (active
            && (snapshot.phase != Phase::EnableRequested || snapshot.epoch != ticket.epoch()))
        || &snapshot.settings != ticket.approved_settings()
    {
        return Err(refused("host.cloud_foreground_consent_expired"));
    }
    Ok(())
}

fn recovery_scope(record: &Record, snapshot: &Snapshot, epoch: u64) -> io::Result<()> {
    current_ticket(snapshot, &record.ticket, false)?;
    if snapshot.epoch != epoch
        || snapshot.phase != Phase::Reconciling
        || snapshot.epoch <= record.ticket.epoch()
        || snapshot.binding.is_some()
        || record.receipt.is_some()
        || !record.submitted
        || record.resource.is_none()
    {
        return Err(refused("host.cloud_uncertain_recovery_unavailable"));
    }
    Ok(())
}

fn retained_unbound(record: &Record, snapshot: &Snapshot) -> bool {
    record.submitted
        && record.receipt.is_none()
        && snapshot.phase == Phase::Disabled
        && snapshot.binding.is_none()
        && snapshot.pending_ticket().is_none()
}

fn binding(record: &Record, receipt: &Receipt) -> Binding {
    Binding {
        host_id: record.host_id.clone(),
        account: subject(record.account_id),
        qualified_tunnel: receipt.resource.qualified_id(),
        cloud_incarnation: receipt.created.clone(),
        host_key_fingerprint: record.fingerprint.clone(),
    }
}

fn pin_receipt(record: &mut Record, receipt: Receipt) -> io::Result<()> {
    if record.resource.as_ref() != Some(&receipt.resource)
        || receipt.created.is_empty()
        || record.receipt.as_ref().is_some_and(|old| old != &receipt)
    {
        return Err(refused("host.cloud_generation_changed"));
    }
    record.receipt = Some(receipt);
    Ok(())
}

fn validate(
    record: &Record,
    snapshot: &Snapshot,
    directory: &File,
    os_user: impl FnOnce() -> io::Result<String>,
) -> io::Result<()> {
    if record.version != 1
        || record.installation != snapshot.installation
        || record.origin != snapshot.origin
        || record.os_user != os_user()?
        || record.account_id == 0
        || record.ticket.epoch() > snapshot.epoch
        || record.submitted && record.resource.is_none()
        || record.resource.is_none() && record.creation_name.is_some()
        || record.creation_name.as_ref().is_some_and(|name| {
            name.trim().is_empty() || name.len() > 80 || name.chars().any(char::is_control)
        })
        || record.receipt.is_some() && !record.submitted
    {
        return Err(refused("host.cloud_scope_changed"));
    }
    reference(record)?;
    let identity =
        HostIdentity::load_from_private_directory(directory, Path::new(HOST_IDENTITY_FILE))?;
    if identity.host_id() != record.host_id || identity.fingerprint()? != record.fingerprint {
        return Err(refused("host.cloud_host_identity_changed"));
    }
    if let Some(resource) = &record.resource {
        resource.validate().map_err(account_error)?;
        if resource.account_id != record.account_id {
            return Err(refused("host.cloud_account_changed"));
        }
    }
    if let Some(receipt) = &record.receipt {
        if record.resource.as_ref() != Some(&receipt.resource)
            || receipt.created.is_empty()
            || snapshot
                .binding
                .as_ref()
                .is_some_and(|old| old != &binding(record, receipt))
        {
            return Err(refused("host.cloud_binding_changed"));
        }
    }
    if let Some(ticket) = snapshot.pending_ticket() {
        if ticket != &record.ticket {
            return Err(refused("host.cloud_foreground_consent_expired"));
        }
    }
    Ok(())
}

fn legacy_create_intent(record: &Record) -> bool {
    record.resource.as_ref().is_some_and(|r| {
        r.create_protocol == CreateProtocol::LegacyTcp
            || (r.create_access == CreateAccess::LegacyGithubUsers && record.receipt.is_none())
    })
}
fn retirement_path(record: &Record) -> PathBuf {
    PathBuf::from(format!(
        "host-cloud-retired-protocol-{}.json",
        record.ticket.epoch()
    ))
}
fn retired_original(directory: &File, current: &Record) -> io::Result<Option<Record>> {
    let bytes = match storage::read_private(directory, &retirement_path(current), 16 * 1024) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let original: Record = serde_json::from_slice(&bytes)
        .map_err(|_| refused("host.cloud_retirement_archive_changed"))?;
    if !legacy_create_intent(&original)
        || original.submitted
        || original.receipt.is_some()
        || !original.authenticated
        || original.creation_name.is_none()
    {
        return Err(refused("host.cloud_retirement_archive_changed"));
    }
    original
        .resource
        .as_ref()
        .unwrap()
        .validate()
        .map_err(account_error)?;
    if original.resource.as_ref().unwrap().account_id != original.account_id
        || original.creation_name.as_ref().is_some_and(|name| {
            name.trim().is_empty() || name.len() > 80 || name.chars().any(char::is_control)
        })
    {
        return Err(refused("host.cloud_retirement_archive_changed"));
    }
    if current == &original
        && storage::read_private(directory, Path::new(RECORD), 16 * 1024)?.as_slice()
            != bytes.as_slice()
    {
        return Err(refused("host.cloud_retirement_archive_changed"));
    }
    let mut cleared = original.clone();
    cleared.resource = None;
    cleared.creation_name = None;
    if current != &original && current != &cleared {
        return Err(refused("host.cloud_retirement_archive_changed"));
    }
    Ok(Some(original))
}
fn retirement_scope(record: &Record, snapshot: &Snapshot) -> io::Result<()> {
    if record.submitted
        || record.receipt.is_some()
        || snapshot.binding.is_some()
        || !record.authenticated
    {
        return Err(refused("host.cloud_retirement_unavailable"));
    }
    let current = match snapshot.phase {
        Phase::EnableRequested => {
            snapshot.epoch == record.ticket.epoch()
                && snapshot.pending_ticket() == Some(&record.ticket)
        }
        Phase::Reconciling => {
            snapshot.epoch > record.ticket.epoch()
                && snapshot.pending_ticket() == Some(&record.ticket)
        }
        Phase::Disabled => {
            snapshot.epoch >= record.ticket.epoch() && snapshot.pending_ticket().is_none()
        }
        _ => false,
    };
    if !current {
        return Err(refused("host.cloud_retirement_scope_changed"));
    }
    Ok(())
}

fn reference(record: &Record) -> io::Result<SecretReference> {
    SecretReference::parse(&record.credential)
        .map_err(|_| refused("host.cloud_credential_reference_invalid"))
}
fn read(directory: &File) -> io::Result<Option<Record>> {
    match storage::read_private(directory, Path::new(RECORD), 16 * 1024) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| refused("host.cloud_journal_invalid")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
fn encode(record: &Record) -> io::Result<Vec<u8>> {
    serde_json::to_vec(record).map_err(|_| refused("host.cloud_journal_invalid"))
}
fn write(directory: &File, record: &Record) -> io::Result<()> {
    storage::replace_private(directory, Path::new(RECORD), &encode(record)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use festerm_secret_store::{MemorySecretStore, SecretStoreError};
    use festerm_tunnel_client::{IdentityRequest, IdentityTransport, ResponseFuture};
    use std::{cell::RefCell, collections::VecDeque, sync::Mutex};

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[test]
    fn host_cloud_cancellation_is_typed_without_changing_failure_disposition() {
        let error = account_error(AccountError::Cancelled);
        assert!(is_cancelled(&error));
        assert_eq!(error.kind(), io::ErrorKind::Other);
        assert_eq!(error.to_string(), "host.cloud_cancelled");
        assert_eq!(crate::run_exit::error_exit_code(&error), 1);
        let late = io::Error::other(CloudCancelled("host.service_stale_or_unapproved_operation"));
        assert!(is_cancelled(&late));
        assert_eq!(
            late.to_string(),
            "host.service_stale_or_unapproved_operation"
        );
        assert_eq!(crate::run_exit::error_exit_code(&late), 1);
        assert!(!is_cancelled(&io::Error::other("host.cloud_cancelled")));
        for error in [
            AccountError::Network,
            AccountError::Denied,
            AccountError::AccountChanged,
            AccountError::Store,
        ] {
            let error = account_error(error);
            assert!(!is_cancelled(&error));
            assert_eq!(crate::run_exit::error_exit_code(&error), 1);
        }
    }

    struct IdentityFixture(Mutex<VecDeque<&'static str>>);
    impl IdentityTransport for IdentityFixture {
        fn request<'b>(
            &'b self,
            request: IdentityRequest<'b>,
            _: &'b CancellationToken,
        ) -> ResponseFuture<'b> {
            Box::pin(async move {
                match request {
                    IdentityRequest::Device { client_id }
                    | IdentityRequest::Poll { client_id, .. } => {
                        assert_eq!(client_id, identity::SERVICE_CLIENT_ID)
                    }
                    IdentityRequest::Account { access_token } => {
                        assert_eq!(access_token, "PRIVATE_FIXTURE_ACCESS")
                    }
                    IdentityRequest::Refresh { .. } => return Err(AccountError::Expired),
                }
                Ok(self
                    .0
                    .lock()
                    .unwrap()
                    .pop_front()
                    .unwrap()
                    .as_bytes()
                    .to_vec()
                    .into())
            })
        }
    }

    #[derive(Default)]
    struct State {
        refresh_ready: bool,
        created: Option<Receipt>,
        creates: usize,
        sign_ins: usize,
        lose_reply: bool,
        revoke_create: bool,
        cancel_create: bool,
        revoke_sign_in: bool,
        observe_error: Option<AccountError>,
        confirm_error: Option<AccountError>,
        prepare_error: Option<AccountError>,
        create_error: Option<CreateError>,
        cancel_before_send: bool,
        create_without_resource: bool,
        put_created: Option<&'static str>,
        get_created: Option<&'static str>,
        observe_error_after_create: Option<AccountError>,
        observes: usize,
        revoke_observe: bool,
        rewrite_on_observe: Option<fn(&Store)>,
        account_change_on_observe: bool,
        host_tokens: usize,
        cancel_relay_confirm: bool,
        revoke_relay_confirm: bool,
    }
    struct FixtureNetwork<'a> {
        store: &'a Store,
        state: RefCell<State>,
    }
    impl<'a> FixtureNetwork<'a> {
        fn new(store: &'a Store) -> Self {
            Self {
                store,
                state: RefCell::new(State::default()),
            }
        }
    }
    impl Network for FixtureNetwork<'_> {
        #[cfg(feature = "host-runtime")]
        async fn host_token(
            &self,
            identity: &Identity,
            exact: &Receipt,
            cancel: &CancellationToken,
        ) -> Result<zeroize::Zeroizing<String>, AccountError> {
            if cancel.is_cancelled() {
                return Err(AccountError::Cancelled);
            }
            if exact.resource.account_id != identity.account.id
                || self.state.borrow().created.as_ref() != Some(exact)
            {
                return Err(AccountError::IdentityChanged);
            }
            if self.state.borrow().revoke_observe {
                self.store.revoke().unwrap();
            }
            self.state.borrow_mut().host_tokens += 1;
            Ok(zeroize::Zeroizing::new(
                "PRIVATE_FIXTURE_SCOPED_HOST".into(),
            ))
        }

        async fn sign_in(
            &self,
            account: u64,
            cancel: &CancellationToken,
            prompt: impl FnOnce(DevicePrompt),
        ) -> Result<Identity, AccountError> {
            self.state.borrow_mut().sign_ins += 1;
            let http = IdentityFixture(Mutex::new([
                r#"{"device_code":"PRIVATE_FIXTURE_DEVICE","user_code":"ABCD-1234","verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#,
                r#"{"access_token":"PRIVATE_FIXTURE_ACCESS","token_type":"bearer","scope":""}"#,
                r#"{"id":42,"login":"fixture-display-name"}"#,
            ].into()));
            let identity = identity::sign_in(
                &http,
                identity::SERVICE_CLIENT_ID,
                Some(account),
                cancel,
                prompt,
            )
            .await?;
            if self.state.borrow().revoke_sign_in {
                self.store.revoke().unwrap();
            }
            Ok(identity)
        }
        async fn confirm(
            &self,
            identity: &Identity,
            cancel: &CancellationToken,
        ) -> Result<(), AccountError> {
            if let Some(error) = self.state.borrow().confirm_error {
                return Err(error);
            }
            let http = IdentityFixture(Mutex::new(
                [r#"{"id":42,"login":"renamed-display-only"}"#].into(),
            ));
            identity.confirm_account(&http, cancel).await?;
            if self.state.borrow().host_tokens > 0 {
                if self.state.borrow().cancel_relay_confirm {
                    cancel.cancel();
                }
                if self.state.borrow().revoke_relay_confirm {
                    self.store.revoke().unwrap();
                }
            }
            Ok(())
        }
        async fn refresh(
            &self,
            identity: &Identity,
            cancel: &CancellationToken,
        ) -> Result<Identity, AccountError> {
            if !self.state.borrow().refresh_ready {
                return Err(AccountError::Expired);
            }
            self.sign_in(identity.account.id, cancel, |_| {}).await
        }
        async fn recommend(
            &self,
            _: &Identity,
            _: &CancellationToken,
        ) -> Result<String, AccountError> {
            Ok("usw2".into())
        }
        fn prepare_create(
            &self,
            identity: &Identity,
            resource: &Resource,
            name: &str,
        ) -> Result<PreparedCreate, AccountError> {
            if let Some(error) = self.state.borrow().prepare_error {
                return Err(error);
            }
            Management::prepare_create(identity, resource, name)
        }
        async fn create(
            &self,
            prepared: PreparedCreate,
            cancel: &CancellationToken,
        ) -> Result<Receipt, CreateError> {
            let mut state = self.state.borrow_mut();
            if state.cancel_before_send {
                cancel.cancel();
                return Err(CreateError::NotSent(AccountError::Cancelled));
            }
            state.creates += 1;
            let receipt = Receipt {
                resource: prepared.resource().clone(),
                created: state.get_created.unwrap_or("2026-11-09T00:00:00Z").into(),
            };
            if let Some(error @ (CreateError::Rejected(_) | CreateError::NotSent(_))) =
                state.create_error
            {
                return Err(error);
            }
            if !state.create_without_resource {
                state.created = Some(receipt.clone());
            }
            if state.revoke_create {
                self.store.revoke().unwrap();
            }
            if state.cancel_create {
                cancel.cancel();
            }
            if state.lose_reply {
                return Err(CreateError::Uncertain(AccountError::Network));
            }
            if let Some(error) = state.create_error {
                return Err(error);
            }
            let mut receipt = receipt;
            if let Some(created) = state.put_created {
                receipt.created = created.into();
            }
            Ok(receipt)
        }
        async fn observe(
            &self,
            _: &Identity,
            _: &Resource,
            _: &CancellationToken,
        ) -> Result<Observation, AccountError> {
            let mut state = self.state.borrow_mut();
            state.observes += 1;
            if state.revoke_observe {
                self.store.revoke().unwrap();
            }
            if let Some(rewrite) = state.rewrite_on_observe {
                rewrite(self.store);
            }
            if state.account_change_on_observe {
                state.confirm_error = Some(AccountError::AccountChanged);
            }
            if let Some(error) = state.observe_error {
                return Err(error);
            }
            if let Some(error) = state
                .observe_error_after_create
                .filter(|_| state.creates > 0)
            {
                return Err(error);
            }
            Ok(state
                .created
                .clone()
                .map_or(Observation::Absent, Observation::Present))
        }
    }

    fn fixture() -> (storage::PrivateTestDirectory, Store, MemorySecretStore) {
        fixture_for_origin(Origin::Headless)
    }

    fn fixture_for_origin(
        origin: Origin,
    ) -> (storage::PrivateTestDirectory, Store, MemorySecretStore) {
        let root = storage::private_test_directory();
        let store = Store::create(
            &root.path().join("host"),
            origin,
            crate::lifecycle::Settings {
                filesystem: None,
                ordinary_access: Default::default(),
                friendly_name: "Fixture HOST".into(),
                allow_creation: false,
                allow_session_termination: false,
                startup: crate::lifecycle::Startup::Manual,
            },
        )
        .unwrap();
        (root, store, MemorySecretStore::new())
    }
    fn foreground(adapter: &CloudHostAdapter<'_>) -> Foreground {
        let settings = adapter.store.snapshot().unwrap().settings;
        let ticket = adapter.store.request_enable(&settings).unwrap();
        adapter.foreground(&ticket, 42).unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_fresh_creation_is_consumed_before_native_effect_and_never_rearmed() {
        let (_root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let original = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        let calls = std::cell::Cell::new(0);
        let create = |reference: &SecretReference, _: &SecretBytes| {
            calls.set(calls.get() + 1);
            assert!(!original
                .fresh_creation
                .load(std::sync::atomic::Ordering::Acquire));
            let directory = storage::private_directory(&_root.path().join("host"), false).unwrap();
            assert_eq!(
                read(&directory).unwrap().unwrap().credential,
                reference.to_persisted_string()
            );
            Err(festerm_secret_store::SecretStoreError::BackendFailure)
        };
        assert!(adapter
            .sign_in_using(&original, &cancel, |_| {}, &network, &secrets, true, create)
            .await
            .is_err());
        assert_eq!(calls.get(), 1);
        for approval in [
            &original,
            &adapter.foreground(&original.record.ticket, 42).unwrap(),
        ] {
            let error = adapter
                .sign_in_using(
                    approval,
                    &cancel,
                    |_| panic!(),
                    &network,
                    &secrets,
                    true,
                    |_, _| panic!("unknown/failed creation must not replay"),
                )
                .await
                .unwrap_err();
            assert_eq!(
                error.to_string(),
                "host.cloud_credential_requires_reconciliation"
            );
        }
        assert_eq!(network.state.borrow().sign_ins, 1);
        assert!(!adapter.load().unwrap().authenticated);
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_new_enable_after_unsubmitted_recovery_can_authorize_initial_desktop_credential(
    ) {
        let (_root, store, secrets) = fixture_for_origin(Origin::Desktop);
        let adapter = CloudHostAdapter::fixture(&store);
        let original = foreground(&adapter);
        let identity = adapter.load().unwrap();
        let directory = storage::private_directory(&_root.path().join("host"), false).unwrap();
        let original_bytes =
            storage::read_private(&directory, Path::new(RECORD), 16 * 1024).unwrap();
        let unknown_reference = reference(&identity).unwrap();
        secrets
            .create_reserved(
                &unknown_reference,
                &SecretBytes::copy_from_slice(b"UNKNOWN_OLD_NATIVE_ITEM_CANARY"),
            )
            .unwrap();
        assert!(!identity.authenticated && !identity.submitted && identity.resource.is_none());
        store.cancel_enable(&original.record.ticket).unwrap();
        assert_eq!(
            adapter.reconcile(&CancellationToken::new()).await.unwrap(),
            Phase::Disabled
        );
        let next = foreground(&adapter);
        assert!(next.record.ticket.epoch() > original.record.ticket.epoch());
        assert_ne!(next.record.credential, original.record.credential);
        assert_eq!(next.record.os_user, original.record.os_user);
        assert_eq!(next.record.account_id, original.record.account_id);
        let archive = storage::read_private(
            &directory,
            Path::new(initial_authorization_history::NAME),
            initial_authorization_history::MAX_BYTES,
        )
        .unwrap();
        let history: serde_json::Value = serde_json::from_slice(&archive).unwrap();
        assert!(history["records"][0].as_str().unwrap().as_bytes() == original_bytes.as_slice());
        let reopened = adapter.foreground(&next.record.ticket, 42).unwrap();
        assert!(!reopened
            .fresh_creation
            .load(std::sync::atomic::Ordering::Acquire));
        let network = FixtureNetwork::new(&store);
        let prompts = std::cell::Cell::new(0);
        let result = adapter
            .sign_in_using(
                &next,
                &CancellationToken::new(),
                |_| prompts.set(prompts.get() + 1),
                &network,
                &secrets,
                true,
                |reference, secret| secrets.create_reserved(reference, secret),
            )
            .await;
        assert!(result.is_ok(), "new reviewed Enable after no-submission recovery must permit initial authorization: {result:?}");
        assert_eq!(prompts.get(), 1);
        let after = adapter.load().unwrap();
        assert!(after.authenticated && !after.submitted && after.resource.is_none());
        assert_eq!(after.installation, identity.installation);
        assert_eq!(after.host_id, identity.host_id);
        assert_eq!(after.fingerprint, identity.fingerprint);
        assert_eq!(network.state.borrow().creates, 0);
        assert!(secrets
            .get(&unknown_reference)
            .unwrap()
            .with_bytes(|b| b == b"UNKNOWN_OLD_NATIVE_ITEM_CANARY"));
        assert!(!next
            .fresh_creation
            .load(std::sync::atomic::Ordering::Acquire));
    }

    async fn desktop_initial_recovery() -> (
        storage::PrivateTestDirectory,
        Store,
        MemorySecretStore,
        Record,
        Ticket,
    ) {
        let (root, store, secrets) = fixture_for_origin(Origin::Desktop);
        let adapter = CloudHostAdapter::fixture(&store);
        let original = foreground(&adapter);
        let old = adapter.load().unwrap();
        store.cancel_enable(&original.record.ticket).unwrap();
        assert_eq!(
            adapter.reconcile(&CancellationToken::new()).await.unwrap(),
            Phase::Disabled
        );
        let ticket = store
            .request_enable(&store.snapshot().unwrap().settings)
            .unwrap();
        (root, store, secrets, old, ticket)
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_desktop_initial_history_preserves_same_ticket_and_headless_refusal() {
        for origin in [Origin::Desktop, Origin::Headless] {
            let (root, store, secrets) = fixture_for_origin(origin);
            let adapter = CloudHostAdapter::fixture(&store);
            let old = foreground(&adapter);
            let same = adapter.foreground(&old.record.ticket, 42).unwrap();
            assert!(!same
                .fresh_creation
                .load(std::sync::atomic::Ordering::Acquire));
            assert_eq!(same.record.credential, old.record.credential);
            if origin == Origin::Headless {
                store.cancel_enable(&old.record.ticket).unwrap();
                adapter.reconcile(&CancellationToken::new()).await.unwrap();
                let next = foreground(&adapter);
                assert_eq!(next.record.credential, old.record.credential);
                assert!(!next
                    .fresh_creation
                    .load(std::sync::atomic::Ordering::Acquire));
                let network = FixtureNetwork::new(&store);
                assert!(adapter
                    .sign_in_using(
                        &next,
                        &CancellationToken::new(),
                        |_| panic!(),
                        &network,
                        &secrets,
                        true,
                        |_, _| panic!()
                    )
                    .await
                    .is_err());
                assert_eq!(network.state.borrow().sign_ins, 0);
            }
            assert!(!root
                .path()
                .join("host")
                .join(initial_authorization_history::NAME)
                .exists());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_desktop_initial_history_refuses_changed_scope_before_any_publication() {
        for change in [
            "account",
            "installation",
            "origin",
            "os_user",
            "host_id",
            "fingerprint",
            "submitted",
            "creation_name",
            "legacy",
        ] {
            let (root, store, _secrets, old, ticket) = desktop_initial_recovery().await;
            let adapter = CloudHostAdapter::fixture(&store);
            let directory = storage::private_directory(&root.path().join("host"), false).unwrap();
            let mut record = old;
            match change {
                "account" => record.account_id += 1,
                "installation" => record.installation = uuid::Uuid::new_v4().to_string(),
                "origin" => record.origin = Origin::Headless,
                "os_user" => record.os_user.push_str("-other"),
                "host_id" => record.host_id.push_str("-other"),
                "fingerprint" => record.fingerprint.push_str("-other"),
                "submitted" => record.submitted = true,
                "creation_name" => record.creation_name = Some("unexpected reservation".into()),
                "legacy" => crate::protected_state::publish_new(
                    &directory,
                    &retirement_path(&record),
                    b"malformed legacy marker",
                )
                .unwrap(),
                _ => unreachable!(),
            }
            write(&directory, &record).unwrap();
            let before = storage::read_private(&directory, Path::new(RECORD), 16 * 1024).unwrap();
            assert!(
                adapter
                    .foreground_using(&ticket, 42, |_, _, _| panic!(
                        "invalid scope must never archive or publish a fresh reference"
                    ))
                    .is_err(),
                "{change}"
            );
            assert!(
                storage::read_private(&directory, Path::new(RECORD), 16 * 1024)
                    .unwrap()
                    .as_slice()
                    == before.as_slice()
            );
            assert!(!root
                .path()
                .join("host")
                .join(initial_authorization_history::NAME)
                .exists());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_desktop_initial_history_never_grants_for_authenticated_or_bound_identity() {
        for kind in ["authenticated", "bound", "resource"] {
            let (root, store, _secrets, mut old, ticket) = desktop_initial_recovery().await;
            let adapter = CloudHostAdapter::fixture(&store);
            let directory = storage::private_directory(&root.path().join("host"), false).unwrap();
            if kind == "authenticated" {
                old.authenticated = true;
            }
            if kind == "resource" {
                let label = format!("festerm-owned-{}", uuid::Uuid::new_v4().simple());
                old.resource = Some(Resource {
                    cluster: "usw2".into(),
                    tunnel_id: format!("festerm-{}", uuid::Uuid::new_v4().simple()),
                    account_id: 42,
                    labels: vec![HOST_LABEL.into(), label.clone()],
                    ownership_label: label,
                    port: HOST_PORT,
                    create_protocol: CreateProtocol::Auto,
                    create_access: CreateAccess::OwnerDefault,
                });
            }
            let ticket = if kind == "bound" {
                let exact = Binding {
                    host_id: old.host_id.clone(),
                    account: subject(42),
                    qualified_tunnel: "usw2/fixture".into(),
                    cloud_incarnation: "fixture-incarnation".into(),
                    host_key_fingerprint: old.fingerprint.clone(),
                };
                store.record_provisioned(&ticket, exact.clone()).unwrap();
                store.revoke().unwrap();
                store
                    .confirm_stopped(store.snapshot().unwrap().epoch, &exact)
                    .unwrap();
                store
                    .request_enable(&store.snapshot().unwrap().settings)
                    .unwrap()
            } else {
                ticket
            };
            write(&directory, &old).unwrap();
            let reopened = adapter
                .foreground_using(&ticket, 42, |_, _, _| {
                    panic!("retained identity must not rotate")
                })
                .unwrap();
            assert!(!reopened
                .fresh_creation
                .load(std::sync::atomic::Ordering::Acquire));
            assert_eq!(reopened.record.credential, old.credential);
            assert!(!root
                .path()
                .join("host")
                .join(initial_authorization_history::NAME)
                .exists());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_desktop_initial_history_preserves_authenticated_reuse_without_new_prompt() {
        let (root, store, secrets) = fixture_for_origin(Origin::Desktop);
        let adapter = CloudHostAdapter::fixture(&store);
        let original = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        adapter
            .sign_in_with(
                &original,
                &CancellationToken::new(),
                |_| {},
                &network,
                &secrets,
            )
            .await
            .unwrap();
        store.cancel_enable(&original.record.ticket).unwrap();
        adapter.reconcile(&CancellationToken::new()).await.unwrap();
        let next = foreground(&adapter);
        assert_eq!(next.record.credential, original.record.credential);
        adapter
            .sign_in_using(
                &next,
                &CancellationToken::new(),
                |_| panic!("retained authentication must not prompt again"),
                &network,
                &secrets,
                true,
                |_, _| panic!("retained item must not create"),
            )
            .await
            .unwrap();
        assert_eq!(network.state.borrow().sign_ins, 1);
        assert!(!root
            .path()
            .join("host")
            .join(initial_authorization_history::NAME)
            .exists());
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_desktop_initial_history_faults_never_return_or_reconstruct_fresh_grant() {
        for fault in [
            "archive_before",
            "archive_after",
            "current_before",
            "current_false_ack",
            "current_after",
        ] {
            let (root, store, secrets, old, ticket) = desktop_initial_recovery().await;
            let adapter = CloudHostAdapter::fixture(&store);
            let directory = storage::private_directory(&root.path().join("host"), false).unwrap();
            let old_bytes =
                storage::read_private(&directory, Path::new(RECORD), 16 * 1024).unwrap();
            let result = adapter.foreground_using(&ticket, 42, |directory, previous, next| {
                initial_authorization_history::preserve_then_replace_using(
                    directory,
                    previous,
                    next,
                    |directory, bytes, existed| {
                        if fault == "archive_before" {
                            return Err(io::Error::other("injected archive error"));
                        }
                        initial_authorization_history::publish_archive(directory, bytes, existed)?;
                        if fault == "archive_after" {
                            return Err(io::Error::other("injected uncertain archive sync"));
                        }
                        Ok(())
                    },
                    |directory, next| {
                        assert!(storage::read_private(
                            directory,
                            Path::new(initial_authorization_history::NAME),
                            initial_authorization_history::MAX_BYTES
                        )
                        .is_ok());
                        if fault == "current_before" {
                            return Err(io::Error::other("injected current error"));
                        }
                        if fault == "current_false_ack" {
                            return Ok(());
                        }
                        write(directory, next)?;
                        Err(io::Error::other("injected uncertain current sync"))
                    },
                )
            });
            assert!(result.is_err(), "{fault}");
            let after = read(&directory).unwrap().unwrap();
            if fault == "current_after" {
                assert_ne!(after.credential, old.credential);
                let reopened = adapter.foreground(&ticket, 42).unwrap();
                assert!(!reopened
                    .fresh_creation
                    .load(std::sync::atomic::Ordering::Acquire));
                let network = FixtureNetwork::new(&store);
                assert!(adapter
                    .sign_in_using(
                        &reopened,
                        &CancellationToken::new(),
                        |_| panic!(),
                        &network,
                        &secrets,
                        true,
                        |_, _| panic!()
                    )
                    .await
                    .is_err());
                assert_eq!(network.state.borrow().sign_ins, 0);
            } else {
                assert!(
                    storage::read_private(&directory, Path::new(RECORD), 16 * 1024)
                        .unwrap()
                        .as_slice()
                        == old_bytes.as_slice()
                );
                if fault != "archive_before" {
                    assert!(
                        adapter.foreground(&ticket, 42).is_err(),
                        "archive-only persistence must not silently replay"
                    );
                }
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_desktop_initial_history_rejects_corruption_and_collisions_before_current_write(
    ) {
        for mode in [
            "malformed",
            "unknown_version",
            "empty",
            "oversize",
            "same_reference",
            "same_epoch",
            "invalid_settings",
            "other_scope",
        ] {
            let (root, store, _secrets, first, first_ticket) = desktop_initial_recovery().await;
            let adapter = CloudHostAdapter::fixture(&store);
            let current = adapter.foreground(&first_ticket, 42).unwrap();
            let old = current.record.clone();
            store.cancel_enable(&current.record.ticket).unwrap();
            adapter.reconcile(&CancellationToken::new()).await.unwrap();
            let ticket = store
                .request_enable(&store.snapshot().unwrap().settings)
                .unwrap();
            let directory = storage::private_directory(&root.path().join("host"), false).unwrap();
            let before = storage::read_private(&directory, Path::new(RECORD), 16 * 1024).unwrap();
            let mut record = serde_json::to_value(&first).unwrap();
            let bytes = match mode {
                "malformed" => b"{".to_vec(),
                "unknown_version" => br#"{"version":2,"records":[]}"#.to_vec(),
                "empty" => br#"{"version":1,"records":[]}"#.to_vec(),
                "oversize" => vec![b' '; initial_authorization_history::MAX_BYTES + 1],
                _ => {
                    if mode == "same_reference" {
                        record["credential"] = old.credential.clone().into();
                    }
                    if mode == "same_epoch" {
                        record["ticket"]["epoch"] = old.ticket.epoch().into();
                    }
                    if mode == "invalid_settings" {
                        record["ticket"]["approved_settings"]["friendly_name"] = "".into();
                    }
                    if mode == "other_scope" {
                        record["os_user"] = "unrelated user".into();
                    }
                    // An archive-only old reference or epoch is not authority to
                    // retry the publication, regardless of otherwise valid JSON.
                    serde_json::to_vec(&serde_json::json!({"version":1,"records":[serde_json::to_string(&record).unwrap()]})).unwrap()
                }
            };
            storage::replace_private(
                &directory,
                Path::new(initial_authorization_history::NAME),
                &bytes,
            )
            .unwrap();
            assert!(adapter.foreground(&ticket, 42).is_err(), "{mode}");
            assert!(
                storage::read_private(&directory, Path::new(RECORD), 16 * 1024)
                    .unwrap()
                    .as_slice()
                    == before.as_slice()
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_desktop_initial_history_enforces_count_and_byte_caps_without_eviction() {
        for byte_cap in [false, true] {
            let (root, store, _secrets) = fixture_for_origin(Origin::Desktop);
            let adapter = CloudHostAdapter::fixture(&store);
            let mut previous = foreground(&adapter);
            let count = if byte_cap {
                initial_authorization_history::MAX_ENTRIES - 1
            } else {
                initial_authorization_history::MAX_ENTRIES
            };
            for _ in 0..count {
                store.cancel_enable(&previous.record.ticket).unwrap();
                adapter.reconcile(&CancellationToken::new()).await.unwrap();
                previous = foreground(&adapter);
            }
            let directory = storage::private_directory(&root.path().join("host"), false).unwrap();
            if byte_cap {
                let bytes = storage::read_private(
                    &directory,
                    Path::new(initial_authorization_history::NAME),
                    initial_authorization_history::MAX_BYTES,
                )
                .unwrap();
                let mut history: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                for record in history["records"].as_array_mut().unwrap() {
                    let mut padded = record.as_str().unwrap().to_string();
                    padded.extend(std::iter::repeat_n(' ', 16 * 1024 - padded.len()));
                    *record = padded.into();
                }
                storage::replace_private(
                    &directory,
                    Path::new(initial_authorization_history::NAME),
                    &serde_json::to_vec(&history).unwrap(),
                )
                .unwrap();
            }
            store.cancel_enable(&previous.record.ticket).unwrap();
            adapter.reconcile(&CancellationToken::new()).await.unwrap();
            let ticket = store
                .request_enable(&store.snapshot().unwrap().settings)
                .unwrap();
            if byte_cap {
                let mut current = storage::read_private(&directory, Path::new(RECORD), 16 * 1024)
                    .unwrap()
                    .to_vec();
                current.resize(16 * 1024, b' ');
                storage::replace_private(&directory, Path::new(RECORD), &current).unwrap();
            }
            let before = storage::read_private(&directory, Path::new(RECORD), 16 * 1024).unwrap();
            let archive = storage::read_private(
                &directory,
                Path::new(initial_authorization_history::NAME),
                initial_authorization_history::MAX_BYTES,
            )
            .unwrap();
            assert!(adapter.foreground(&ticket, 42).is_err());
            assert!(
                storage::read_private(&directory, Path::new(RECORD), 16 * 1024)
                    .unwrap()
                    .as_slice()
                    == before.as_slice()
            );
            assert!(
                storage::read_private(
                    &directory,
                    Path::new(initial_authorization_history::NAME),
                    initial_authorization_history::MAX_BYTES
                )
                .unwrap()
                .as_slice()
                    == archive.as_slice()
            );
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_fresh_creation_publishes_final_authentication_after_selected_native_create()
    {
        let (_root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let original = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        adapter
            .sign_in_using(
                &original,
                &CancellationToken::new(),
                |_| {},
                &network,
                &secrets,
                true,
                |reference, secret| {
                    let directory =
                        storage::private_directory(&_root.path().join("host"), false).unwrap();
                    assert!(!read(&directory).unwrap().unwrap().authenticated);
                    assert!(!original
                        .fresh_creation
                        .load(std::sync::atomic::Ordering::Acquire));
                    secrets.create_reserved(reference, secret)
                },
            )
            .await
            .unwrap();
        assert!(adapter.load().unwrap().authenticated);
        assert!(secrets
            .get(&reference(&adapter.load().unwrap()).unwrap())
            .is_ok());
    }

    #[test]
    fn host_cloud_diagnostics_preserve_recovery_error_keys_and_semantic_markers() {
        use crate::diagnostics::{from_io_error, Recovery, Stage};
        use festerm_tunnel_client::diagnostics::{Category, HostFailure, Operation};
        let error = account_error(AccountError::HostRequest(HostFailure::from_http(
            Operation::Creation, 400,
            b"Adding individual users to an access control entry is currently disabled. PRIVATE_TOKEN",
        )));
        assert_eq!(error.to_string(), "host.cloud_response_refused");
        let diagnostic = from_io_error(&error).unwrap();
        assert_eq!(diagnostic.stage, Stage::Creation);
        assert_eq!(diagnostic.http_status, Some(400));
        assert_eq!(diagnostic.category, Category::UnsupportedUserAcl);
        assert_eq!(diagnostic.recovery, Recovery::UpgradeHost);
        assert!(!format!("{error:?} {diagnostic:?}").contains("PRIVATE_TOKEN"));
        let cancelled = account_error(AccountError::Cancelled);
        assert!(crate::diagnostics::contains_source_type::<CloudCancelled>(
            &cancelled
        ));
        #[cfg(feature = "host-runtime")]
        {
            let limited = account_error(AccountError::HostRequest(HostFailure::from_original(
                Operation::HostToken,
                AccountError::RateLimited,
                Some(429),
            )));
            assert!(crate::diagnostics::contains_source_type::<TransientRelay>(
                &limited
            ));
            assert_eq!(limited.to_string(), "host.cloud_rate_limited");
        }
    }

    #[test]
    fn host_cloud_fixture_account_is_instance_scoped_and_rejects_another_os_user() {
        let (_root, store, _secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        foreground(&adapter);
        let other = CloudHostAdapter {
            store: &store,
            fixture_user: Some("fixture:another-account"),
        };
        assert_eq!(
            other.load().err().unwrap().to_string(),
            "host.cloud_scope_changed"
        );
        assert!(adapter.load().is_ok());
        let native = CloudHostAdapter::new(&store);
        assert!(native.fixture_user.is_none());
        assert!(match (native.os_user(), os_user()) {
            (Ok(actual), Ok(expected)) => actual == expected,
            (Err(actual), Err(expected)) => actual.kind() == expected.kind(),
            _ => false,
        });
    }

    #[test]
    fn host_cloud_record_validation_preserves_native_account_denial() {
        let (_root, store, _secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let foreground = foreground(&adapter);
        store
            .with_locked(|directory, snapshot| {
                let error = validate(&foreground.record, snapshot, directory, || {
                    Err(io::ErrorKind::PermissionDenied.into())
                })
                .unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn host_cloud_fixture_account_never_authorizes_native_or_foreign_adapter() {
        let (_root, store, _secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let _foreground = foreground(&adapter);
        let before = store.snapshot().unwrap();
        let record = adapter.load().unwrap();
        let native = CloudHostAdapter::new(&store);
        assert!(native.fixture_user.is_none());
        assert!(native.load().is_err());
        let foreign = CloudHostAdapter {
            store: &store,
            fixture_user: Some("fixture:another-account"),
        };
        assert!(foreign.load().is_err());
        assert_eq!(store.snapshot().unwrap(), before);
        assert!(adapter.load().unwrap() == record);
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    struct ControllerBoundary<'a> {
        network: FixtureNetwork<'a>,
        secrets: MemorySecretStore,
        events: std::cell::RefCell<Vec<&'static str>>,
        fail_install: std::cell::Cell<bool>,
        fail_host_items: std::cell::Cell<bool>,
        fail_host_identity: std::cell::Cell<bool>,
        desktop_vault: Option<std::sync::Arc<crate::enrollment::tests::Vault>>,
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    impl crate::controller::SetupBoundary for ControllerBoundary<'_> {
        fn host_item_admission(
            &self,
            _: &Store,
            _: &crate::services::TrustedStage,
        ) -> io::Result<()> {
            if self.fail_host_identity.get() {
                Err(refused("host.mac_host_identity_incompatible"))
            } else if self.fail_host_items.get() {
                Err(refused("host.mac_host_access_helper_required"))
            } else {
                Ok(())
            }
        }
        fn fixture_cloud<'a>(&self, store: &'a Store) -> CloudHostAdapter<'a> {
            CloudHostAdapter::fixture(store)
        }

        async fn sign_in(
            &self,
            cloud: &CloudHostAdapter<'_>,
            foreground: &Foreground,
            cancel: &CancellationToken,
            prompt: impl FnOnce(DevicePrompt),
        ) -> io::Result<()> {
            self.events.borrow_mut().push("sign-in");
            cloud
                .sign_in_with(foreground, cancel, prompt, &self.network, &self.secrets)
                .await
        }

        async fn provision(
            &self,
            cloud: &CloudHostAdapter<'_>,
            foreground: &Foreground,
            cancel: &CancellationToken,
        ) -> io::Result<()> {
            self.events.borrow_mut().push("provision");
            cloud
                .provision_with(foreground, cancel, &self.network, &self.secrets)
                .await
                .map(|_| ())
        }

        async fn health(
            &self,
            cloud: &CloudHostAdapter<'_>,
            cancel: &CancellationToken,
        ) -> io::Result<Health> {
            self.events.borrow_mut().push("health");
            cloud
                .health_with(cancel, &self.network, &self.secrets)
                .await
        }

        fn owners<'a>(
            &self,
            store: &'a Store,
        ) -> io::Result<crate::enrollment::OwnerEnrollment<'a>> {
            self.events.borrow_mut().push("owners");
            if let Some(vault) = &self.desktop_vault {
                return Ok(crate::enrollment::tests::fixture_owners(
                    store,
                    vault.clone(),
                ));
            }
            store.owner_enrollment_with_storage(
                crate::enrollment::OwnerStorage::HeadlessProtectedFile,
            )
        }

        fn install(
            &self,
            store: &Store,
            _state: &Path,
            stage: &crate::services::TrustedStage,
            epoch: u64,
        ) -> io::Result<crate::services::Observation> {
            stage.sessiond_path()?;
            let snapshot = store.snapshot()?;
            assert_eq!(snapshot.phase, Phase::Provisioned);
            assert_eq!(snapshot.epoch, epoch);
            let owners = match &self.desktop_vault {
                Some(vault) => crate::enrollment::tests::fixture_owners(store, vault.clone()),
                None => store.owner_enrollment_with_storage(
                    crate::enrollment::OwnerStorage::HeadlessProtectedFile,
                )?,
            };
            let policy = owners.snapshot()?;
            assert_eq!(
                policy.binding.host.host.as_str(),
                snapshot.binding.as_ref().unwrap().host_id
            );
            self.events.borrow_mut().push("install");
            if self.fail_install.get() {
                return Err(refused("host.fixture_install_failed"));
            }
            Ok(crate::services::Observation {
                process: crate::services::ProcessState::Stopped,
                installation: snapshot.installation,
                origin: snapshot.origin,
                epoch,
            })
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    fn controller_boundary(store: &Store, secrets: MemorySecretStore) -> ControllerBoundary<'_> {
        ControllerBoundary {
            network: FixtureNetwork::new(store),
            secrets,
            events: Default::default(),
            fail_install: Default::default(),
            fail_host_items: Default::default(),
            fail_host_identity: Default::default(),
            desktop_vault: None,
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    fn owner_consent(key: [u8; 32]) -> crate::controller::OwnerConsent {
        crate::controller::OwnerConsent {
            owner_public_key: key,
            confirmed_owner_fingerprint: crate::enrollment::owner_key_fingerprint(&key).unwrap(),
            permissions: festerm_host_protocol::Capabilities {
                inventory: true,
                attach: true,
                detach: true,
                ensure: true,
                create: true,
                temporary: true,
                ..Default::default()
            },
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_owner_setup_missing_mac_helper_capability_refuses_before_ticket_or_sign_in() {
        let (root, store, secrets) = fixture();
        let before = store.snapshot().unwrap();
        let boundary = controller_boundary(&store, secrets);
        boundary.fail_host_items.set(true);
        let stage = crate::services::fixture_stage(&root.path().join("stage"));
        let error = crate::controller::setup_with(
            crate::controller::SetupRequest {
                store: &store,
                state: &root.path().join("host"),
                stage: &stage,
                account: 42,
                cancel: &CancellationToken::new(),
            },
            |_| panic!("no device sign-in"),
            &boundary,
        )
        .await
        .err()
        .unwrap();
        assert_eq!(error.to_string(), "host.mac_host_access_helper_required");
        assert_eq!(store.snapshot().unwrap(), before);
        assert!(!root.path().join("host").join(RECORD).exists());
        assert!(boundary.events.borrow().is_empty());
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_owner_setup_incompatible_mac_identity_refuses_before_ticket_or_sign_in() {
        let (root, store, secrets) = fixture();
        let before = store.snapshot().unwrap();
        let boundary = controller_boundary(&store, secrets);
        boundary.fail_host_identity.set(true);
        let stage = crate::services::fixture_stage(&root.path().join("stage"));
        let error = crate::controller::setup_with(
            crate::controller::SetupRequest {
                store: &store,
                state: &root.path().join("host"),
                stage: &stage,
                account: 42,
                cancel: &CancellationToken::new(),
            },
            |_| panic!("no device sign-in"),
            &boundary,
        )
        .await
        .err()
        .unwrap();
        assert_eq!(error.to_string(), "host.mac_host_identity_incompatible");
        assert_eq!(store.snapshot().unwrap(), before);
        assert!(!root.path().join("host").join(RECORD).exists());
        assert!(boundary.events.borrow().is_empty());
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_owner_setup_foreground_failure_logs_exact_boundary_without_runtime() {
        for broken_log in [false, true] {
            let (root, store, secrets) = fixture();
            if broken_log {
                std::fs::create_dir(root.path().join("host/worker.log")).unwrap();
            }
            let boundary = controller_boundary(&store, secrets);
            boundary.fail_install.set(true);
            let stage = crate::services::fixture_stage(&root.path().join("stage"));
            let error = crate::controller::setup_with(
                crate::controller::SetupRequest {
                    store: &store,
                    state: &root.path().join("host"),
                    stage: &stage,
                    account: 42,
                    cancel: &CancellationToken::new(),
                },
                |_| {},
                &boundary,
            )
            .await
            .err()
            .unwrap();
            assert_eq!(error.to_string(), "host.fixture_install_failed");
            assert_eq!(store.snapshot().unwrap().phase, Phase::Provisioned);
            assert!(!root.path().join("host/host-runtime.json").exists());
            if broken_log {
                continue;
            }
            let log = std::fs::read_to_string(root.path().join("host/worker.log")).unwrap();
            for entry in [
                "stage=store_open outcome=ok category=none",
                "stage=initialization outcome=ok category=none",
                "stage=native_registration outcome=error category=unclassified",
            ] {
                assert!(log.contains(entry), "{entry}");
            }
            assert!(!log.contains("host.fixture_install_failed"));
            assert!(!log.contains("github:42"));
            assert!(!log.contains("run="));
            assert!(!root.path().join("host/host-runtime.json").exists());
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_controller_setup_orders_real_identity_account_policy_and_registration_without_shells(
    ) {
        let (root, store, secrets) = fixture();
        let boundary = controller_boundary(&store, secrets);
        let stage = crate::services::fixture_stage(&root.path().join("stage"));
        let cancel = CancellationToken::new();
        let result = crate::controller::setup_with(
            crate::controller::SetupRequest {
                store: &store,
                state: &root.path().join("host"),
                stage: &stage,
                account: 42,
                cancel: &cancel,
            },
            |_| boundary.events.borrow_mut().push("prompt"),
            &boundary,
        )
        .await
        .unwrap();
        assert_eq!(
            &*boundary.events.borrow(),
            &["sign-in", "prompt", "provision", "owners", "install"]
        );
        let initial = result.owner_approval_prerequisite;
        assert!(initial.keys.is_empty());
        assert!(!initial.remote_access);
        assert_eq!(initial.binding.account, "github:42");
        assert_eq!(
            result.native_registration.process,
            crate::services::ProcessState::Stopped
        );
        assert!(!root.path().join("host/daemon").exists());
        let identity =
            HostIdentity::load(&root.path().join("host").join(HOST_IDENTITY_FILE)).unwrap();
        assert_eq!(initial.binding.host.host.as_str(), identity.host_id());
        assert_eq!(
            initial.binding.host.host_key_fingerprint,
            identity.fingerprint().unwrap()
        );
        let key = festerm_tunnel_bridge::owner_auth::OwnerSigningKey::generate()
            .unwrap()
            .public_key();
        let approved =
            crate::controller::approve_owner_with(&store, owner_consent(key), &boundary).unwrap();
        assert!(approved.remote_access && approved.capabilities.temporary);
        assert!(!approved.capabilities.creation_allowed);
        assert_eq!(approved.binding, initial.binding);
        assert_eq!(approved.keys.len(), 1);
        let repeated =
            crate::controller::approve_owner_with(&store, owner_consent(key), &boundary).unwrap();
        assert_eq!(repeated.keys, approved.keys);
        assert_eq!(repeated.binding, approved.binding);
        boundary.events.borrow_mut().clear();
        let resumed = crate::controller::setup_with(
            crate::controller::SetupRequest {
                store: &store,
                state: &root.path().join("host"),
                stage: &stage,
                account: 42,
                cancel: &cancel,
            },
            |_| panic!("no repeated sign-in"),
            &boundary,
        )
        .await
        .unwrap();
        assert_eq!(&*boundary.events.borrow(), &["health", "owners", "install"]);
        assert_eq!(
            resumed.owner_approval_prerequisite.binding,
            approved.binding
        );
        assert_eq!(resumed.owner_approval_prerequisite.keys.len(), 1);
        assert_eq!(boundary.network.state.borrow().creates, 1);
        assert_eq!(boundary.network.state.borrow().sign_ins, 1);
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_desktop_scoped_setup_reserves_original_ticket_and_refuses_stale_consent() {
        for stale in [false, true] {
            let root = storage::private_test_directory();
            let store = Store::create(
                &root.path().join("host"),
                Origin::Desktop,
                crate::lifecycle::Settings {
                    filesystem: None,
                    ordinary_access: Default::default(),
                    friendly_name: "Desktop fixture".into(),
                    allow_creation: false,
                    allow_session_termination: false,
                    startup: crate::lifecycle::Startup::Manual,
                },
            )
            .unwrap();
            let (_vault_root, _vault_store, vault) =
                crate::enrollment::tests::setup_origin(Origin::Desktop);
            let mut boundary = controller_boundary(&store, MemorySecretStore::new());
            boundary.desktop_vault = Some(vault);
            let stage = crate::services::fixture_stage(&root.path().join("stage"));
            let consent = crate::controller::SetupConsent {
                expected: store.snapshot().unwrap(),
                settings: crate::lifecycle::Settings {
                    filesystem: None,
                    ordinary_access: Default::default(),
                    friendly_name: "Reviewed desktop setup".into(),
                    allow_creation: false,
                    allow_session_termination: false,
                    startup: crate::lifecycle::Startup::Manual,
                },
                account: 42,
            };
            if stale {
                store.revoke().unwrap();
            }
            let mut reserved = None;
            let result = crate::controller::setup_scoped_with(
                crate::controller::SetupRequest {
                    store: &store,
                    state: &root.path().join("host"),
                    stage: &stage,
                    account: 42,
                    cancel: &CancellationToken::new(),
                },
                |_| {},
                &boundary,
                Some(&consent),
                |ticket| reserved = Some(ticket.clone()),
            )
            .await;
            if stale {
                assert!(result.is_err());
                assert!(reserved.is_none());
                assert!(boundary.events.borrow().is_empty());
                assert_eq!(boundary.network.state.borrow().creates, 0);
                assert!(!root.path().join("host").join(HOST_IDENTITY_FILE).exists());
            } else {
                let result = result.unwrap();
                assert_eq!(store.snapshot().unwrap().settings, consent.settings);
                assert_eq!(result.native_registration.epoch, reserved.unwrap().epoch());
                assert!(result.owner_approval_prerequisite.keys.is_empty());
                assert!(!result.owner_approval_prerequisite.remote_access);
                assert!(!root.path().join("host/daemon").exists());
            }
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test]
    async fn host_controller_headless_setup_cannot_reenable_hidden_file_consent() {
        let (root, store, secrets) = fixture();
        let mut settings = store.snapshot().unwrap().settings;
        settings.ordinary_access = crate::lifecycle::OrdinaryAccess::ProviderOwner;
        settings.filesystem = Some(festerm_tunnel_bridge::file_protocol::Policy {
            start_in: None,
            locations: None,
            delete: false,
            root: root.path().to_path_buf(),
            write: false,
        });
        store.configure(settings).unwrap();
        let before = store.snapshot().unwrap();
        let boundary = controller_boundary(&store, secrets);
        let stage = crate::services::fixture_stage(&root.path().join("stage"));
        let error = crate::controller::setup_with(
            crate::controller::SetupRequest {
                store: &store,
                state: &root.path().join("host"),
                stage: &stage,
                account: 42,
                cancel: &CancellationToken::new(),
            },
            |_| panic!("no hidden-policy sign-in"),
            &boundary,
        )
        .await
        .err()
        .unwrap();
        assert_eq!(error.to_string(), "host.file_access_review_required");
        assert_eq!(store.snapshot().unwrap(), before);
        assert!(boundary.events.borrow().is_empty());
        assert_eq!(boundary.network.state.borrow().creates, 0);
        assert!(!root.path().join("host").join(HOST_IDENTITY_FILE).exists());
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_controller_owner_approval_fences_fingerprint_phase_creation_and_runtime_issuer() {
        let (root, store, secrets) = fixture();
        let boundary = controller_boundary(&store, secrets);
        let key = festerm_tunnel_bridge::owner_auth::OwnerSigningKey::generate()
            .unwrap()
            .public_key();
        assert!(
            crate::controller::approve_owner_with(&store, owner_consent(key), &boundary).is_err()
        );
        assert!(boundary.events.borrow().is_empty());
        let stage = crate::services::fixture_stage(&root.path().join("stage"));
        crate::controller::setup_with(
            crate::controller::SetupRequest {
                store: &store,
                state: &root.path().join("host"),
                stage: &stage,
                account: 42,
                cancel: &CancellationToken::new(),
            },
            |_| {},
            &boundary,
        )
        .await
        .unwrap();
        let owners = store
            .owner_enrollment_with_storage(crate::enrollment::OwnerStorage::HeadlessProtectedFile)
            .unwrap();
        let initial = owners.snapshot().unwrap();
        boundary.events.borrow_mut().clear();
        for refusal in ["fingerprint", "creation", "issuer"] {
            let mut consent = owner_consent(key);
            match refusal {
                "fingerprint" => {
                    consent.confirmed_owner_fingerprint = "wrong-reviewed-fingerprint".into()
                }
                "creation" => consent.permissions.creation_allowed = true,
                "issuer" => {
                    consent.permissions.issuance_epoch =
                        Some(festerm_host_protocol::Epoch::new(1).unwrap())
                }
                _ => unreachable!(),
            }
            assert!(
                crate::controller::approve_owner_with(&store, consent, &boundary).is_err(),
                "{refusal}"
            );
            assert_eq!(owners.snapshot().unwrap(), initial);
            assert!(boundary.events.borrow().is_empty());
        }
        let state = store.snapshot().unwrap();
        assert_eq!(state.phase, Phase::Provisioned);
        let wrong_account = crate::controller::setup_with(
            crate::controller::SetupRequest {
                store: &store,
                state: &root.path().join("host"),
                stage: &stage,
                account: 43,
                cancel: &CancellationToken::new(),
            },
            |_| panic!("no account switch"),
            &boundary,
        )
        .await;
        assert!(wrong_account.is_err());
        assert!(boundary.events.borrow().is_empty());
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_controller_setup_late_revocation_retains_receipt_without_owner_or_install() {
        for after in ["sign-in", "provision"] {
            let (root, store, secrets) = fixture();
            let boundary = controller_boundary(&store, secrets);
            if after == "sign-in" {
                boundary.network.state.borrow_mut().revoke_sign_in = true;
            } else {
                boundary.network.state.borrow_mut().revoke_create = true;
            }
            let stage = crate::services::fixture_stage(&root.path().join("stage"));
            assert!(crate::controller::setup_with(
                crate::controller::SetupRequest {
                    store: &store,
                    state: &root.path().join("host"),
                    stage: &stage,
                    account: 42,
                    cancel: &CancellationToken::new()
                },
                |_| {},
                &boundary,
            )
            .await
            .is_err());
            assert!(!boundary.events.borrow().contains(&"owners"));
            assert!(!boundary.events.borrow().contains(&"install"));
            assert!(!root.path().join("host/owner-enrollment.json").exists());
            assert!(!root.path().join("host/daemon").exists());
            if after == "provision" {
                assert_eq!(store.snapshot().unwrap().phase, Phase::StopRequested);
                assert!(CloudHostAdapter::fixture(&store)
                    .load()
                    .unwrap()
                    .receipt
                    .is_some());
            } else {
                assert_eq!(store.snapshot().unwrap().phase, Phase::Reconciling);
                assert_eq!(boundary.network.state.borrow().creates, 0);
            }
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_controller_setup_retries_failed_install_without_duplicate_cloud_or_owner_identity(
    ) {
        let (root, store, secrets) = fixture();
        let boundary = controller_boundary(&store, secrets);
        boundary.fail_install.set(true);
        let stage = crate::services::fixture_stage(&root.path().join("stage"));
        assert!(crate::controller::setup_with(
            crate::controller::SetupRequest {
                store: &store,
                state: &root.path().join("host"),
                stage: &stage,
                account: 42,
                cancel: &CancellationToken::new()
            },
            |_| {},
            &boundary,
        )
        .await
        .is_err());
        let owners = store
            .owner_enrollment_with_storage(crate::enrollment::OwnerStorage::HeadlessProtectedFile)
            .unwrap();
        let initial = owners.snapshot().unwrap();
        assert!(initial.keys.is_empty() && !initial.remote_access);
        boundary.fail_install.set(false);
        boundary.events.borrow_mut().clear();
        let retried = crate::controller::setup_with(
            crate::controller::SetupRequest {
                store: &store,
                state: &root.path().join("host"),
                stage: &stage,
                account: 42,
                cancel: &CancellationToken::new(),
            },
            |_| panic!("no repeated sign-in"),
            &boundary,
        )
        .await
        .unwrap();
        assert_eq!(retried.owner_approval_prerequisite, initial);
        assert_eq!(&*boundary.events.borrow(), &["health", "owners", "install"]);
        assert_eq!(boundary.network.state.borrow().creates, 1);
        assert_eq!(boundary.network.state.borrow().sign_ins, 1);
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_controller_creation_requires_configuration_and_independent_owner_consent() {
        let (root, store, secrets) = fixture();
        let mut settings = store.snapshot().unwrap().settings;
        settings.allow_creation = true;
        store.configure(settings).unwrap();
        let boundary = controller_boundary(&store, secrets);
        let stage = crate::services::fixture_stage(&root.path().join("stage"));
        crate::controller::setup_with(
            crate::controller::SetupRequest {
                store: &store,
                state: &root.path().join("host"),
                stage: &stage,
                account: 42,
                cancel: &CancellationToken::new(),
            },
            |_| {},
            &boundary,
        )
        .await
        .unwrap();
        let key = festerm_tunnel_bridge::owner_auth::OwnerSigningKey::generate()
            .unwrap()
            .public_key();
        let denied =
            crate::controller::approve_owner_with(&store, owner_consent(key), &boundary).unwrap();
        assert!(denied.capabilities.temporary);
        assert!(!denied.capabilities.creation_allowed);
        let mut explicit = owner_consent(key);
        explicit.permissions.creation_allowed = true;
        explicit.permissions.temporary = false;
        let approved = crate::controller::approve_owner_with(&store, explicit, &boundary).unwrap();
        assert!(approved.capabilities.creation_allowed);
        assert!(!approved.capabilities.temporary);
        assert_eq!(approved.keys.len(), 1);
        assert_eq!(approved.binding, denied.binding);
        assert!(!root.path().join("host/daemon").exists());
        store.revoke().unwrap();
        assert!(
            crate::controller::approve_owner_with(&store, owner_consent(key), &boundary).is_err()
        );
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_controller_cancelled_or_missing_account_consent_has_no_identity_or_account_effect(
    ) {
        let (root, store, secrets) = fixture();
        let boundary = controller_boundary(&store, secrets);
        let stage = crate::services::fixture_stage(&root.path().join("stage"));
        for account in [0, 42] {
            let cancel = CancellationToken::new();
            if account == 42 {
                cancel.cancel();
            }
            assert!(crate::controller::setup_with(
                crate::controller::SetupRequest {
                    store: &store,
                    state: &root.path().join("host"),
                    stage: &stage,
                    account,
                    cancel: &cancel
                },
                |_| panic!("no prompt without consent"),
                &boundary,
            )
            .await
            .is_err());
            assert!(boundary.events.borrow().is_empty());
            assert_eq!(store.snapshot().unwrap().phase, Phase::Disabled);
            assert!(store.snapshot().unwrap().pending_ticket().is_none());
            assert!(!root.path().join("host").join(HOST_IDENTITY_FILE).exists());
        }
    }

    #[cfg(feature = "host-runtime")]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_foreground_initializes_real_identity_once_for_provision_and_run() {
        let (root, store, secrets) = fixture();
        let path = root.path().join("host").join(HOST_IDENTITY_FILE);
        assert!(!path.exists());
        let adapter = CloudHostAdapter::fixture(&store);
        let approved = foreground(&adapter);
        let created = HostIdentity::load(&path).unwrap();
        let host_id = created.host_id();
        let fingerprint = created.fingerprint().unwrap();
        assert_eq!(approved.record.host_id, host_id);
        assert_eq!(approved.record.fingerprint, fingerprint);
        let repeated = adapter.foreground(&approved.record.ticket, 42).unwrap();
        assert_eq!(repeated.record.host_id, host_id);
        assert_eq!(repeated.record.fingerprint, fingerprint);

        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&approved, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        adapter
            .provision_with(&approved, &cancel, &network, &secrets)
            .await
            .unwrap();
        let (_, receipt, _token, existing) = adapter
            .relay_authorization_with(&cancel, &network, &secrets)
            .await
            .unwrap();
        assert_eq!(existing.host_id(), host_id);
        assert_eq!(existing.fingerprint().unwrap(), fingerprint);
        assert_eq!(receipt.resource.account_id, 42);
        assert_eq!(HostIdentity::load(&path).unwrap().host_id(), host_id);

        std::fs::remove_file(&path).unwrap();
        assert!(adapter
            .relay_authorization_with(&cancel, &network, &secrets)
            .await
            .is_err());
        assert!(adapter.foreground(&approved.record.ticket, 42).is_err());
        assert!(!path.exists());
        assert_eq!(network.state.borrow().creates, 1);
        assert_eq!(network.state.borrow().sign_ins, 1);

        let (other_root, other_store, _other_secrets) = fixture();
        let other_adapter = CloudHostAdapter::fixture(&other_store);
        let other = foreground(&other_adapter);
        let missing = other_root.path().join("host").join(HOST_IDENTITY_FILE);
        std::fs::remove_file(&missing).unwrap();
        assert!(other_adapter.foreground(&other.record.ticket, 42).is_err());
        assert!(!missing.exists());
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_relay_final_confirm_cancellation_is_owned_not_stale_consent() {
        for cancel_confirm in [true, false] {
            let (root, store, secrets) = fixture();
            let adapter = CloudHostAdapter::fixture(&store);
            let approval = foreground(&adapter);
            let network = FixtureNetwork::new(&store);
            let cancel = CancellationToken::new();
            adapter
                .sign_in_with(&approval, &cancel, |_| {}, &network, &secrets)
                .await
                .unwrap();
            adapter
                .provision_with(&approval, &cancel, &network, &secrets)
                .await
                .unwrap();
            let snapshot = store.snapshot().unwrap();
            let cloud = store
                .with_locked(|directory, _| {
                    storage::read_private(directory, Path::new(RECORD), 16384)
                })
                .unwrap();
            let identity_path = root.path().join("host").join(HOST_IDENTITY_FILE);
            let identity_bytes = std::fs::read(&identity_path).unwrap();
            network.state.borrow_mut().cancel_relay_confirm = cancel_confirm;
            network.state.borrow_mut().revoke_relay_confirm = !cancel_confirm;
            let error = match adapter
                .relay_authorization_with(&cancel, &network, &secrets)
                .await
            {
                Ok(_) => panic!("late cancellation or revocation must refuse relay authorization"),
                Err(error) => error,
            };
            assert_eq!(
                error.to_string(),
                "host.service_stale_or_unapproved_operation"
            );
            assert_eq!(is_cancelled(&error), cancel_confirm);
            assert_eq!(crate::run_exit::error_exit_code(&error), 1);
            assert_eq!(cancel.is_cancelled(), cancel_confirm);
            let state = network.state.borrow();
            assert_eq!(state.host_tokens, 1);
            assert_eq!(state.sign_ins, 1);
            assert_eq!(state.creates, 1);
            drop(state);
            if cancel_confirm {
                assert_eq!(store.snapshot().unwrap(), snapshot);
            } else {
                assert_eq!(store.snapshot().unwrap().phase, Phase::StopRequested);
            }
            assert_eq!(std::fs::read(&identity_path).unwrap(), identity_bytes);
            assert_eq!(
                store
                    .with_locked(|directory, _| storage::read_private(
                        directory,
                        Path::new(RECORD),
                        16384
                    ))
                    .unwrap(),
                cloud
            );
        }
    }

    #[cfg(feature = "host-runtime")]
    #[test]
    fn ordinary_renewal_digest_refuses_changed_snapshot_and_cancelled_scope() {
        let (_root, store, _secrets) = fixture();
        let expected = store.snapshot().unwrap();
        let cancel = CancellationToken::new();
        store
            .with_locked(|directory, _| {
                storage::replace_private(directory, Path::new(RECORD), b"first protected bytes")
            })
            .unwrap();
        let original = ordinary_record_digest(&store, &expected, None, &cancel).unwrap();
        store
            .with_locked(|directory, _| {
                storage::replace_private(
                    directory,
                    Path::new("owner-enrollment.json"),
                    b"original owner bytes",
                )
            })
            .unwrap();
        let owner = {
            use sha2::Digest;
            sha2::Sha256::digest(b"original owner bytes").into()
        };
        assert_eq!(
            ordinary_record_digest(&store, &expected, Some(owner), &cancel).unwrap(),
            original
        );
        store
            .with_locked(|directory, _| {
                storage::replace_private(
                    directory,
                    Path::new("owner-enrollment.json"),
                    b"changed owner bytes",
                )
            })
            .unwrap();
        assert!(ordinary_record_digest(&store, &expected, Some(owner), &cancel).is_err());
        let mut changed = expected.clone();
        changed.epoch += 1;
        assert!(ordinary_record_digest(&store, &changed, None, &cancel).is_err());
        store
            .with_locked(|directory, _| {
                storage::replace_private(directory, Path::new(RECORD), b"other protected bytes")
            })
            .unwrap();
        assert_ne!(
            ordinary_record_digest(&store, &expected, None, &cancel).unwrap(),
            original
        );
        cancel.cancel();
        assert!(is_cancelled_for_test(
            &ordinary_record_digest(&store, &expected, None, &cancel).unwrap_err()
        ));
    }

    #[cfg(feature = "host-runtime")]
    fn is_cancelled_for_test(error: &io::Error) -> bool {
        crate::diagnostics::contains_source_type::<CloudCancelled>(error)
    }

    #[cfg(feature = "host-runtime")]
    #[tokio::test(start_paused = true)]
    async fn ordinary_observer_refresh_persists_before_ready_and_failed_write_or_cancel_refuses() {
        for failure in [0, 1, 2] {
            let (_root, store, secrets) = fixture();
            let network = FixtureNetwork::new(&store);
            network.state.borrow_mut().refresh_ready = true;
            let cancel = CancellationToken::new();
            let fresh = network.sign_in(42, &cancel, |_| {}).await.unwrap();
            let encoded = fresh.encode_private().unwrap();
            let prefix = b"FESTERM_GITHUB_IDENTITY_V2\0";
            let mut value: serde_json::Value =
                serde_json::from_slice(encoded.strip_prefix(prefix).unwrap()).unwrap();
            value["expires_at"] = 1.into();
            let expired = [prefix.as_slice(), &serde_json::to_vec(&value).unwrap()].concat();
            let expired =
                Identity::decode_private(&expired, 42, identity::SERVICE_CLIENT_ID).unwrap();
            let reference = secrets
                .put(&SecretBytes::copy_from_slice(b"old-native-value"))
                .unwrap();
            let writes = std::cell::Cell::new(0);
            let result = ready_observer_identity(expired, 42, &network, &cancel, async |bytes| {
                writes.set(writes.get() + 1);
                if failure == 1 {
                    return Err(refused("host.secure_store_unavailable"));
                }
                secrets.update_noninteractive(&reference, &bytes).unwrap();
                if failure == 2 {
                    cancel.cancel();
                }
                Ok(())
            })
            .await;
            assert_eq!(writes.get(), 1);
            if failure == 0 {
                assert!(!result.unwrap().needs_sign_in());
                let stored = secrets.get_noninteractive(&reference).unwrap();
                assert!(!stored
                    .with_bytes(|bytes| Identity::decode_private(
                        bytes,
                        42,
                        identity::SERVICE_CLIENT_ID
                    ))
                    .unwrap()
                    .needs_sign_in());
            } else {
                assert!(result.is_err());
                if failure == 1 {
                    secrets
                        .get(&reference)
                        .unwrap()
                        .with_bytes(|bytes| assert_eq!(bytes, b"old-native-value"));
                }
            }
        }
    }

    #[cfg(feature = "host-runtime")]
    #[tokio::test(start_paused = true)]
    async fn ordinary_ready_observer_expiry_refuses_without_refreshing_inside_wire_admission() {
        let (_root, store, _secrets) = fixture();
        let network = FixtureNetwork::new(&store);
        let identity = network
            .sign_in(42, &CancellationToken::new(), |_| {})
            .await
            .unwrap();
        require_ready_ordinary_identity(&identity).unwrap();
        let encoded = identity.encode_private().unwrap();
        let prefix = b"FESTERM_GITHUB_IDENTITY_V2\0";
        let mut record: serde_json::Value =
            serde_json::from_slice(encoded.strip_prefix(prefix).unwrap()).unwrap();
        record["expires_at"] = 1.into();
        let expired = [prefix.as_slice(), &serde_json::to_vec(&record).unwrap()].concat();
        let expired = Identity::decode_private(&expired, 42, identity::SERVICE_CLIENT_ID).unwrap();
        assert_eq!(
            require_ready_ordinary_identity(&expired)
                .unwrap_err()
                .to_string(),
            "host.ordinary_observer_expired_reconnect_required"
        );
        assert_eq!(network.state.borrow().sign_ins, 1);
        assert_eq!(network.state.borrow().host_tokens, 0);
    }

    #[cfg(feature = "host-runtime")]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_relay_uses_existing_identity_and_scoped_token_without_enrollment() {
        let (_root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let approval = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&approval, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        adapter
            .provision_with(&approval, &cancel, &network, &secrets)
            .await
            .unwrap();
        let before = store.snapshot().unwrap();
        let pinned = adapter.load().unwrap();
        for attempt in 1..=2 {
            let (snapshot, receipt, token, identity) = adapter
                .relay_authorization_with(&cancel, &network, &secrets)
                .await
                .unwrap();
            assert_eq!(snapshot, before);
            assert_eq!(Some(&receipt), pinned.receipt.as_ref());
            assert_eq!(&*token, "PRIVATE_FIXTURE_SCOPED_HOST");
            assert_eq!(identity.host_id(), pinned.host_id);
            assert_eq!(identity.fingerprint().unwrap(), pinned.fingerprint);
            assert_eq!(network.state.borrow().host_tokens, attempt);
            assert_eq!(network.state.borrow().creates, 1);
            assert_eq!(network.state.borrow().sign_ins, 1);
            assert_eq!(store.snapshot().unwrap(), before);
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[test]
    fn host_cloud_relay_recovery_only_typed_rate_limit_is_retryable_account_failure() {
        for error in [
            AccountError::Registration,
            AccountError::Cancelled,
            AccountError::Expired,
            AccountError::Denied,
            AccountError::Network,
            AccountError::Response,
            AccountError::AccountChanged,
            AccountError::IdentityChanged,
            AccountError::TunnelNotFound,
            AccountError::Tunnel,
            AccountError::Ambiguous,
            AccountError::Store,
            AccountError::Busy,
            AccountError::RateLimited,
        ] {
            assert_eq!(
                is_transient_relay(&account_error(error)),
                error == AccountError::RateLimited
            );
        }
        assert!(!is_transient_relay(&io::Error::other(
            "host.cloud_rate_limited"
        )));
    }

    #[cfg(feature = "host-runtime")]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_relay_refuses_revoke_cancel_replacement_and_absent_identity() {
        for refusal in ["revoke", "cancel", "replacement", "identity", "credential"] {
            let (_root, store, secrets) = fixture();
            let adapter = CloudHostAdapter::fixture(&store);
            let approval = foreground(&adapter);
            let network = FixtureNetwork::new(&store);
            let cancel = CancellationToken::new();
            adapter
                .sign_in_with(&approval, &cancel, |_| {}, &network, &secrets)
                .await
                .unwrap();
            adapter
                .provision_with(&approval, &cancel, &network, &secrets)
                .await
                .unwrap();
            let before = adapter.load().unwrap();
            let before_bytes = store
                .with_locked(|directory, _| {
                    storage::read_private(directory, Path::new(RECORD), 16384)
                })
                .unwrap();
            match refusal {
                "revoke" => network.state.borrow_mut().revoke_observe = true,
                "cancel" => cancel.cancel(),
                "replacement" => {
                    network.state.borrow_mut().created.as_mut().unwrap().created =
                        "another-incarnation".into();
                }
                "identity" => {
                    std::fs::remove_file(_root.path().join("host").join(HOST_IDENTITY_FILE))
                        .unwrap();
                }
                "credential" => {
                    secrets.delete(&reference(&before).unwrap()).unwrap();
                }
                _ => unreachable!(),
            }
            assert!(
                adapter
                    .relay_authorization_with(&cancel, &network, &secrets)
                    .await
                    .is_err(),
                "{refusal}"
            );
            assert_eq!(network.state.borrow().creates, 1);
            assert_eq!(network.state.borrow().sign_ins, 1);
            assert!(
                store
                    .with_locked(|directory, _| storage::read_private(
                        directory,
                        Path::new(RECORD),
                        16384
                    ))
                    .unwrap()
                    == before_bytes
            );
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_cleanup_adopts_acknowledged_uncertainty_without_enable_or_create() {
        let (root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let initial = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&initial, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        network.state.borrow_mut().lose_reply = true;
        assert!(adapter
            .provision_with(&initial, &cancel, &network, &secrets)
            .await
            .is_err());
        store.revoke().unwrap();
        let recovery = adapter
            .foreground_recovery(&initial.record.ticket, store.snapshot().unwrap().epoch, 42)
            .unwrap();
        adapter.acknowledge_uncertain_submission(&recovery).unwrap();
        let before = adapter.load().unwrap();
        let epoch = store.snapshot().unwrap().epoch;
        assert_eq!(
            adapter
                .adopt_uncertain_for_cleanup_with(&cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::StopRequested
        );
        let snapshot = store.snapshot().unwrap();
        assert!(snapshot.epoch > epoch);
        assert!(snapshot.pending_ticket().is_none());
        assert!(!snapshot.settings.allow_creation);
        let pinned = adapter.load().unwrap();
        assert_eq!(pinned.resource, before.resource);
        assert_eq!(pinned.credential, before.credential);
        assert_eq!(pinned.ticket, before.ticket);
        assert_eq!(network.state.borrow().creates, 1);
        assert_eq!(network.state.borrow().sign_ins, 1);
        assert!(store.request_cleanup().is_err());
        let state = root.path().join("host");
        let disabled = crate::controller::fixture_disable(&store, &state).unwrap();
        assert_eq!(disabled.lifecycle.phase, Phase::Disabled);
        assert_eq!(
            disabled.native_process.unwrap().process,
            crate::services::ProcessState::Absent
        );
        store.request_cleanup().unwrap();
        assert_eq!(
            crate::controller::fixture_uninstall(
                &store,
                &state,
                &cancel,
                adapter.cleanup_with(&cancel, &network, &secrets),
            )
            .await
            .unwrap(),
            crate::controller::UninstallResult::NativeRemovedCloudCleanupPending {
                context: adapter
                    .pending_cleanup_context(&store.snapshot().unwrap())
                    .unwrap(),
            }
        );
        assert_eq!(store.snapshot().unwrap().phase, Phase::CleanupPending);
        assert!(!state.join("native-service.json").exists());
        assert_eq!(network.state.borrow().creates, 1);
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_controller_unpublished_registration_disable_and_uninstall_reach_cloud_cleanup() {
        for cancel_after_publish in [false, true] {
            let (root, store, secrets) = fixture();
            let state = root.path().join("host");
            let adapter = CloudHostAdapter::fixture(&store);
            let initial = foreground(&adapter);
            let network = FixtureNetwork::new(&store);
            let cancel = CancellationToken::new();
            adapter
                .sign_in_with(&initial, &cancel, |_| {}, &network, &secrets)
                .await
                .unwrap();
            network.state.borrow_mut().cancel_create = cancel_after_publish;
            let provisioned = adapter
                .provision_with(&initial, &cancel, &network, &secrets)
                .await;
            assert_eq!(provisioned.is_err(), cancel_after_publish);
            let receipt = adapter.load().unwrap().receipt.unwrap();
            assert!(!state.join("native-service.json").exists());
            let disabled = crate::controller::fixture_disable(&store, &state).unwrap();
            assert_eq!(disabled.lifecycle.phase, Phase::Disabled);
            assert_eq!(
                disabled.native_process.unwrap().process,
                crate::services::ProcessState::Absent
            );
            store.request_cleanup().unwrap();
            let cleanup_cancel = CancellationToken::new();
            assert_eq!(
                crate::controller::fixture_uninstall(
                    &store,
                    &state,
                    &cleanup_cancel,
                    adapter.cleanup_with(&cleanup_cancel, &network, &secrets),
                )
                .await
                .unwrap(),
                crate::controller::UninstallResult::NativeRemovedCloudCleanupPending {
                    context: adapter
                        .pending_cleanup_context(&store.snapshot().unwrap())
                        .unwrap(),
                }
            );
            assert_eq!(store.snapshot().unwrap().phase, Phase::CleanupPending);
            assert_eq!(adapter.load().unwrap().receipt.as_ref(), Some(&receipt));
            network.state.borrow_mut().created = None;
            assert_eq!(
                crate::controller::fixture_uninstall(
                    &store,
                    &state,
                    &cleanup_cancel,
                    adapter.cleanup_with(&cleanup_cancel, &network, &secrets),
                )
                .await
                .unwrap(),
                crate::controller::UninstallResult::Removed
            );
            assert_eq!(store.snapshot().unwrap().phase, Phase::Removed);
            assert_eq!(network.state.borrow().creates, 1);
            assert_eq!(network.state.borrow().sign_ins, 1);
            assert!(!state.join("native-service.json").exists());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_cleanup_adoption_retains_unknown_and_epoch_raced_receipts() {
        let (_root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let initial = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&initial, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        {
            let mut state = network.state.borrow_mut();
            state.lose_reply = true;
            state.create_without_resource = true;
        }
        assert!(adapter
            .provision_with(&initial, &cancel, &network, &secrets)
            .await
            .is_err());
        store.revoke().unwrap();
        let recovery = adapter
            .foreground_recovery(&initial.record.ticket, store.snapshot().unwrap().epoch, 42)
            .unwrap();
        adapter.acknowledge_uncertain_submission(&recovery).unwrap();
        let original = adapter.load().unwrap();
        assert!(adapter
            .adopt_uncertain_for_cleanup_with(&cancel, &network, &secrets)
            .await
            .is_err());
        assert!(adapter.load().unwrap() == original);
        assert_eq!(store.snapshot().unwrap().phase, Phase::Disabled);
        {
            let mut state = network.state.borrow_mut();
            state.created = Some(Receipt {
                resource: original.resource.clone().unwrap(),
                created: "2026-11-09T00:00:00Z".into(),
            });
            state.revoke_observe = true;
        }
        assert!(adapter
            .adopt_uncertain_for_cleanup_with(&cancel, &network, &secrets)
            .await
            .is_err());
        assert!(adapter.load().unwrap().receipt.is_some());
        assert!(store.snapshot().unwrap().binding.is_none());
        let pinned = adapter.load().unwrap();
        {
            let mut state = network.state.borrow_mut();
            state.revoke_observe = false;
            state.created.as_mut().unwrap().created = "foreign-incarnation".into();
        }
        assert!(adapter
            .adopt_uncertain_for_cleanup_with(&cancel, &network, &secrets)
            .await
            .is_err());
        assert!(adapter.load().unwrap() == pinned);
        network.state.borrow_mut().created = pinned.receipt.clone();
        assert_eq!(
            adapter
                .adopt_uncertain_for_cleanup_with(&cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::StopRequested
        );
        assert_eq!(network.state.borrow().creates, 1);
        assert_eq!(network.state.borrow().sign_ins, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_cleanup_adoption_refuses_cancelled_missing_foreign_account_and_resource() {
        for refusal in ["cancelled", "missing-credential", "account", "resource"] {
            let (_root, store, secrets) = fixture();
            let adapter = CloudHostAdapter::fixture(&store);
            let initial = foreground(&adapter);
            let network = FixtureNetwork::new(&store);
            let cancel = CancellationToken::new();
            adapter
                .sign_in_with(&initial, &cancel, |_| {}, &network, &secrets)
                .await
                .unwrap();
            network.state.borrow_mut().lose_reply = true;
            assert!(adapter
                .provision_with(&initial, &cancel, &network, &secrets)
                .await
                .is_err());
            store.revoke().unwrap();
            let recovery = adapter
                .foreground_recovery(&initial.record.ticket, store.snapshot().unwrap().epoch, 42)
                .unwrap();
            adapter.acknowledge_uncertain_submission(&recovery).unwrap();
            let before = adapter.load().unwrap();
            let epoch = store.snapshot().unwrap().epoch;
            match refusal {
                "cancelled" => cancel.cancel(),
                "missing-credential" => {
                    secrets.delete(&reference(&before).unwrap()).unwrap();
                }
                "account" => {
                    network.state.borrow_mut().confirm_error = Some(AccountError::AccountChanged);
                }
                "resource" => {
                    network
                        .state
                        .borrow_mut()
                        .created
                        .as_mut()
                        .unwrap()
                        .resource
                        .account_id = 99;
                }
                _ => unreachable!(),
            }
            assert!(adapter
                .adopt_uncertain_for_cleanup_with(&cancel, &network, &secrets)
                .await
                .is_err());
            assert!(adapter.load().unwrap() == before);
            let snapshot = store.snapshot().unwrap();
            assert_eq!(snapshot.phase, Phase::Disabled);
            assert_eq!(snapshot.epoch, epoch);
            assert!(snapshot.binding.is_none());
            assert_eq!(network.state.borrow().creates, 1);
            assert_eq!(network.state.borrow().sign_ins, 1);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_foreground_sign_in_is_ticket_account_user_scoped_and_cancel_fenced() {
        let (root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let foreground = foreground(&adapter);
        assert!(adapter.foreground(&foreground.record.ticket, 99).is_err());
        let network = FixtureNetwork::new(&store);
        let cancelled = CancellationToken::new();
        cancelled.cancel();
        network.state.borrow_mut().revoke_sign_in = true;
        assert!(adapter
            .sign_in_with(
                &foreground,
                &CancellationToken::new(),
                |prompt| {
                    assert_eq!(prompt.user_code, "ABCD-1234");
                },
                &network,
                &secrets
            )
            .await
            .is_err());
        assert_eq!(network.state.borrow().sign_ins, 1);
        assert!(adapter
            .sign_in_with(&foreground, &cancelled, |_| panic!(), &network, &secrets)
            .await
            .is_err());
        assert_eq!(network.state.borrow().sign_ins, 1);
        assert!(matches!(
            secrets.get(&reference(&foreground.record).unwrap()),
            Err(SecretStoreError::Missing)
        ));
        assert!(!adapter.load().unwrap().authenticated);
        assert!(adapter
            .provision_with(&foreground, &CancellationToken::new(), &network, &secrets)
            .await
            .is_err());
        assert_eq!(network.state.borrow().creates, 0);
        assert_eq!(store.snapshot().unwrap().phase, Phase::Reconciling);
        assert!(!store.snapshot().unwrap().settings.allow_creation);
        let text = std::fs::read_to_string(root.path().join("host").join(RECORD)).unwrap();
        assert!(!text.contains("PRIVATE") && !text.contains("ABCD-1234"));
        assert!(Store::open(&root.path().join("host"), Origin::Desktop).is_err());
        store
            .with_locked(|directory, _| {
                let mut record = read(directory)?.unwrap();
                record.os_user = "someone-else".into();
                write(directory, &record)
            })
            .unwrap();
        assert!(adapter.load().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_lost_reply_recovers_exact_late_resource_without_duplicate_or_reenable() {
        let (root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let foreground = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&foreground, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        network.state.borrow_mut().lose_reply = true;
        assert!(adapter
            .provision_with(&foreground, &cancel, &network, &secrets)
            .await
            .is_err());
        let record = adapter.load().unwrap();
        assert!(record.submitted && record.receipt.is_none());
        store.revoke().unwrap();
        let reopened = Store::open(&root.path().join("host"), Origin::Headless).unwrap();
        let recovered = CloudHostAdapter::fixture(&reopened);
        assert_eq!(
            recovered
                .reconcile_with(&cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::StopRequested
        );
        assert_eq!(network.state.borrow().creates, 1);
        let binding = reopened.snapshot().unwrap().binding.unwrap();
        assert_eq!(binding.account, "github:42");
        assert_eq!(
            binding.qualified_tunnel,
            record.resource.unwrap().qualified_id()
        );
        assert!(!binding.qualified_tunnel.contains("fixture-display"));
        assert_eq!(reopened.snapshot().unwrap().phase, Phase::StopRequested);
        assert_eq!(
            recovered
                .provision_with(&foreground, &cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::StopRequested
        );
        assert_eq!(network.state.borrow().creates, 1);
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_health_observes_resource_and_cleanup_retains_exact_generation_blocker() {
        let (root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let foreground = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&foreground, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        assert_eq!(
            adapter
                .provision_with(&foreground, &cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::Provisioned
        );
        assert!(matches!(
            adapter
                .health_with(&cancel, &network, &secrets)
                .await
                .unwrap(),
            Health::PresentEndpointUnqualified { .. }
        ));
        for error in [
            AccountError::Denied,
            AccountError::Network,
            AccountError::RateLimited,
        ] {
            network.state.borrow_mut().observe_error = Some(error);
            assert!(adapter
                .health_with(&cancel, &network, &secrets)
                .await
                .is_err());
        }

        network.state.borrow_mut().observe_error = None;
        network.state.borrow_mut().confirm_error = Some(AccountError::AccountChanged);
        assert!(adapter
            .health_with(&cancel, &network, &secrets)
            .await
            .is_err());
        network.state.borrow_mut().confirm_error = None;
        crate::controller::fixture_disable(&store, &root.path().join("host")).unwrap();
        store.request_cleanup().unwrap();
        assert_eq!(
            adapter
                .cleanup_with(&cancel, &network, &secrets)
                .await
                .unwrap(),
            Cleanup::GenerationConditionalDeleteUnavailable {
                context: adapter
                    .pending_cleanup_context(&store.snapshot().unwrap())
                    .unwrap(),
            }
        );
        assert_eq!(store.snapshot().unwrap().phase, Phase::CleanupPending);
        network.state.borrow_mut().created.as_mut().unwrap().created =
            "2026-11-10T00:00:00Z".into();
        assert!(adapter
            .cleanup_with(&cancel, &network, &secrets)
            .await
            .is_err());
        assert!(adapter
            .health_with(&cancel, &network, &secrets)
            .await
            .is_err());
        network.state.borrow_mut().created = None;
        network.state.borrow_mut().observe_error = Some(AccountError::Denied);
        assert!(adapter
            .cleanup_with(&cancel, &network, &secrets)
            .await
            .is_err());
        assert_eq!(store.snapshot().unwrap().phase, Phase::CleanupPending);
        network.state.borrow_mut().observe_error = None;
        assert_eq!(
            adapter
                .cleanup_with(&cancel, &network, &secrets)
                .await
                .unwrap(),
            Cleanup::Removed
        );
        assert_eq!(store.snapshot().unwrap().phase, Phase::Removed);
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_manual_cleanup_context_is_exact_read_only_and_epoch_fenced() {
        let (root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let approval = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&approval, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        adapter
            .provision_with(&approval, &cancel, &network, &secrets)
            .await
            .unwrap();
        assert!(adapter
            .pending_cleanup_context(&store.snapshot().unwrap())
            .is_err());
        crate::controller::fixture_disable(&store, &root.path().join("host")).unwrap();
        store.request_cleanup().unwrap();
        let before = store.snapshot().unwrap();
        let original = adapter.load().unwrap();
        let context = adapter.pending_cleanup_context(&before).unwrap();
        let foreign = CloudHostAdapter {
            store: &store,
            fixture_user: Some("fixture:another-account"),
        };
        assert!(foreign.pending_cleanup_context(&before).is_err());
        assert!(CloudHostAdapter::new(&store)
            .pending_cleanup_context(&before)
            .is_err());
        assert_eq!(store.snapshot().unwrap(), before);
        assert!(adapter.load().unwrap() == original);
        let exact = original.receipt.as_ref().unwrap();
        assert_eq!(context.installation, before.installation);
        assert_eq!(context.epoch, before.epoch);
        assert_eq!(context.account_id, 42);
        assert_eq!(context.cluster, exact.resource.cluster);
        assert_eq!(context.tunnel_id, exact.resource.tunnel_id);
        assert_eq!(context.ownership_label, exact.resource.ownership_label);
        assert_eq!(context.incarnation, exact.created);
        for _ in 0..2 {
            assert_eq!(
                adapter
                    .cleanup_with(&cancel, &network, &secrets)
                    .await
                    .unwrap(),
                Cleanup::GenerationConditionalDeleteUnavailable {
                    context: context.clone(),
                }
            );
            assert_eq!(store.snapshot().unwrap(), before);
            assert!(adapter.load().unwrap() == original);
        }
        let serialized = serde_json::to_string(&context).unwrap();
        for private in [
            "PRIVATE_FIXTURE_ACCESS",
            "PRIVATE_FIXTURE_DEVICE",
            &original.credential,
            "https://",
            "fingerprint",
        ] {
            assert!(!serialized.contains(private));
        }
        secrets.delete(&reference(&original).unwrap()).unwrap();
        assert_eq!(adapter.pending_cleanup_context(&before).unwrap(), context);
        assert!(adapter
            .cleanup_with(&cancel, &network, &secrets)
            .await
            .is_err());
        assert_eq!(network.state.borrow().sign_ins, 1);
        assert_eq!(network.state.borrow().creates, 1);
        store.revoke().unwrap();
        assert!(adapter.pending_cleanup_context(&before).is_err());
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_manual_cleanup_refuses_unknown_foreign_and_raced_authority() {
        for refusal in [
            "offline",
            "denied",
            "account",
            "account-race",
            "credential",
            "generation",
            "epoch",
            "epoch-same-phase",
            "receipt-race",
            "credential-race",
            "foreign",
            "missing",
            "corrupt",
            "cancel",
        ] {
            let (root, store, secrets) = fixture();
            let adapter = CloudHostAdapter::fixture(&store);
            let approval = foreground(&adapter);
            let network = FixtureNetwork::new(&store);
            let cancel = CancellationToken::new();
            adapter
                .sign_in_with(&approval, &cancel, |_| {}, &network, &secrets)
                .await
                .unwrap();
            adapter
                .provision_with(&approval, &cancel, &network, &secrets)
                .await
                .unwrap();
            crate::controller::fixture_disable(&store, &root.path().join("host")).unwrap();
            store.request_cleanup().unwrap();
            match refusal {
                "offline" => network.state.borrow_mut().observe_error = Some(AccountError::Network),
                "denied" => network.state.borrow_mut().observe_error = Some(AccountError::Denied),
                "account" => {
                    network.state.borrow_mut().confirm_error = Some(AccountError::AccountChanged)
                }
                "account-race" => network.state.borrow_mut().account_change_on_observe = true,
                "credential" => {
                    secrets
                        .delete(&reference(&adapter.load().unwrap()).unwrap())
                        .unwrap();
                }
                "generation" => {
                    network.state.borrow_mut().created.as_mut().unwrap().created =
                        "2026-11-10T00:00:00Z".into();
                }
                "epoch" => network.state.borrow_mut().revoke_observe = true,
                "epoch-same-phase" => {
                    network.state.borrow_mut().rewrite_on_observe = Some(|store| {
                        store
                            .with_locked(|directory, snapshot| {
                                let mut snapshot = snapshot.clone();
                                snapshot.epoch += 1;
                                storage::replace_private(
                                    directory,
                                    Path::new("host-lifecycle.json"),
                                    &serde_json::to_vec(&snapshot).unwrap(),
                                )
                            })
                            .unwrap();
                    });
                }
                "receipt-race" => {
                    network.state.borrow_mut().rewrite_on_observe = Some(|store| {
                        store
                            .with_locked(|directory, _| {
                                let mut record = read(directory)?.unwrap();
                                record.receipt.as_mut().unwrap().created =
                                    "2026-11-10T00:00:00Z".into();
                                write(directory, &record)
                            })
                            .unwrap();
                    });
                }
                "credential-race" => {
                    network.state.borrow_mut().rewrite_on_observe = Some(|store| {
                        store
                            .with_locked(|directory, _| {
                                let mut record = read(directory)?.unwrap();
                                record.authenticated = false;
                                write(directory, &record)
                            })
                            .unwrap();
                    });
                }
                "foreign" | "missing" | "corrupt" => store
                    .with_locked(|directory, _| {
                        if refusal == "corrupt" {
                            return storage::replace_private(directory, Path::new(RECORD), b"{");
                        }
                        let mut record = read(directory)?.unwrap();
                        if refusal == "foreign" {
                            record.receipt.as_mut().unwrap().resource.account_id = 43;
                        } else {
                            record.receipt = None;
                        }
                        write(directory, &record)
                    })
                    .unwrap(),
                "cancel" => cancel.cancel(),
                _ => unreachable!(),
            }
            assert!(
                adapter
                    .cleanup_with(&cancel, &network, &secrets)
                    .await
                    .is_err(),
                "{refusal}"
            );
            assert_ne!(store.snapshot().unwrap().phase, Phase::Removed, "{refusal}");
            assert_eq!(network.state.borrow().sign_ins, 1);
            assert_eq!(network.state.borrow().creates, 1);
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_restore_requires_authenticated_original_tunnel() {
        for case in [
            "present", "absent", "changed", "offline", "account", "raced", "removed",
        ] {
            let (root, store, secrets) = fixture_for_origin(Origin::Desktop);
            let adapter = CloudHostAdapter::fixture(&store);
            let approval = foreground(&adapter);
            let network = FixtureNetwork::new(&store);
            let cancel = CancellationToken::new();
            adapter
                .sign_in_with(&approval, &cancel, |_| {}, &network, &secrets)
                .await
                .unwrap();
            adapter
                .provision_with(&approval, &cancel, &network, &secrets)
                .await
                .unwrap();
            crate::controller::fixture_disable(&store, &root.path().join("host")).unwrap();
            store.request_cleanup().unwrap();
            let expected = store.snapshot().unwrap();
            let original = adapter.load().unwrap();
            match case {
                "present" => {}
                "absent" => network.state.borrow_mut().created = None,
                "changed" => {
                    network.state.borrow_mut().created.as_mut().unwrap().created =
                        "2026-11-10T00:00:00Z".into();
                }
                "offline" => network.state.borrow_mut().observe_error = Some(AccountError::Network),
                "account" => network.state.borrow_mut().account_change_on_observe = true,
                "raced" => network.state.borrow_mut().revoke_observe = true,
                "removed" => store
                    .confirm_removed(expected.epoch, expected.binding.as_ref().unwrap())
                    .unwrap(),
                _ => unreachable!(),
            }
            let before = store.snapshot().unwrap();
            let result = adapter
                .with_retained_cleanup_tunnel_using(&before, &cancel, &network, &secrets, || {
                    assert_eq!(
                        case, "present",
                        "unverified cloud evidence reached native restore"
                    );
                    assert!(
                        adapter.operation().is_err(),
                        "cloud cleanup must not race publication"
                    );
                    Ok(())
                })
                .await;
            assert_eq!(result.is_ok(), case == "present", "{case}");
            if case == "absent" {
                assert_eq!(
                    result.unwrap_err().to_string(),
                    "host.cleanup_restore_tunnel_absent"
                );
            }
            if case != "raced" {
                assert_eq!(store.snapshot().unwrap(), before);
            }
            assert!(adapter.load().unwrap() == original);
            assert_eq!(network.state.borrow().sign_ins, 1);
            assert_eq!(network.state.borrow().creates, 1);
            assert_eq!(network.state.borrow().host_tokens, 0);
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_manual_cleanup_never_displays_raw_receipt_urls() {
        let (root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let approval = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&approval, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        adapter
            .provision_with(&approval, &cancel, &network, &secrets)
            .await
            .unwrap();
        crate::controller::fixture_disable(&store, &root.path().join("host")).unwrap();
        store.request_cleanup().unwrap();
        store
            .with_locked(|directory, snapshot| {
                let raw = "https://private.invalid/?access_token=PRIVATE_FIXTURE_ACCESS";
                let mut record = read(directory)?.unwrap();
                record.receipt.as_mut().unwrap().created = raw.into();
                write(directory, &record)?;
                let mut snapshot = snapshot.clone();
                snapshot.binding.as_mut().unwrap().cloud_incarnation = raw.into();
                storage::replace_private(
                    directory,
                    Path::new("host-lifecycle.json"),
                    &serde_json::to_vec(&snapshot).unwrap(),
                )
            })
            .unwrap();
        let error = adapter
            .pending_cleanup_context(&store.snapshot().unwrap())
            .unwrap_err();
        assert_eq!(error.to_string(), "host.cloud_cleanup_context_unavailable");
        assert!(!error.to_string().contains("PRIVATE_FIXTURE_ACCESS"));
        assert_eq!(store.snapshot().unwrap().phase, Phase::CleanupPending);
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_cancelled_submission_journals_late_success_and_never_resubmits_uncertainty()
    {
        for lose_reply in [false, true] {
            let (_root, store, secrets) = fixture();
            let adapter = CloudHostAdapter::fixture(&store);
            let foreground = foreground(&adapter);
            let network = FixtureNetwork::new(&store);
            let cancel = CancellationToken::new();
            adapter
                .sign_in_with(&foreground, &cancel, |_| {}, &network, &secrets)
                .await
                .unwrap();
            network.state.borrow_mut().cancel_create = true;
            network.state.borrow_mut().lose_reply = lose_reply;
            assert!(adapter
                .provision_with(&foreground, &cancel, &network, &secrets)
                .await
                .is_err());
            let record = adapter.load().unwrap();
            assert!(record.submitted);
            assert_eq!(record.receipt.is_some(), !lose_reply);
            assert_eq!(
                store.snapshot().unwrap().phase,
                if lose_reply {
                    Phase::Reconciling
                } else {
                    Phase::StopRequested
                }
            );
            network.state.borrow_mut().created = None;
            let result = adapter
                .provision_with(&foreground, &CancellationToken::new(), &network, &secrets)
                .await;
            if lose_reply {
                assert!(result.is_err());
            } else {
                assert_eq!(result.unwrap(), Phase::StopRequested);
            }
            assert_eq!(network.state.borrow().creates, 1);
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_bound_enable_cancel_after_expired_auth_can_finish_locally() {
        let (root, store, secrets) = fixture_for_origin(Origin::Desktop);
        let adapter = CloudHostAdapter::fixture(&store);
        let initial = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&initial, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        adapter
            .provision_with(&initial, &cancel, &network, &secrets)
            .await
            .unwrap();
        crate::controller::fixture_disable(&store, &root.path().join("host")).unwrap();
        let next = foreground(&adapter);
        network.state.borrow_mut().confirm_error = Some(AccountError::Denied);
        let cancelled = CancellationToken::new();
        assert!(adapter
            .sign_in_with(
                &next,
                &cancelled,
                |_| cancelled.cancel(),
                &network,
                &secrets
            )
            .await
            .is_err());
        let revoked = store.snapshot().unwrap();
        assert_eq!(revoked.phase, Phase::Reconciling);
        assert!(revoked.binding.is_some());
        assert!(adapter
            .reconcile_with(&cancel, &network, &secrets)
            .await
            .is_err());
        assert_eq!(store.snapshot().unwrap(), revoked);
        assert!(crate::controller::fixture_disable(&store, &root.path().join("host")).is_err());
        // Reobserve after the failed normal Disable, which itself advances revocation.
        let revoked = store.snapshot().unwrap();
        let cloud_before = store
            .with_locked(|directory, _| {
                storage::read_private(directory, Path::new(RECORD), 16 * 1024)
            })
            .unwrap();
        let history = b"{\"version\":1,\"records\":[\"retained-a\",\"retained-b\"]}";
        store
            .with_locked(|directory, _| {
                storage::replace_private(
                    directory,
                    Path::new(initial_authorization_history::NAME),
                    history,
                )
            })
            .unwrap();
        let counts = (
            network.state.borrow().creates,
            network.state.borrow().observes,
            network.state.borrow().sign_ins,
        );
        let reviewed = adapter.review_bound_enable_discard(&revoked).unwrap();
        let stopped = adapter.discard_bound_enable(&reviewed, &cancel).unwrap();
        assert_eq!(stopped.phase, Phase::StopRequested);
        assert_eq!(stopped.epoch, revoked.epoch);
        assert_eq!(stopped.binding, revoked.binding);
        assert_eq!(stopped.settings, revoked.settings);
        assert!(stopped.pending_ticket().is_none());
        assert_eq!(
            counts,
            (
                network.state.borrow().creates,
                network.state.borrow().observes,
                network.state.borrow().sign_ins
            )
        );
        store
            .with_locked(|directory, _| {
                assert_eq!(
                    storage::read_private(directory, Path::new(RECORD), 16 * 1024)?,
                    cloud_before
                );
                assert_eq!(
                    storage::read_private(
                        directory,
                        Path::new(initial_authorization_history::NAME),
                        128 * 1024
                    )?
                    .as_slice(),
                    history
                );
                Ok(())
            })
            .unwrap();
        assert!(adapter.discard_bound_enable(&reviewed, &cancel).is_err());
        crate::controller::fixture_disable(&store, &root.path().join("host")).unwrap();
        let disabled = store.snapshot().unwrap();
        assert_eq!(disabled.phase, Phase::Disabled);
        assert_eq!(disabled.epoch, revoked.epoch);
        assert_eq!(disabled.binding, revoked.binding);
        // Only a separate fresh Enable can now perform the existing device flow.
        let fresh = foreground(&adapter);
        adapter
            .sign_in_with(&fresh, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        assert_eq!(network.state.borrow().sign_ins, counts.2 + 1);
        network.state.borrow_mut().confirm_error = None;
        network.state.borrow_mut().created = None;
        assert_eq!(
            adapter
                .provision_with(&fresh, &cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::StopRequested
        );
        assert_eq!(
            network.state.borrow().creates,
            1,
            "missing pinned resource must not Create"
        );
        assert_eq!(store.snapshot().unwrap().binding, revoked.binding);
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    async fn bound_pending_fixture(
        root: &Path,
        adapter: &CloudHostAdapter<'_>,
        network: &FixtureNetwork<'_>,
        secrets: &MemorySecretStore,
    ) -> Snapshot {
        let initial = foreground(adapter);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&initial, &cancel, |_| {}, network, secrets)
            .await
            .unwrap();
        adapter
            .provision_with(&initial, &cancel, network, secrets)
            .await
            .unwrap();
        crate::controller::fixture_disable(adapter.store, &root.join("host")).unwrap();
        let next = foreground(adapter);
        adapter.store.cancel_enable(&next.record.ticket).unwrap();
        adapter.store.snapshot().unwrap()
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_bound_enable_discard_refuses_unproven_cloud_facts() {
        for fault in [
            "receipt",
            "submitted",
            "account",
            "user",
            "identity",
            "ticket",
            "protocol",
            "access",
            "incarnation",
            "retired",
            "malformed",
        ] {
            let (root, store, secrets) = fixture_for_origin(Origin::Desktop);
            let adapter = CloudHostAdapter::fixture(&store);
            let network = FixtureNetwork::new(&store);
            let expected = bound_pending_fixture(root.path(), &adapter, &network, &secrets).await;
            store
                .with_locked(|directory, _| {
                    let mut record = read(directory)?.unwrap();
                    match fault {
                        "receipt" => record.receipt = None,
                        "submitted" => record.submitted = false,
                        "account" => record.account_id += 1,
                        "user" => record.os_user = "foreign-user".into(),
                        "identity" => record.fingerprint = "foreign-fingerprint".into(),
                        "ticket" => {
                            let mut ticket = serde_json::to_value(&record.ticket).unwrap();
                            ticket["epoch"] = 1.into();
                            record.ticket = serde_json::from_value(ticket).unwrap();
                        }
                        "protocol" => {
                            record.resource.as_mut().unwrap().create_protocol =
                                CreateProtocol::LegacyTcp;
                            record.receipt.as_mut().unwrap().resource =
                                record.resource.clone().unwrap();
                        }
                        "access" => {
                            record.resource.as_mut().unwrap().create_access =
                                CreateAccess::LegacyGithubUsers;
                            record.receipt.as_mut().unwrap().resource =
                                record.resource.clone().unwrap();
                        }
                        "incarnation" => {
                            record.receipt.as_mut().unwrap().created = "foreign-incarnation".into()
                        }
                        "retired" => storage::replace_private(
                            directory,
                            &retirement_path(&record),
                            &encode(&record)?,
                        )?,
                        "malformed" => {
                            return storage::replace_private(
                                directory,
                                Path::new(RECORD),
                                b"malformed",
                            )
                        }
                        _ => unreachable!(),
                    }
                    write(directory, &record)
                })
                .unwrap();
            let bytes = store
                .with_locked(|directory, _| {
                    storage::read_private(directory, Path::new(RECORD), 16 * 1024)
                })
                .unwrap();
            assert!(
                adapter.review_bound_enable_discard(&expected).is_err(),
                "{fault}"
            );
            assert_eq!(store.snapshot().unwrap(), expected, "{fault}");
            assert_eq!(
                store
                    .with_locked(|directory, _| storage::read_private(
                        directory,
                        Path::new(RECORD),
                        16 * 1024
                    ))
                    .unwrap(),
                bytes,
                "{fault}"
            );
            assert_eq!(network.state.borrow().creates, 1);
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_bound_enable_discard_fences_snapshot_record_busy_and_cancelled_reviews() {
        for race in ["snapshot", "record", "busy", "cancel", "missing-lock"] {
            let (root, store, secrets) = fixture_for_origin(Origin::Desktop);
            let adapter = CloudHostAdapter::fixture(&store);
            let network = FixtureNetwork::new(&store);
            let expected = bound_pending_fixture(root.path(), &adapter, &network, &secrets).await;
            let reviewed = adapter.review_bound_enable_discard(&expected).unwrap();
            let cancel = CancellationToken::new();
            let lease = if race == "busy" {
                Some(adapter.operation().unwrap())
            } else {
                None
            };
            match race {
                "snapshot" => store.revoke().unwrap(),
                "record" => store
                    .with_locked(|directory, _| {
                        let mut bytes =
                            storage::read_private(directory, Path::new(RECORD), 16 * 1024)?;
                        bytes.push(b'\n');
                        storage::replace_private(directory, Path::new(RECORD), &bytes)
                    })
                    .unwrap(),
                "cancel" => cancel.cancel(),
                "missing-lock" => {
                    std::fs::remove_file(root.path().join("host").join(LOCK)).unwrap()
                }
                _ => {}
            }
            let current = store.snapshot().unwrap();
            let bytes = store
                .with_locked(|directory, _| {
                    storage::read_private(directory, Path::new(RECORD), 16 * 1024)
                })
                .unwrap();
            assert!(
                adapter.discard_bound_enable(&reviewed, &cancel).is_err(),
                "{race}"
            );
            drop(lease);
            assert!(
                adapter
                    .discard_bound_enable(&reviewed, &CancellationToken::new())
                    .is_err(),
                "review cannot replay after {race}"
            );
            assert_eq!(store.snapshot().unwrap(), current);
            assert_eq!(
                store
                    .with_locked(|directory, _| storage::read_private(
                        directory,
                        Path::new(RECORD),
                        16 * 1024
                    ))
                    .unwrap(),
                bytes
            );
            assert_eq!(network.state.borrow().creates, 1);
        }
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_bound_enable_discard_never_adopts_foreign_incarnation_on_fresh_enable() {
        let (root, store, secrets) = fixture_for_origin(Origin::Desktop);
        let adapter = CloudHostAdapter::fixture(&store);
        let network = FixtureNetwork::new(&store);
        let expected = bound_pending_fixture(root.path(), &adapter, &network, &secrets).await;
        let reviewed = adapter.review_bound_enable_discard(&expected).unwrap();
        adapter
            .discard_bound_enable(&reviewed, &CancellationToken::new())
            .unwrap();
        crate::controller::fixture_disable(&store, &root.path().join("host")).unwrap();
        let fresh = foreground(&adapter);
        let before = adapter.load().unwrap();
        let scope = store.snapshot().unwrap();
        network.state.borrow_mut().created.as_mut().unwrap().created = "foreign-incarnation".into();
        let error = adapter
            .provision_with(&fresh, &CancellationToken::new(), &network, &secrets)
            .await
            .unwrap_err();
        assert_eq!(error.to_string(), "host.cloud_generation_changed");
        assert!(adapter.load().unwrap() == before);
        assert_eq!(store.snapshot().unwrap(), scope);
        assert_eq!(network.state.borrow().creates, 1);
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_bound_enable_discard_never_recreates_missing_macos_desktop_credential() {
        let (root, store, secrets) = fixture_for_origin(Origin::Desktop);
        let adapter = CloudHostAdapter::fixture(&store);
        let network = FixtureNetwork::new(&store);
        let expected = bound_pending_fixture(root.path(), &adapter, &network, &secrets).await;
        let reference = reference(&adapter.load().unwrap()).unwrap();
        secrets.delete(&reference).unwrap();
        let reviewed = adapter.review_bound_enable_discard(&expected).unwrap();
        adapter
            .discard_bound_enable(&reviewed, &CancellationToken::new())
            .unwrap();
        crate::controller::fixture_disable(&store, &root.path().join("host")).unwrap();
        let fresh = foreground(&adapter);
        let sign_ins = network.state.borrow().sign_ins;
        let error = adapter
            .sign_in_using(
                &fresh,
                &CancellationToken::new(),
                |_| panic!("no device flow without original item"),
                &network,
                &secrets,
                true,
                |_, _| panic!("no replacement native item"),
            )
            .await
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "host.cloud_credential_requires_reconciliation"
        );
        assert_eq!(network.state.borrow().sign_ins, sign_ins);
        assert_eq!(network.state.borrow().creates, 1);
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_reenable_and_credential_recovery_reuse_only_the_original_identity() {
        let (root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let foreground = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&foreground, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        // Simulate interruption after reserved credential publication, before
        // the nonsecret journal's authenticated flag was committed.
        let mut record = adapter.load().unwrap();
        record.authenticated = false;
        adapter.save(&record).unwrap();
        adapter
            .sign_in_with(
                &foreground,
                &cancel,
                |_| panic!("must recover existing credential"),
                &network,
                &secrets,
            )
            .await
            .unwrap();
        assert_eq!(network.state.borrow().sign_ins, 1);
        let credential_ref = reference(&adapter.load().unwrap()).unwrap();
        let secret = secrets.get(&credential_ref).unwrap();
        let expired = secret.with_bytes(|bytes| {
            let prefix = b"FESTERM_GITHUB_IDENTITY_V2\0";
            let mut value: serde_json::Value =
                serde_json::from_slice(bytes.strip_prefix(prefix).unwrap()).unwrap();
            value["expires_at"] = 1.into();
            [prefix.as_slice(), &serde_json::to_vec(&value).unwrap()].concat()
        });
        secrets
            .update(&credential_ref, &SecretBytes::copy_from_slice(&expired))
            .unwrap();
        assert!(adapter
            .provision_with(&foreground, &cancel, &network, &secrets)
            .await
            .is_err());
        assert_eq!(network.state.borrow().creates, 0);
        adapter
            .sign_in_with(&foreground, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        assert_eq!(network.state.borrow().sign_ins, 2);
        adapter
            .provision_with(&foreground, &cancel, &network, &secrets)
            .await
            .unwrap();
        let original = store.snapshot().unwrap().binding.unwrap();
        crate::controller::fixture_disable(&store, &root.path().join("host")).unwrap();
        let next = super::tests::foreground(&adapter);
        assert!(adapter
            .sign_in_with(&foreground, &cancel, |_| panic!(), &network, &secrets)
            .await
            .is_err());
        adapter
            .sign_in_with(&next, &cancel, |_| panic!(), &network, &secrets)
            .await
            .unwrap();
        assert_eq!(
            adapter
                .provision_with(&next, &cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::Provisioned
        );
        assert_eq!(store.snapshot().unwrap().binding.unwrap(), original);
        assert_eq!(network.state.borrow().creates, 1);
        assert_eq!(network.state.borrow().sign_ins, 2);
        // Missing/expired vault credentials never become an empty cloud result.
        let record = adapter.load().unwrap();
        secrets.delete(&reference(&record).unwrap()).unwrap();
        assert!(adapter
            .health_with(&cancel, &network, &secrets)
            .await
            .is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_local_no_send_and_rejection_resolve_without_widening_consent() {
        for scenario in 0..3 {
            let (_root, store, secrets) = fixture();
            let adapter = CloudHostAdapter::fixture(&store);
            let foreground = foreground(&adapter);
            let network = FixtureNetwork::new(&store);
            let cancel = CancellationToken::new();
            adapter
                .sign_in_with(&foreground, &cancel, |_| {}, &network, &secrets)
                .await
                .unwrap();
            {
                let mut state = network.state.borrow_mut();
                match scenario {
                    0 => state.prepare_error = Some(AccountError::Expired),
                    1 => state.cancel_before_send = true,
                    _ => state.create_error = Some(CreateError::Rejected(AccountError::Response)),
                }
            }
            assert!(adapter
                .provision_with(&foreground, &cancel, &network, &secrets)
                .await
                .is_err());
            let reserved = adapter.load().unwrap();
            assert!(!reserved.submitted);
            assert!(network.state.borrow().created.is_none());
            assert_eq!(
                adapter
                    .reconcile_with(&CancellationToken::new(), &network, &secrets)
                    .await
                    .unwrap(),
                Phase::Disabled
            );
            assert_eq!(store.snapshot().unwrap().phase, Phase::Disabled);
            assert_eq!(network.state.borrow().creates, usize::from(scenario == 2));
            let mut settings = store.snapshot().unwrap().settings;
            settings.friendly_name = "Renewed foreground name".into();
            store.configure(settings).unwrap();
            let next = super::tests::foreground(&adapter);
            {
                let mut state = network.state.borrow_mut();
                state.prepare_error = None;
                state.cancel_before_send = false;
                state.create_error = None;
            }
            assert!(adapter
                .provision_with(&foreground, &CancellationToken::new(), &network, &secrets)
                .await
                .is_err());
            assert_eq!(
                adapter
                    .provision_with(&next, &CancellationToken::new(), &network, &secrets)
                    .await
                    .unwrap(),
                Phase::Provisioned
            );
            let recovered = adapter.load().unwrap();
            assert_eq!(recovered.resource, reserved.resource);
            assert_eq!(recovered.creation_name, reserved.creation_name);
            assert!(!store.snapshot().unwrap().settings.allow_creation);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_legacy_protocol_reservations_fail_closed_without_rewriting_originals() {
        for submitted in [false, true] {
            for protocol in [None, Some("tcp"), Some("unknown")] {
                let (_root, store, secrets) = fixture();
                let adapter = CloudHostAdapter::fixture(&store);
                let foreground = foreground(&adapter);
                let network = FixtureNetwork::new(&store);
                let cancel = CancellationToken::new();
                adapter
                    .sign_in_with(&foreground, &cancel, |_| {}, &network, &secrets)
                    .await
                    .unwrap();
                network.state.borrow_mut().prepare_error = Some(AccountError::Response);
                assert!(adapter
                    .provision_with(&foreground, &cancel, &network, &secrets)
                    .await
                    .is_err());
                let original = adapter.load().unwrap();
                assert_eq!(
                    original.resource.as_ref().unwrap().create_protocol,
                    CreateProtocol::Auto
                );
                assert!(!original.submitted);
                let mut encoded = serde_json::to_value(&original).unwrap();
                encoded["submitted"] = submitted.into();
                match protocol {
                    Some(protocol) => encoded["resource"]["create_protocol"] = protocol.into(),
                    None => {
                        encoded["resource"]
                            .as_object_mut()
                            .unwrap()
                            .remove("create_protocol");
                    }
                }
                let bytes = serde_json::to_vec(&encoded).unwrap();
                store
                    .with_locked(|directory, _| {
                        storage::replace_private(directory, Path::new(RECORD), &bytes)
                    })
                    .unwrap();
                let before = store.snapshot().unwrap();
                let empty_secrets = MemorySecretStore::new();
                let error = adapter
                    .provision_with(&foreground, &cancel, &network, &empty_secrets)
                    .await
                    .unwrap_err();
                assert_eq!(
                    error.to_string(),
                    if protocol == Some("unknown") {
                        "host.cloud_journal_invalid"
                    } else {
                        "host.cloud_legacy_protocol_requires_reconciliation"
                    }
                );
                assert_eq!(store.snapshot().unwrap(), before);
                store
                    .with_locked(|directory, _| {
                        assert_eq!(
                            storage::read_private(directory, Path::new(RECORD), 16 * 1024)?
                                .as_slice(),
                            bytes.as_slice()
                        );
                        Ok(())
                    })
                    .unwrap();
                assert_eq!(network.state.borrow().creates, 0);
                assert_eq!(network.state.borrow().observes, 1);
                assert_eq!(network.state.borrow().sign_ins, 1);
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_legacy_acl_reservations_fail_closed_without_rewriting_originals() {
        for submitted in [false, true] {
            for access in [None, Some("github_users"), Some("unknown")] {
                let (_root, store, secrets) = fixture();
                let adapter = CloudHostAdapter::fixture(&store);
                let foreground = foreground(&adapter);
                let network = FixtureNetwork::new(&store);
                let cancel = CancellationToken::new();
                adapter
                    .sign_in_with(&foreground, &cancel, |_| {}, &network, &secrets)
                    .await
                    .unwrap();
                network.state.borrow_mut().prepare_error = Some(AccountError::Response);
                assert!(adapter
                    .provision_with(&foreground, &cancel, &network, &secrets)
                    .await
                    .is_err());
                let original = adapter.load().unwrap();
                assert_eq!(
                    original.resource.as_ref().unwrap().create_access,
                    CreateAccess::OwnerDefault
                );
                assert!(!original.submitted);
                let mut encoded = serde_json::to_value(&original).unwrap();
                encoded["submitted"] = submitted.into();
                match access {
                    Some(access) => encoded["resource"]["create_access"] = access.into(),
                    None => {
                        encoded["resource"]
                            .as_object_mut()
                            .unwrap()
                            .remove("create_access");
                    }
                }
                let bytes = serde_json::to_vec(&encoded).unwrap();
                store
                    .with_locked(|directory, _| {
                        storage::replace_private(directory, Path::new(RECORD), &bytes)
                    })
                    .unwrap();
                let before = store.snapshot().unwrap();
                let empty_secrets = MemorySecretStore::new();
                let error = adapter
                    .provision_with(&foreground, &cancel, &network, &empty_secrets)
                    .await
                    .unwrap_err();
                assert_eq!(
                    error.to_string(),
                    if access == Some("unknown") {
                        "host.cloud_journal_invalid"
                    } else {
                        "host.cloud_legacy_acl_requires_reconciliation"
                    }
                );
                assert_eq!(store.snapshot().unwrap(), before);
                store
                    .with_locked(|directory, _| {
                        assert_eq!(
                            storage::read_private(directory, Path::new(RECORD), 16 * 1024)?
                                .as_slice(),
                            bytes.as_slice()
                        );
                        Ok(())
                    })
                    .unwrap();
                assert_eq!(network.state.borrow().creates, 0);
                assert_eq!(network.state.borrow().observes, 1);
                assert_eq!(network.state.borrow().sign_ins, 1);
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_legacy_retirement_crash_order_fences_old_ticket_and_requires_new_enable() {
        for (crash, legacy_acl) in
            (0..4).flat_map(|crash| [false, true].map(move |acl| (crash, acl)))
        {
            let (_root, store, secrets) = fixture();
            let adapter = CloudHostAdapter::fixture(&store);
            let old = foreground(&adapter);
            let network = FixtureNetwork::new(&store);
            let cancel = CancellationToken::new();
            adapter
                .sign_in_with(&old, &cancel, |_| {}, &network, &secrets)
                .await
                .unwrap();
            network.state.borrow_mut().prepare_error = Some(AccountError::Response);
            assert!(adapter
                .provision_with(&old, &cancel, &network, &secrets)
                .await
                .is_err());
            let mut legacy = adapter.load().unwrap();
            if legacy_acl {
                legacy.resource.as_mut().unwrap().create_access = CreateAccess::LegacyGithubUsers;
            } else {
                legacy.resource.as_mut().unwrap().create_protocol = CreateProtocol::LegacyTcp;
            }
            adapter.save(&legacy).unwrap();
            if crash == 0 {
                // Actual pre-pin on-disk schema: the archive preserves even
                // the omitted field verbatim instead of canonicalizing it.
                let mut old_bytes = serde_json::to_value(&legacy).unwrap();
                old_bytes["resource"]
                    .as_object_mut()
                    .unwrap()
                    .remove(if legacy_acl {
                        "create_access"
                    } else {
                        "create_protocol"
                    });
                store
                    .with_locked(|directory, _| {
                        storage::replace_private(
                            directory,
                            Path::new(RECORD),
                            &serde_json::to_vec(&old_bytes).unwrap(),
                        )
                    })
                    .unwrap();
            }
            let bytes = store
                .with_locked(|directory, _| {
                    Ok(storage::read_private(directory, Path::new(RECORD), 16 * 1024)?.to_vec())
                })
                .unwrap();
            if crash > 0 {
                store
                    .with_locked(|directory, _| {
                        crate::protected_state::publish_new(
                            directory,
                            &retirement_path(&legacy),
                            &bytes,
                        )
                    })
                    .unwrap();
            }
            if crash >= 2 {
                let mut cleared = legacy.clone();
                cleared.resource = None;
                cleared.creation_name = None;
                adapter.save(&cleared).unwrap();
            }
            if crash == 3 {
                let observed = store.snapshot().unwrap();
                store.revoke().unwrap();
                assert!(store
                    .confirm_no_resources_if_current(&observed, &legacy.ticket)
                    .is_err());
                assert_eq!(store.snapshot().unwrap().phase, Phase::Reconciling);
            }
            // Neither an uncleared archive nor a cleared journal can create on
            // the old enable ticket, including the crash-between-files state.
            assert!(adapter
                .provision_with(&old, &cancel, &network, &secrets)
                .await
                .is_err());
            assert_eq!(network.state.borrow().creates, 0);
            assert_eq!(
                adapter
                    .reconcile_with(&cancel, &network, &secrets)
                    .await
                    .unwrap(),
                Phase::Disabled
            );
            let cleared = adapter.load().unwrap();
            assert!(cleared.resource.is_none() && cleared.creation_name.is_none());
            store
                .with_locked(|directory, _| {
                    assert_eq!(
                        storage::read_private(directory, &retirement_path(&legacy), 16 * 1024)?
                            .as_slice(),
                        bytes.as_slice()
                    );
                    Ok(())
                })
                .unwrap();
            assert_eq!(
                network.state.borrow().observes,
                if crash >= 2 { 1 } else { 2 }
            );
            assert!(adapter
                .provision_with(&old, &cancel, &network, &secrets)
                .await
                .is_err());
            let fresh = foreground(&adapter);
            assert!(fresh.record.ticket.epoch() > legacy.ticket.epoch());
            network.state.borrow_mut().prepare_error = None;
            assert_eq!(
                adapter
                    .provision_with(&fresh, &cancel, &network, &secrets)
                    .await
                    .unwrap(),
                Phase::Provisioned
            );
            let new = adapter.load().unwrap();
            let new = new.resource.as_ref().unwrap();
            assert_eq!(new.create_protocol, CreateProtocol::Auto);
            assert_eq!(new.create_access, CreateAccess::OwnerDefault);
            assert_ne!(new.tunnel_id, legacy.resource.as_ref().unwrap().tunnel_id);
            assert_eq!(network.state.borrow().creates, 1);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_legacy_retirement_refusals_preserve_original_bytes() {
        for (scenario, legacy_acl) in
            (0..8).flat_map(|scenario| [false, true].map(move |acl| (scenario, acl)))
        {
            // Existing bound user-ACL resources remain readable; they are not
            // migration candidates. Their continuity is checked separately.
            if legacy_acl && scenario >= 6 {
                continue;
            }
            let (_root, store, secrets) = fixture();
            let adapter = CloudHostAdapter::fixture(&store);
            let old = foreground(&adapter);
            let network = FixtureNetwork::new(&store);
            let cancel = CancellationToken::new();
            adapter
                .sign_in_with(&old, &cancel, |_| {}, &network, &secrets)
                .await
                .unwrap();
            network.state.borrow_mut().prepare_error = Some(AccountError::Response);
            assert!(adapter
                .provision_with(&old, &cancel, &network, &secrets)
                .await
                .is_err());
            let mut legacy = adapter.load().unwrap();
            if legacy_acl {
                legacy.resource.as_mut().unwrap().create_access = CreateAccess::LegacyGithubUsers;
            } else {
                legacy.resource.as_mut().unwrap().create_protocol = CreateProtocol::LegacyTcp;
            }
            if scenario == 0 || scenario >= 6 {
                legacy.submitted = true;
            }
            if scenario >= 6 {
                legacy.receipt = Some(Receipt {
                    resource: legacy.resource.clone().unwrap(),
                    created: "2026-11-09T00:00:00Z".into(),
                });
            }
            adapter.save(&legacy).unwrap();
            if scenario == 7 {
                store
                    .record_provisioned(
                        &legacy.ticket,
                        binding(&legacy, legacy.receipt.as_ref().unwrap()),
                    )
                    .unwrap();
            }
            let bytes = store
                .with_locked(|directory, _| {
                    Ok(storage::read_private(directory, Path::new(RECORD), 16 * 1024)?.to_vec())
                })
                .unwrap();
            let before = store.snapshot().unwrap();
            match scenario {
                1 => network.state.borrow_mut().observe_error = Some(AccountError::Denied),
                2 => {
                    network.state.borrow_mut().created = Some(Receipt {
                        resource: legacy.resource.clone().unwrap(),
                        created: "2026-11-09T00:00:00Z".into(),
                    })
                }
                3 => cancel.cancel(),
                4 => {
                    let mut corrupt = legacy.clone();
                    corrupt.account_id = 43;
                    store
                        .with_locked(|directory, _| {
                            crate::protected_state::publish_new(
                                directory,
                                &retirement_path(&legacy),
                                &encode(&corrupt)?,
                            )
                        })
                        .unwrap();
                }
                5 => network.state.borrow_mut().revoke_observe = true,
                _ => {}
            }
            assert!(adapter
                .reconcile_with(&cancel, &network, &secrets)
                .await
                .is_err());
            store
                .with_locked(|directory, _| {
                    assert_eq!(
                        storage::read_private(directory, Path::new(RECORD), 16 * 1024)?.as_slice(),
                        bytes.as_slice()
                    );
                    Ok(())
                })
                .unwrap();
            if scenario != 5 {
                assert_eq!(store.snapshot().unwrap(), before);
            }
            assert_eq!(network.state.borrow().creates, 0);
            assert!(adapter
                .provision_with(&old, &CancellationToken::new(), &network, &secrets)
                .await
                .is_err());
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_existing_user_acl_receipt_is_observed_without_replacement() {
        let (_root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let foreground = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&foreground, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        adapter
            .provision_with(&foreground, &cancel, &network, &secrets)
            .await
            .unwrap();
        let binding_before = store.snapshot().unwrap().binding;
        // Model an existing release's protected explicit-user receipt. Missing
        // create_access remains that policy, including during health/re-enable.
        let mut original = adapter.load().unwrap();
        original.resource.as_mut().unwrap().create_access = CreateAccess::LegacyGithubUsers;
        original.receipt.as_mut().unwrap().resource.create_access = CreateAccess::LegacyGithubUsers;
        adapter.save(&original).unwrap();
        network.state.borrow_mut().created = original.receipt.clone();
        assert_eq!(
            adapter
                .provision_with(&foreground, &cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::Provisioned
        );
        assert_eq!(adapter.load().unwrap().resource, original.resource);
        assert_eq!(store.snapshot().unwrap().binding, binding_before);
        assert_eq!(network.state.borrow().creates, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_protocol_cannot_replace_an_existing_exact_receipt() {
        let (_root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let foreground = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&foreground, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        adapter
            .provision_with(&foreground, &cancel, &network, &secrets)
            .await
            .unwrap();
        let original = adapter.load().unwrap();
        assert_eq!(
            original.resource.as_ref().unwrap().create_protocol,
            CreateProtocol::Auto
        );
        let mut changed = original.receipt.clone().unwrap();
        changed.resource.create_protocol = CreateProtocol::LegacyTcp;
        let mut pending = original.clone();
        assert_eq!(
            pin_receipt(&mut pending, changed).unwrap_err().to_string(),
            "host.cloud_generation_changed"
        );
        assert!(pending == original);
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_retry_requires_authenticated_absence_and_same_immutable_reservation() {
        let (_root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let foreground = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&foreground, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        network.state.borrow_mut().lose_reply = true;
        assert!(adapter
            .provision_with(&foreground, &cancel, &network, &secrets)
            .await
            .is_err());
        let original = adapter.load().unwrap();
        {
            let mut state = network.state.borrow_mut();
            state.created = None;
            state.lose_reply = false;
            state.observe_error = Some(AccountError::Denied);
        }
        assert!(adapter
            .provision_with(&foreground, &cancel, &network, &secrets)
            .await
            .is_err());
        network.state.borrow_mut().observe_error = None;
        network.state.borrow_mut().confirm_error = Some(AccountError::AccountChanged);
        assert!(adapter
            .provision_with(&foreground, &cancel, &network, &secrets)
            .await
            .is_err());
        assert_eq!(network.state.borrow().creates, 1);
        network.state.borrow_mut().confirm_error = None;
        // A non-foreground reconcile cannot submit, even after an exact 404.
        assert!(adapter
            .reconcile_with(&cancel, &network, &secrets)
            .await
            .is_err());
        assert_eq!(network.state.borrow().creates, 1);
        let mut legacy = original.clone();
        legacy.creation_name = None;
        adapter.save(&legacy).unwrap();
        assert!(adapter
            .provision_with(&foreground, &cancel, &network, &secrets)
            .await
            .is_err());
        assert_eq!(network.state.borrow().creates, 1);
        adapter.save(&original).unwrap();
        network.state.borrow_mut().create_error =
            Some(CreateError::Rejected(AccountError::Response));
        assert!(adapter
            .provision_with(&foreground, &cancel, &network, &secrets)
            .await
            .is_err());
        assert!(adapter.load().unwrap().submitted);
        assert_eq!(network.state.borrow().creates, 2);
        network.state.borrow_mut().create_error = None;
        assert_eq!(
            adapter
                .provision_with(&foreground, &cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::Provisioned
        );
        let recovered = adapter.load().unwrap();
        assert_eq!(network.state.borrow().creates, 3);
        assert_eq!(recovered.resource, original.resource);
        assert_eq!(recovered.creation_name, original.creation_name);
        assert_eq!(recovered.credential, original.credential);
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_conditional_conflict_reconciles_exact_reservation_without_another_create() {
        let (_root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let foreground = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&foreground, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        network.state.borrow_mut().create_error = Some(CreateError::Conflict);
        assert_eq!(
            adapter
                .provision_with(&foreground, &cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::Provisioned
        );
        assert_eq!(network.state.borrow().creates, 1);
        assert_eq!(
            adapter.load().unwrap().receipt,
            network.state.borrow().created
        );
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_pinned_absence_requires_exact_native_stop_before_cleanup() {
        for reconcile in [false, true] {
            let (root, store, secrets) = fixture();
            let adapter = CloudHostAdapter::fixture(&store);
            let initial = foreground(&adapter);
            let network = FixtureNetwork::new(&store);
            let cancel = CancellationToken::new();
            adapter
                .sign_in_with(&initial, &cancel, |_| {}, &network, &secrets)
                .await
                .unwrap();
            adapter
                .provision_with(&initial, &cancel, &network, &secrets)
                .await
                .unwrap();
            let binding = store.snapshot().unwrap().binding.unwrap();
            let receipt = adapter.load().unwrap().receipt;
            crate::controller::fixture_disable(&store, &root.path().join("host")).unwrap();
            network.state.borrow_mut().created = None;
            let next = foreground(&adapter);
            let phase = if reconcile {
                store.revoke().unwrap();
                adapter
                    .reconcile_with(&cancel, &network, &secrets)
                    .await
                    .unwrap()
            } else {
                adapter
                    .provision_with(&next, &cancel, &network, &secrets)
                    .await
                    .unwrap()
            };
            assert_eq!(phase, Phase::StopRequested);
            let stopped = store.snapshot().unwrap();
            assert_eq!(stopped.binding.as_ref(), Some(&binding));
            assert!(stopped.pending_ticket().is_none());
            assert_eq!(adapter.load().unwrap().receipt, receipt);
            assert_eq!(network.state.borrow().creates, 1);
            assert!(store.request_cleanup().is_err());
            assert!(store.confirm_no_resources(&next.record.ticket).is_err());
            let mut wrong = binding.clone();
            wrong.host_key_fingerprint = format!("{}x", wrong.host_key_fingerprint);
            assert!(store.confirm_stopped(stopped.epoch, &wrong).is_err());
            crate::controller::fixture_disable(&store, &root.path().join("host")).unwrap();
            store.request_cleanup().unwrap();
            assert_eq!(
                adapter
                    .cleanup_with(&cancel, &network, &secrets)
                    .await
                    .unwrap(),
                Cleanup::Removed
            );
            assert_eq!(store.snapshot().unwrap().phase, Phase::Removed);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_offline_cancel_acknowledgement_retains_uncertainty_and_observes_late_resource(
    ) {
        let (_root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let initial = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&initial, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        {
            let mut state = network.state.borrow_mut();
            state.create_error = Some(CreateError::Uncertain(AccountError::Network));
            state.create_without_resource = true;
        }
        assert!(adapter
            .provision_with(&initial, &cancel, &network, &secrets)
            .await
            .is_err());
        store.revoke().unwrap();
        let original = adapter.load().unwrap();
        let epoch = store.snapshot().unwrap().epoch;
        assert!(adapter
            .foreground_recovery(&initial.record.ticket, epoch, 99)
            .is_err());
        assert!(adapter
            .foreground_recovery(&initial.record.ticket, epoch - 1, 42)
            .is_err());
        let stale = adapter
            .foreground_recovery(&initial.record.ticket, epoch, 42)
            .unwrap();
        store.revoke().unwrap();
        assert!(adapter.acknowledge_uncertain_submission(&stale).is_err());
        let epoch = store.snapshot().unwrap().epoch;
        let recovery = adapter
            .foreground_recovery(&initial.record.ticket, epoch, 42)
            .unwrap();
        let (_other_root, other_store, _) = fixture();
        let other_adapter = CloudHostAdapter::fixture(&other_store);
        let other_foreground = foreground(&other_adapter);
        assert!(adapter
            .foreground_recovery(&other_foreground.record.ticket, epoch, 42)
            .is_err());
        assert!(other_adapter
            .acknowledge_uncertain_submission(&recovery)
            .is_err());
        assert!(adapter
            .reconcile_with(&cancel, &network, &secrets)
            .await
            .is_err());
        assert_eq!(store.snapshot().unwrap().phase, Phase::Reconciling);
        network.state.borrow_mut().observe_error = Some(AccountError::Network);
        assert!(adapter
            .reconcile_with(&cancel, &network, &secrets)
            .await
            .is_err());
        assert_eq!(store.snapshot().unwrap().phase, Phase::Reconciling);
        assert_eq!(
            adapter.acknowledge_uncertain_submission(&recovery).unwrap(),
            Phase::Disabled
        );
        assert!(adapter.load().unwrap() == original);
        assert!(adapter.load().unwrap().submitted);
        assert!(store.snapshot().unwrap().epoch > epoch);
        let observes = network.state.borrow().observes;
        assert_eq!(
            adapter
                .reconcile_with(&cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::Disabled
        );
        assert_eq!(network.state.borrow().observes, observes);
        assert!(adapter
            .health_with(&cancel, &network, &secrets)
            .await
            .is_err());
        assert!(store.request_cleanup().is_err());
        assert!(adapter.acknowledge_uncertain_submission(&recovery).is_err());
        {
            let mut state = network.state.borrow_mut();
            state.observe_error = None;
            state.create_error = None;
            state.created = Some(Receipt {
                resource: original.resource.clone().unwrap(),
                created: "2026-11-09T00:00:00Z".into(),
            });
        }
        assert_eq!(
            adapter
                .reconcile_with(&cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::Disabled
        );
        let next = foreground(&adapter);
        assert!(adapter
            .provision_with(&initial, &cancel, &network, &secrets)
            .await
            .is_err());
        assert_eq!(
            adapter
                .provision_with(&next, &cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::Provisioned
        );
        let recovered = adapter.load().unwrap();
        assert_eq!(recovered.resource, original.resource);
        assert_eq!(recovered.creation_name, original.creation_name);
        assert_eq!(recovered.credential, original.credential);
        assert_eq!(network.state.borrow().creates, 1);
        assert!(adapter.acknowledge_uncertain_submission(&recovery).is_err());
    }

    #[cfg(all(feature = "host-runtime", feature = "native-services"))]
    #[tokio::test(start_paused = true)]
    async fn host_cloud_uncertain_acknowledgement_refuses_receipts_and_native_stop_states() {
        let (root, store, secrets) = fixture();
        let adapter = CloudHostAdapter::fixture(&store);
        let initial = foreground(&adapter);
        let network = FixtureNetwork::new(&store);
        let cancel = CancellationToken::new();
        adapter
            .sign_in_with(&initial, &cancel, |_| {}, &network, &secrets)
            .await
            .unwrap();
        network.state.borrow_mut().lose_reply = true;
        assert!(adapter
            .provision_with(&initial, &cancel, &network, &secrets)
            .await
            .is_err());
        store.revoke().unwrap();
        let recovery = adapter
            .foreground_recovery(&initial.record.ticket, store.snapshot().unwrap().epoch, 42)
            .unwrap();
        // Interrupted receipt publication may precede the lifecycle binding.
        let mut record = adapter.load().unwrap();
        record.receipt = network.state.borrow().created.clone();
        adapter.save(&record).unwrap();
        assert!(adapter.acknowledge_uncertain_submission(&recovery).is_err());
        assert!(adapter
            .foreground_recovery(&initial.record.ticket, store.snapshot().unwrap().epoch, 42)
            .is_err());
        assert_eq!(
            adapter
                .reconcile_with(&cancel, &network, &secrets)
                .await
                .unwrap(),
            Phase::StopRequested
        );
        assert!(adapter.acknowledge_uncertain_submission(&recovery).is_err());
        assert!(adapter
            .foreground_recovery(&initial.record.ticket, store.snapshot().unwrap().epoch, 42)
            .is_err());
        assert!(store.request_cleanup().is_err());
        crate::controller::fixture_disable(&store, &root.path().join("host")).unwrap();
        assert!(adapter.acknowledge_uncertain_submission(&recovery).is_err());
        assert!(adapter.load().unwrap().receipt.is_some());
    }

    #[tokio::test(start_paused = true)]
    async fn host_cloud_put_success_pins_only_authoritative_get_and_retains_cancelled_receipt() {
        for scenario in 0..3 {
            let (_root, store, secrets) = fixture();
            let adapter = CloudHostAdapter::fixture(&store);
            let initial = foreground(&adapter);
            let network = FixtureNetwork::new(&store);
            let cancel = CancellationToken::new();
            adapter
                .sign_in_with(&initial, &cancel, |_| {}, &network, &secrets)
                .await
                .unwrap();
            {
                let mut state = network.state.borrow_mut();
                state.put_created = Some("2026-11-09T00:00:00.123Z");
                state.get_created = Some("2026-11-09T00:00:00.1234567Z");
                state.cancel_create = scenario == 1;
                if scenario == 2 {
                    state.observe_error_after_create = Some(AccountError::Network);
                }
            }
            let result = adapter
                .provision_with(&initial, &cancel, &network, &secrets)
                .await;
            if scenario == 2 {
                assert!(result.is_err());
                assert!(adapter.load().unwrap().receipt.is_none());
                assert!(store.snapshot().unwrap().binding.is_none());
                assert!(adapter.load().unwrap().submitted);
                store.revoke().unwrap();
                let recovery = adapter
                    .foreground_recovery(
                        &initial.record.ticket,
                        store.snapshot().unwrap().epoch,
                        42,
                    )
                    .unwrap();
                adapter.acknowledge_uncertain_submission(&recovery).unwrap();
                network.state.borrow_mut().observe_error_after_create = None;
                let next = foreground(&adapter);
                assert_eq!(
                    adapter
                        .provision_with(&next, &CancellationToken::new(), &network, &secrets)
                        .await
                        .unwrap(),
                    Phase::Provisioned
                );
            } else if scenario == 1 {
                assert!(result.is_err());
                assert_eq!(store.snapshot().unwrap().phase, Phase::StopRequested);
            } else {
                assert_eq!(result.unwrap(), Phase::Provisioned);
            }
            let record = adapter.load().unwrap();
            assert_eq!(
                record.receipt.unwrap().created,
                "2026-11-09T00:00:00.1234567Z"
            );
            assert_eq!(
                store.snapshot().unwrap().binding.unwrap().cloud_incarnation,
                "2026-11-09T00:00:00.1234567Z"
            );
            assert_eq!(network.state.borrow().creates, 1);
        }
    }
}
