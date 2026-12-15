use super::*;
use crate::{
    host_control::tests::Policy,
    owner_auth::{fixture_key, OwnerPolicy, OwnerVerifier, PinnedHost},
    relay_host::tests::owner_network_pair,
};
use festerm_host_protocol::{
    Capabilities, Envelope, Epoch, OperationId, PrincipalId, Request, Response,
};
use festerm_secret_store::MemorySecretStore;
use festerm_tunnel_client::host_control::{Binding, ControlClient};
use russh::keys::{Algorithm, HashAlg, PrivateKey};
use std::path::PathBuf;

/// Test-only authenticated transport adapter for the owned native wide case.
/// Both roles enter the same runtime and its internally constructed domain;
/// no direct native backend dispatch or protected-policy bypass is exposed.
#[cfg(unix)]
pub(crate) struct NativeWideRuntime {
    runtime: Arc<HostRuntime<Policy>>,
    approved: OwnerBinding,
    vault: Arc<MemorySecretStore>,
    key: Arc<ClientOwnerKey>,
    ssh_key: PrivateKey,
}

#[cfg(unix)]
fn native_wide_permission_template(mut policy: OwnerPolicy) -> OwnerPolicy {
    // NativeFixture retains the observed runtime issuer for direct fixtures.
    // The real runtime instead projects that issuer under its backend lease;
    // its protected permission template must not already advertise one.
    policy.capabilities.issuance_epoch = None;
    policy
}

#[cfg(unix)]
#[test]
fn native_wide_runtime_permission_template_preserves_policy_and_projects_only_current_issuer() {
    let fixture = Fixture::new();
    let epoch = Epoch::new(7).unwrap();
    let mut advertised = fixture.policy.clone();
    advertised.capabilities.ensure = true;
    advertised.capabilities.create = true;
    advertised.capabilities.creation_allowed = true;
    advertised.capabilities.issuance_epoch = Some(epoch);
    assert!(matches!(
        OwnerVerifier::from_protected_permissions(advertised.clone(), &[fixture.key.public_key()]),
        Err(ContractError::Malformed)
    ));
    let template = native_wide_permission_template(advertised.clone());
    let mut expected = advertised.clone();
    expected.capabilities.issuance_epoch = None;
    assert_eq!(
        template, expected,
        "only the cached advertised issuer is removed"
    );
    let verifier =
        OwnerVerifier::from_protected_permissions(template, &[fixture.key.public_key()]).unwrap();
    let unissued = verifier.capabilities();
    assert!(!unissued.ensure && !unissued.create && !unissued.creation_allowed);
    assert_eq!(unissued.issuance_epoch, None);
    let projected = verifier.with_issuance_epoch(epoch).unwrap();
    assert_eq!(
        projected.policy(),
        &advertised,
        "exact policy after protected projection"
    );
    assert_eq!(projected.capabilities(), advertised.capabilities);
    assert_eq!(
        fixture.policy.capabilities.issuance_epoch, None,
        "input policy is unchanged"
    );
}

#[cfg(unix)]
impl NativeWideRuntime {
    pub(crate) fn new(
        fixture: &mut crate::host_control::tests::native_routes::NativeFixture,
    ) -> Self {
        let ssh_key =
            PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519).unwrap();
        fixture.policy.host.host_key_fingerprint = ssh_key
            .public_key()
            .fingerprint(HashAlg::Sha256)
            .to_string();
        let approved = OwnerBinding {
            installation: festerm_host_protocol::HostId::new().to_string(),
            host: fixture.policy.host.clone(),
            account: "github:runtime-test".into(),
            principal: fixture.policy.principal.clone(),
        };
        let vault = Arc::new(MemorySecretStore::new());
        let key = Arc::new(fixture_key(vault.as_ref(), &approved));
        let source = Arc::new(Policy(Arc::new(tokio::sync::Mutex::new(
            OwnerVerifier::from_protected_permissions(
                native_wide_permission_template(fixture.policy.clone()),
                &[key.public_key()],
            )
            .unwrap(),
        ))));
        let runtime = Arc::new(HostRuntime::new_with_recovery_profile(
            fixture.control(),
            source,
            SnapshotRecoveryProfile::Compact32,
        ));
        Self {
            runtime,
            approved,
            vault,
            key,
            ssh_key,
        }
    }

    pub(crate) async fn connect(
        &self,
        role: StreamRole,
        client_budgets: &Budgets,
    ) -> (
        ClientConnection,
        ConnectionPermit,
        tokio::task::JoinHandle<Result<(), Error>>,
        tokio::task::JoinHandle<()>,
    ) {
        let (client, stream, ssh) =
            owner_network_pair(self.ssh_key.clone(), self.approved.host.clone()).await;
        let runtime = self.runtime.clone();
        let server =
            tokio::spawn(
                async move { runtime.serve_stream(stream, CancellationToken::new()).await },
            );
        let vault = self.vault.clone();
        let key = self.key.clone();
        let approved = self.approved.clone();
        let (client, permit) = authenticate_client_using(
            client,
            ConnectionPermit::reserve(client_budgets).unwrap(),
            role,
            CancellationToken::new(),
            move |stream, challenge| {
                stream.prove_owner_fixture(vault.as_ref(), &key, &approved, challenge)
            },
        )
        .await
        .unwrap();
        (client, permit, server, ssh)
    }

    pub(crate) async fn create_local_profile(
        &self,
        fixture: &crate::host_control::tests::native_routes::NativeFixture,
        creation: festerm_host_protocol::Creation,
        history_limit: usize,
    ) -> festerm_host_protocol::Target {
        use crate::host_control::{PolicyGuard, ProtectedPolicySource};
        use festerm_sessiond::host_control::{ControlError, LocalProfileRequest};
        use std::sync::atomic::{AtomicBool, Ordering};

        assert!(matches!(history_limit, 524288 | 8388608));
        let expected_issuer = fixture.policy.capabilities.issuance_epoch.unwrap();
        let sessions = fixture.control();
        let source = self.runtime.policy.clone();
        let expected = native_wide_permission_template(fixture.policy.clone());
        let principal = self.approved.principal.clone();
        tokio::task::spawn_blocking(move || {
            let cancelled = AtomicBool::new(false);
            let admit = |admission: &festerm_sessiond::host_control::AdmissionState| {
                if cancelled.load(Ordering::Acquire) {
                    return Err(ControlError::Cancelled);
                }
                let guard = source.current_policy().map_err(|_| ControlError::Denied)?;
                if guard.view().owner().map(|owner| owner.policy()) != Ok(&expected)
                    || admission
                        .issuance_epoch
                        .is_some_and(|actual| actual != expected_issuer)
                    || expected.principal != principal
                    || admission.grant.as_ref().is_some_and(|grant| {
                        grant.owner != principal || grant.logical != creation.logical
                    })
                {
                    return Err(ControlError::Stale);
                }
                Ok(guard)
            };
            let consent = festerm_host_protocol::HostId::new().to_string();
            let revision = {
                let _guard = admit(&festerm_sessiond::host_control::AdmissionState {
                    grant: None,
                    grant_epoch: None,
                    effect: festerm_sessiond::host_control::Effect::Lookup,
                    issuance_epoch: None,
                })
                .unwrap();
                sessions
                    .set_profile(
                        creation.logical.clone(),
                        &consent,
                        creation.name.as_deref().unwrap(),
                        creation.recipe.clone(),
                        true,
                    )
                    .unwrap()
            };
            let epoch = sessions.issuance_epoch(&principal, admit).unwrap();
            assert_eq!(
                epoch, expected_issuer,
                "same fresh protected fixture issuer"
            );
            let issued = festerm_host_protocol::IssuedOperation::new(epoch);
            let result = sessions
                .ensure_local_profile(
                    &principal,
                    &issued,
                    LocalProfileRequest {
                        logical: &creation.logical,
                        consent: &consent,
                        revision,
                        recipe: &creation.recipe,
                        enabled: true,
                        size: festerm_session::TerminalSize::with_pixels(80, 24, 0, 0).unwrap(),
                        scrollback_limit_bytes: history_limit,
                    },
                    &cancelled,
                    admit,
                )
                .unwrap();
            assert!(result.created && !result.cancelled && !result.recreated);
            result.target
        })
        .await
        .unwrap()
    }
}

#[test]
fn runtime_recovery_constructor_preserves_default_and_one_domain_through_files_preparation() {
    let fixture = Fixture::new();
    let legacy_client = fixture.runtime.budgets.admit_client().unwrap();
    assert_eq!(
        legacy_client.reserve_snapshot().unwrap().recovery_profile(),
        SnapshotRecoveryProfile::Legacy8
    );
    for with_files in [false, true] {
        let sessions =
            SessionControl::with_helper(&fixture.root, &std::env::current_exe().unwrap()).unwrap();
        let runtime = HostRuntime::new_with_recovery_profile(
            sessions,
            fixture.source.clone(),
            SnapshotRecoveryProfile::Compact32,
        );
        let alias = runtime.budgets.clone();
        let control = ConnectionPermit::reserve(&alias).unwrap();
        let snapshot = control.reserve_snapshot().unwrap();
        assert_eq!(
            snapshot.recovery_profile(),
            SnapshotRecoveryProfile::Compact32
        );
        let root = fixture.root.join(if with_files {
            "compact-files"
        } else {
            "compact-no-files"
        });
        std::fs::create_dir(&root).unwrap();
        let runtime = runtime
            .with_filesystem(crate::file_protocol::HostPolicy {
                scope: crate::file_protocol::HostScope {
                    host: fixture.policy.host.host.clone(),
                    installation: fixture.approved.installation.clone().try_into().unwrap(),
                    epoch: "1".into(),
                },
                filesystem: with_files.then_some(crate::file_protocol::Policy {
                    start_in: None,
                    locations: None,
                    delete: false,
                    root,
                    write: false,
                }),
            })
            .unwrap();
        assert_eq!(runtime.filesystem.is_some(), with_files);
        let terminal = ConnectionPermit::reserve(&runtime.budgets).unwrap();
        let files = ConnectionPermit::reserve(&alias).unwrap();
        assert!(matches!(
            terminal.reserve_snapshot(),
            Err(ContractError::Busy)
        ));
        assert!(matches!(files.reserve_snapshot(), Err(ContractError::Busy)));
        drop(control); // The actual snapshot still retains its client charge.
        let last = ConnectionPermit::reserve(&runtime.budgets).unwrap();
        assert!(matches!(
            ConnectionPermit::reserve(&alias),
            Err(ContractError::Busy)
        ));
        drop(snapshot);
        let next = files.reserve_snapshot().unwrap();
        assert_eq!(next.recovery_profile(), SnapshotRecoveryProfile::Compact32);
        drop((next, terminal, files, last));
        assert!(ConnectionPermit::reserve(&runtime.budgets).is_ok());
    }
}

#[tokio::test]
async fn ordinary_request_is_denied_without_legacy_owner_challenge_or_rpc_authority() {
    let fixture = Fixture::new();
    let (mut client, stream, ssh_task) = crate::relay_host::tests::ordinary_pair(
        fixture.ssh_key.clone(),
        fixture.approved.host.clone(),
    )
    .await;
    assert_eq!(
        stream.requested_authorization(),
        crate::relay_host::RequestedAuthorization::OrdinaryV1
    );
    assert!(
        stream.ordinary_route().is_none(),
        "a local test pair is not provider admission"
    );
    let runtime = fixture.runtime.clone();
    let worker =
        tokio::spawn(async move { runtime.serve_stream(stream, CancellationToken::new()).await });
    let permit = ConnectionPermit::reserve(&Budgets::default()).unwrap();
    let frame = tokio::time::timeout(
        Duration::from_secs(2),
        read_frame(&mut client, permit.budgets()),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(matches!(
        frame.decode::<Authentication>().unwrap(),
        Authentication::Denied {}
    ));
    assert!(worker.await.unwrap().is_err());
    ssh_task.abort();
}

struct Fixture {
    runtime: Arc<HostRuntime<Policy>>,
    policy: OwnerPolicy,
    source: Arc<Policy>,
    approved: OwnerBinding,
    key: Arc<ClientOwnerKey>,
    vault: Arc<MemorySecretStore>,
    ssh_key: PrivateKey,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let ssh_key =
            PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519).unwrap();
        let host = PinnedHost {
            host: Default::default(),
            host_key_fingerprint: ssh_key
                .public_key()
                .fingerprint(HashAlg::Sha256)
                .to_string(),
        };
        let approved = OwnerBinding {
            installation: festerm_host_protocol::HostId::new().to_string(),
            host: host.clone(),
            account: "github:runtime-test".into(),
            principal: PrincipalId::new(),
        };
        let vault = Arc::new(MemorySecretStore::new());
        let key = Arc::new(fixture_key(vault.as_ref(), &approved));
        let policy = OwnerPolicy {
            host,
            principal: approved.principal.clone(),
            host_epoch: Epoch::new(1).unwrap(),
            grant_epoch: Epoch::new(1).unwrap(),
            remote_access: true,
            capabilities: Capabilities {
                inventory: true,
                attach: true,
                detach: true,
                ..Capabilities::default()
            },
        };
        let source = Arc::new(Policy(Arc::new(tokio::sync::Mutex::new(
            OwnerVerifier::from_protected_permissions(policy.clone(), &[key.public_key()]).unwrap(),
        ))));
        let root = crate::test_support::private_directory("host-runtime");
        // These tests never launch a process. A real helper is required by the
        // separate opt-in owned-daemon terminal cases.
        let sessions =
            SessionControl::with_helper(&root, &std::env::current_exe().unwrap()).unwrap();
        Self {
            runtime: Arc::new(HostRuntime::new(sessions, source.clone())),
            policy,
            source,
            approved,
            key,
            vault,
            ssh_key,
            root,
        }
    }

    async fn pair(&self) -> (ClientConnection, HostStream, tokio::task::JoinHandle<()>) {
        owner_network_pair(self.ssh_key.clone(), self.approved.host.clone()).await
    }

    async fn authenticate(
        &self,
        client: ClientConnection,
        role: StreamRole,
    ) -> (ClientConnection, ConnectionPermit) {
        let permit = ConnectionPermit::reserve(&Budgets::default()).unwrap();
        let vault = self.vault.clone();
        let key = self.key.clone();
        let approved = self.approved.clone();
        authenticate_client_using(
            client,
            permit,
            role,
            CancellationToken::new(),
            move |stream, challenge| {
                stream.prove_owner_fixture(vault.as_ref(), &key, &approved, challenge)
            },
        )
        .await
        .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).unwrap();
    }
}

#[tokio::test]
async fn authenticated_runtime_relay_recovery_preserves_original_aggregate_budget() {
    let fixture = Fixture::new();
    let held: Vec<_> = (0..MAX_CLIENTS)
        .map(|_| ConnectionPermit::reserve(&fixture.runtime.budgets).unwrap())
        .collect();
    for _ in 0..3 {
        let mut listener = crate::relay_host::tests::closed_test_listener();
        assert_eq!(
            fixture
                .runtime
                .clone()
                .serve(&mut listener, CancellationToken::new())
                .await,
            Err(Error::Closed)
        );
        listener.close().await.unwrap();
        assert!(matches!(
            ConnectionPermit::reserve(&fixture.runtime.budgets),
            Err(ContractError::Busy)
        ));
    }
    drop(held);
    let restored: Vec<_> = (0..MAX_CLIENTS)
        .map(|_| ConnectionPermit::reserve(&fixture.runtime.budgets).unwrap())
        .collect();
    assert_eq!(restored.len(), MAX_CLIENTS);
}

struct BusyPolicy {
    inner: Arc<Policy>,
    remaining: std::sync::atomic::AtomicUsize,
    simulated_busy: std::sync::atomic::AtomicUsize,
    locked_busy: std::sync::atomic::AtomicUsize,
}

impl ProtectedPolicySource for BusyPolicy {
    type Guard = <Policy as ProtectedPolicySource>::Guard;

    fn current_policy(&self) -> Result<Self::Guard, ContractError> {
        use std::sync::atomic::Ordering::SeqCst;
        let mut remaining = self.remaining.load(SeqCst);
        while let Some(next) = remaining.checked_sub(1) {
            match self
                .remaining
                .compare_exchange_weak(remaining, next, SeqCst, SeqCst)
            {
                Ok(_) => {
                    self.simulated_busy.fetch_add(1, SeqCst);
                    return Err(ContractError::Busy);
                }
                Err(current) => remaining = current,
            }
        }
        let current = self.inner.current_policy();
        if matches!(current, Err(ContractError::Busy)) {
            self.locked_busy.fetch_add(1, SeqCst);
        }
        current
    }
}

fn busy_runtime(
    fixture: &Fixture,
    remaining: usize,
) -> (Arc<HostRuntime<BusyPolicy>>, Arc<BusyPolicy>) {
    let source = Arc::new(BusyPolicy {
        inner: fixture.source.clone(),
        remaining: remaining.into(),
        simulated_busy: 0.into(),
        locked_busy: 0.into(),
    });
    let sessions =
        SessionControl::with_helper(&fixture.root, &std::env::current_exe().unwrap()).unwrap();
    (Arc::new(HostRuntime::new(sessions, source.clone())), source)
}

async fn wait_for_busy(counter: &std::sync::atomic::AtomicUsize, minimum: usize) {
    tokio::time::timeout(Duration::from_secs(2), async {
        while counter.load(std::sync::atomic::Ordering::SeqCst) < minimum {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("authentication did not reach protected-policy contention");
}

fn client_budget_drained(runtime: &HostRuntime<BusyPolicy>) -> bool {
    let permits: Result<Vec<_>, _> = (0..MAX_CLIENTS)
        .map(|_| {
            runtime
                .budgets
                .reserve(festerm_host_protocol::Resource::Client, 1)
        })
        .collect();
    permits.is_ok()
}

#[tokio::test]
async fn authenticated_runtime_policy_busy_retries_both_phases_and_rechecks_actual_guard() {
    use std::sync::atomic::Ordering::SeqCst;
    for revoke in [false, true] {
        let fixture = Fixture::new();
        let (runtime, source) = busy_runtime(&fixture, 3);
        let permit = ConnectionPermit::reserve(&Budgets::default()).unwrap();
        let held = fixture.source.0.clone().lock_owned().await;
        let (mut client, stream, ssh) = fixture.pair().await;
        let host = runtime.clone();
        let server =
            tokio::spawn(async move { host.serve_stream(stream, CancellationToken::new()).await });
        wait_for_busy(&source.locked_busy, 1).await;
        drop(held);
        let frame = read_frame(&mut client, permit.budgets()).await.unwrap();
        let Authentication::Challenge { challenge } = frame.decode().unwrap() else {
            panic!("contention must not replace the original SSH challenge");
        };
        drop(frame);
        let proof = client
            .prove_owner_fixture(
                fixture.vault.as_ref(),
                &fixture.key,
                &fixture.approved,
                &challenge,
            )
            .unwrap();
        let mut held = fixture.source.0.clone().lock_owned().await;
        source.remaining.store(3, SeqCst);
        write_frame(
            &mut client,
            permit.budgets(),
            &Authentication::Proof { proof },
        )
        .await
        .unwrap();
        wait_for_busy(&source.locked_busy, 2).await;
        if revoke {
            let mut changed = fixture.policy.clone();
            changed.remote_access = false;
            *held = OwnerVerifier::from_protected_permissions(changed, &[fixture.key.public_key()])
                .unwrap();
        }
        drop(held);
        let frame = read_frame(&mut client, permit.budgets()).await.unwrap();
        let response: Authentication = frame.decode().unwrap();
        drop(frame);
        if revoke {
            assert!(matches!(response, Authentication::Denied {}));
        } else {
            assert!(matches!(response, Authentication::Accepted {}));
            client.write_u8(0).await.unwrap();
            client.flush().await.unwrap();
        }
        drop(client);
        drop(permit);
        let result = tokio::time::timeout(Duration::from_secs(2), server)
            .await
            .unwrap()
            .unwrap();
        if revoke {
            assert!(matches!(
                result,
                Err(Error::Contract(ContractError::Denied))
            ));
        }
        assert!(source.simulated_busy.load(SeqCst) >= 6);
        assert!(client_budget_drained(&runtime));
        ssh.abort();
        let _ = ssh.await;
    }
}

// Real SSH I/O and blocking policy workers must progress without Tokio's
// paused clock automatically jumping to an unrelated pending timer. This
// fixture-only watchdog bounds scheduler progress, not authentication authority.
async fn drive_paused_authentication_io<T>(
    work: impl std::future::Future<Output = T>,
) -> Result<T, &'static str> {
    let until = std::time::Instant::now() + Duration::from_secs(2);
    tokio::pin!(work);
    loop {
        tokio::select! {
            biased;
            result = &mut work => return Ok(result),
            _ = tokio::task::yield_now() => {
                if std::time::Instant::now() >= until {
                    return Err("paused authentication I/O did not settle");
                }
            }
        }
    }
}

#[tokio::test]
async fn authenticated_runtime_policy_busy_refusal_uses_one_deadline_for_both_phases() {
    use std::sync::atomic::Ordering::SeqCst;
    for after_challenge in [false, true] {
        let fixture = Fixture::new();
        let (runtime, source) =
            busy_runtime(&fixture, if after_challenge { 0 } else { usize::MAX });
        let permit = ConnectionPermit::reserve(&Budgets::default()).unwrap();
        let (mut client, stream, ssh) = fixture.pair().await;
        let host = runtime.clone();
        // Pair the real SSH transport before freezing just this auth exchange.
        tokio::time::pause();
        let deadline = tokio::time::Instant::now() + Duration::from_millis(500);
        let refusal_at = deadline - AUTH_REFUSAL_RESERVE;
        let cancel = CancellationToken::new();
        let server_cancel = cancel.clone();
        let host_permit = Arc::new(ConnectionPermit::reserve(&host.budgets).unwrap());
        let mut server = tokio::spawn(async move {
            tokio::time::timeout_at(
                deadline,
                host.authenticate(stream, host_permit, deadline, server_cancel),
            )
            .await
            .expect("policy contention restarted or exhausted the authentication deadline")
        });
        let result = drive_paused_authentication_io(async {
            if after_challenge {
                let frame = read_frame(&mut client, permit.budgets()).await?;
                let Authentication::Challenge { challenge } = frame.decode()? else {
                    return Err(Error::Contract(ContractError::Malformed));
                };
                drop(frame);
                // Spend part of the original budget between the two phases.
                tokio::time::advance(Duration::from_millis(200)).await;
                source.remaining.store(usize::MAX, SeqCst);
                let proof = client
                    .prove_owner_fixture(
                        fixture.vault.as_ref(),
                        &fixture.key,
                        &fixture.approved,
                        &challenge,
                    )
                    .map_err(|_| Error::Contract(ContractError::Denied))?;
                write_frame(
                    &mut client,
                    permit.budgets(),
                    &Authentication::Proof { proof },
                )
                .await?;
            }
            // Observe actual policy contention before advancing to its boundary.
            while source.simulated_busy.load(SeqCst) == 0 {
                tokio::task::yield_now().await;
            }
            tokio::time::advance(refusal_at - tokio::time::Instant::now()).await;
            let frame = read_frame(&mut client, permit.budgets()).await?;
            let response: Authentication = frame.decode()?;
            Ok::<_, Error>((response, tokio::time::Instant::now()))
        })
        .await;
        // Always unfreeze and retire owned work before asserting its outcome,
        // including watchdog failures or a broken deadline implementation.
        cancel.cancel();
        tokio::time::resume();
        drop(client);
        drop(permit);
        let server_result = tokio::time::timeout(Duration::from_secs(2), &mut server).await;
        if server_result.is_err() {
            server.abort();
            let _ = server.await;
        }
        let drained = tokio::time::timeout(Duration::from_secs(2), async {
            while !client_budget_drained(&runtime) {
                tokio::task::yield_now().await;
            }
        })
        .await;
        ssh.abort();
        let _ = ssh.await;
        let (response, observed_at) = result.expect("paused fixture watchdog").unwrap();
        assert!(matches!(
            response,
            Authentication::Refused {
                reason: festerm_host_protocol::Refusal::Busy,
            }
        ));
        assert_eq!(
            observed_at, refusal_at,
            "both phases use the original deadline"
        );
        assert!(matches!(
            server_result.unwrap().unwrap(),
            Err(Error::Refused(festerm_host_protocol::Refusal::Busy))
        ));
        drained.expect("authentication policy work did not release its client charge");
        assert!(client_budget_drained(&runtime));
    }
}

#[tokio::test]
async fn authenticated_runtime_policy_persistent_busy_is_framed_before_real_auth_deadline() {
    let fixture = Fixture::new();
    let (runtime, source) = busy_runtime(&fixture, usize::MAX);
    let permit = ConnectionPermit::reserve(&Budgets::default()).unwrap();
    let (client, stream, ssh) = fixture.pair().await;
    let host = runtime.clone();
    let started = tokio::time::Instant::now();
    let server =
        tokio::spawn(async move { host.serve_stream(stream, CancellationToken::new()).await });
    let vault = fixture.vault.clone();
    let key = fixture.key.clone();
    let approved = fixture.approved.clone();
    let result = authenticate_client_using(
        client,
        permit,
        StreamRole::Control,
        CancellationToken::new(),
        move |stream, challenge| {
            stream.prove_owner_fixture(vault.as_ref(), &key, &approved, challenge)
        },
    )
    .await;
    assert!(matches!(
        result,
        Err(Error::Refused(festerm_host_protocol::Refusal::Busy))
    ));
    assert!(matches!(
        server.await.unwrap(),
        Err(Error::Refused(festerm_host_protocol::Refusal::Busy))
    ));
    assert!(started.elapsed() >= AUTH_DEADLINE - AUTH_REFUSAL_RESERVE);
    assert!(started.elapsed() < AUTH_DEADLINE + Duration::from_secs(1));
    assert!(
        source
            .simulated_busy
            .load(std::sync::atomic::Ordering::SeqCst)
            > 1
    );
    assert!(client_budget_drained(&runtime));
    ssh.abort();
    let _ = ssh.await;
}

#[tokio::test]
async fn authenticated_runtime_policy_busy_cancellation_drains_charged_work() {
    let fixture = Fixture::new();
    let (runtime, source) = busy_runtime(&fixture, usize::MAX);
    let permit = ConnectionPermit::reserve(&Budgets::default()).unwrap();
    let (client, stream, ssh) = fixture.pair().await;
    let cancel = CancellationToken::new();
    let host = runtime.clone();
    let host_cancel = cancel.clone();
    let server = tokio::spawn(async move { host.serve_stream(stream, host_cancel).await });
    let vault = fixture.vault.clone();
    let key = fixture.key.clone();
    let approved = fixture.approved.clone();
    let client_cancel = cancel.clone();
    let client = tokio::spawn(authenticate_client_using(
        client,
        permit,
        StreamRole::Control,
        client_cancel,
        move |stream, challenge| {
            stream.prove_owner_fixture(vault.as_ref(), &key, &approved, challenge)
        },
    ));
    wait_for_busy(&source.simulated_busy, 1).await;
    cancel.cancel();
    assert!(matches!(client.await.unwrap(), Err(Error::Cancelled)));
    assert!(matches!(server.await.unwrap(), Err(Error::Cancelled)));
    tokio::time::timeout(Duration::from_secs(2), async {
        while !client_budget_drained(&runtime) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("cancelled Busy work retained an unbounded client charge");
    ssh.abort();
    let _ = ssh.await;
}

#[cfg(unix)]
struct NativeRuntimeFixture {
    auth: Fixture,
    native: crate::host_control::tests::native_routes::NativeFixture,
    runtime: Arc<HostRuntime<Policy>>,
    servers: Vec<tokio::task::JoinHandle<Result<(), Error>>>,
    connections: Vec<tokio::task::JoinHandle<()>>,
}

#[cfg(unix)]
fn native_stream_failure_code(error: Error) -> &'static str {
    match error {
        Error::Refused(festerm_host_protocol::Refusal::Busy) => "refused-busy",
        Error::Refused(festerm_host_protocol::Refusal::OutcomeUncertain) => {
            "refused-outcome-uncertain"
        }
        Error::Refused(_) => "refused",
        Error::Contract(_) => "contract",
        Error::Closed => "closed",
        Error::Deadline => "deadline",
        Error::Cancelled => "cancelled",
        Error::Offline | Error::Io(_) => "offline",
        Error::HostUpdateRequired => "host-update-required",
        Error::HostPolicyRefreshRequired => "host-policy-refresh-required",
    }
}

#[cfg(unix)]
#[test]
fn native_runtime_stream_failure_labels_are_content_free() {
    for (error, expected) in [
        (
            Error::Refused(festerm_host_protocol::Refusal::Busy),
            "refused-busy",
        ),
        (
            Error::Refused(festerm_host_protocol::Refusal::OutcomeUncertain),
            "refused-outcome-uncertain",
        ),
        (
            Error::Refused(festerm_host_protocol::Refusal::Unknown),
            "refused",
        ),
        (Error::Contract(ContractError::Limit), "contract"),
        (Error::Closed, "closed"),
        (Error::Deadline, "deadline"),
        (Error::Cancelled, "cancelled"),
        (Error::Offline, "offline"),
    ] {
        assert_eq!(native_stream_failure_code(error), expected);
    }
}

#[cfg(unix)]
fn native_end_outcome_diagnostic(
    outcome: &crate::host_client::Outcome,
    expected: &festerm_host_protocol::Target,
) -> String {
    use crate::host_client::Outcome;

    // Failure is content-free; the other outcome payloads can contain session data.
    match outcome {
        Outcome::Failed(failure) => format!("failed({failure:?})"),
        Outcome::Ended { target } if target == expected => "ended-exact".into(),
        Outcome::Ended { .. } => "ended-other-target".into(),
        Outcome::Inventory(_) => "inventory".into(),
        Outcome::Created(_) => "created".into(),
        Outcome::ProfileEnsured { .. } => "profile-ensured".into(),
        Outcome::Snapshot(_) => "snapshot".into(),
        Outcome::Attached(_) => "attached".into(),
    }
}

#[cfg(unix)]
#[test]
fn native_runtime_end_outcome_diagnostics_are_content_free_and_variant_exact() {
    use crate::host_client::{Failure, Outcome};
    use festerm_host_protocol::{GenerationId, LogicalSessionId, Refusal, Target};

    let target = Target {
        logical: LogicalSessionId::new(),
        generation: GenerationId::new(1).unwrap(),
    };
    for (error, expected) in [
        (
            Error::Refused(Refusal::OutcomeUncertain),
            "failed(Control(Refused(OutcomeUncertain)))",
        ),
        (
            Error::Refused(Refusal::Busy),
            "failed(Control(Refused(Busy)))",
        ),
        (
            Error::Refused(Refusal::Unknown),
            "failed(Control(Refused(Unknown)))",
        ),
        (Error::Closed, "failed(Control(Closed))"),
        (Error::Deadline, "failed(Control(Deadline))"),
        (Error::Cancelled, "failed(Control(Cancelled))"),
        (Error::Offline, "failed(Control(Offline))"),
    ] {
        assert_eq!(
            native_end_outcome_diagnostic(&Outcome::Failed(Failure::Control(error)), &target),
            expected
        );
    }
    assert_eq!(
        native_end_outcome_diagnostic(&Outcome::Failed(Failure::OriginalStorage), &target),
        "failed(OriginalStorage)"
    );
    assert_eq!(
        native_end_outcome_diagnostic(
            &Outcome::Failed(Failure::OwnerKey(crate::owner_auth::OwnerKeyError::Vault(
                festerm_secret_store::SecretStoreError::Missing,
            ))),
            &target,
        ),
        "failed(OwnerKey(Vault(Missing)))"
    );
    assert_eq!(
        native_end_outcome_diagnostic(
            &Outcome::Ended {
                target: target.clone(),
            },
            &target,
        ),
        "ended-exact"
    );
    assert_eq!(
        native_end_outcome_diagnostic(
            &Outcome::Ended {
                target: Target {
                    logical: target.logical.clone(),
                    generation: GenerationId::new(2).unwrap(),
                },
            },
            &target,
        ),
        "ended-other-target"
    );
    assert_eq!(
        native_end_outcome_diagnostic(
            &Outcome::Ended {
                target: Target {
                    logical: LogicalSessionId::new(),
                    generation: target.generation,
                },
            },
            &target,
        ),
        "ended-other-target"
    );
}

#[cfg(unix)]
fn independent_static_policy(auth: &Fixture) -> Arc<Policy> {
    Arc::new(Policy(Arc::new(tokio::sync::Mutex::new(
        OwnerVerifier::from_protected_permissions(auth.policy.clone(), &[auth.key.public_key()])
            .unwrap(),
    ))))
}

#[cfg(unix)]
#[tokio::test]
async fn native_runtime_static_route_policy_preserves_authority_without_shared_contention() {
    let auth = Fixture::new();
    let held = auth.source.0.clone().lock_owned().await;
    assert!(matches!(
        auth.source.current_policy(),
        Err(ContractError::Busy)
    ));
    let independent = independent_static_policy(&auth);
    let guard = independent.current_policy().unwrap();
    let host_control::PolicyView::Owner(current) = guard.view() else {
        panic!("owner policy required")
    };
    assert_eq!(current.policy(), &auth.policy);
    assert_eq!(current.policy(), held.policy());
}

#[cfg(unix)]
impl NativeRuntimeFixture {
    fn client_context(&self) -> crate::host_client::ApprovedContext {
        let public = self.auth.ssh_key.public_key().to_openssh().unwrap();
        crate::host_client::ApprovedContext::from_protected_approval(
            self.auth.approved.clone(),
            festerm_secret_store::SecretReference::generate(),
            serde_json::from_value(serde_json::json!({
                "connectionMode": "TunnelRelay", "hostId": "owned-native-runtime",
                "hostPublicKeys": [public.split_whitespace().nth(1).unwrap()],
                "clientRelayUri": "wss://example.invalid/client"
            }))
            .unwrap(),
            22,
            zeroize::Zeroizing::new("fixture-token".into()),
            self.binding(),
        )
        .unwrap()
    }

    fn new() -> Self {
        let mut auth = Fixture::new();
        let mut native = crate::host_control::tests::native_routes::NativeFixture::new_in(
            true,
            &std::env::current_dir().unwrap(),
        );
        auth.policy.capabilities = Capabilities {
            inventory: true,
            ensure: true,
            create: true,
            attach: true,
            detach: true,
            explicit_end: true,
            temporary: true,
            creation_allowed: true,
            ..Capabilities::default()
        };
        *auth.source.0.try_lock().unwrap() = OwnerVerifier::from_protected_permissions(
            auth.policy.clone(),
            &[auth.key.public_key()],
        )
        .unwrap();
        native.policy = auth.policy.clone();
        let runtime = Arc::new(HostRuntime::new(native.control(), auth.source.clone()));
        Self {
            auth,
            native,
            runtime,
            servers: Vec::new(),
            connections: Vec::new(),
        }
    }
}

#[cfg(unix)]
async fn client_worker_result(
    worker: &crate::host_client::Worker,
    scope: &crate::host_client::Scope,
) -> crate::host_client::Outcome {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            if let Some(completion) = worker.try_receive(scope) {
                assert_eq!(&completion.scope, scope);
                return completion.outcome;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("bounded actual app worker completion")
}

#[cfg(unix)]
async fn client_create_worker(
    fixture: &mut NativeRuntimeFixture,
    intent: Arc<crate::host_client::CreationIntent>,
) -> crate::host_client::Created {
    tokio::time::timeout(Duration::from_secs(8), async {
        let mut original = intent.issued_operation();
        loop {
            let (stream, permit) = fixture.stream(StreamRole::Control).await;
            let scope = crate::host_client::Scope {
                binding: fixture.binding(),
                request: OperationId::new(),
                generation: 1,
            };
            let binding = scope.binding.clone();
            let action = intent.clone();
            let worker = crate::host_client::Worker::spawn(
                scope.clone(),
                Arc::new(|| {}),
                move |_, cancel, _, _| async move {
                    let mut client =
                        ControlClient::on_authenticated_stream(stream, binding, permit);
                    crate::host_client::create_authenticated(&mut client, action, &cancel).await
                },
            )
            .unwrap();
            let result = client_worker_result(&worker, &scope).await;
            let issued = intent.issued_operation();
            if let Some(expected) = &original {
                assert_eq!(
                    issued.as_ref(),
                    Some(expected),
                    "fixture retry retains original issuance"
                );
            } else {
                original = issued;
            }
            match result {
                crate::host_client::Outcome::Created(created) => return *created,
                crate::host_client::Outcome::Failed(crate::host_client::Failure::Control(
                    festerm_tunnel_client::host_control::Error::Refused(
                        festerm_host_protocol::Refusal::Busy,
                    ),
                )) => {
                    drop(worker);
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                crate::host_client::Outcome::Failed(error) => {
                    panic!("actual creation worker: {error:?}")
                }
                _ => {
                    panic!("actual app creation worker must return a correlated native generation")
                }
            }
        }
    })
    .await
    .expect("same original bounded native creation fixture deadline")
}

#[cfg(unix)]
async fn client_attach_snapshot_worker(
    fixture: &mut NativeRuntimeFixture,
    scope: crate::host_client::Scope,
    selection: (
        festerm_host_protocol::Target,
        festerm_host_protocol::AttachmentId,
    ),
    intent: Option<Arc<crate::host_client::CreationIntent>>,
    mut on_busy: impl FnMut(crate::host_client::AttachStage),
) -> crate::host_client::HostSession {
    use crate::host_client::{AttachStage, Failure, HostSession, Worker};
    use festerm_host_protocol::Refusal;
    use festerm_session::{Session, SessionEventNotifier};
    struct Wake;
    impl SessionEventNotifier for Wake {
        fn notify(&self) {}
    }
    // The caller owns one deadline. Only a typed pre-snapshot Busy can
    // retry this exact scope/target/attachment; no adoption or input is sent.
    loop {
        let (stream, permit) = fixture.stream(StreamRole::Terminal).await;
        let selection = selection.clone();
        let (report_failure, mut attempt_failure) = tokio::sync::oneshot::channel();
        let worker = Worker::spawn(
            scope.clone(),
            Arc::new(|| {}),
            move |scope, cancel, events, wake| async move {
                let result = crate::host_client::attach_reserved_authenticated(
                    stream, permit, &scope, selection, &cancel, &events, &wake,
                )
                .await;
                if let Err(failure) = &result {
                    let _ = report_failure.send(*failure);
                }
                result
            },
        )
        .unwrap();
        let mut session = HostSession::from_worker(worker, Arc::new(Wake));
        session.set_creation_intent(intent.clone());
        let busy_stage = loop {
            match native_snapshot_ready(&session) {
                Ok(true) => return session,
                Ok(false) => tokio::time::sleep(Duration::from_millis(5)).await,
                Err(reason) => match attempt_failure.try_recv() {
                    Ok(Failure::Attachment {
                        stage: stage @ (AttachStage::Capabilities | AttachStage::Snapshot),
                        error: Error::Refused(Refusal::Busy),
                    }) => break stage,
                    other => panic!("{reason}: {other:?}"),
                },
            }
        };
        if let Some(intent) = &intent {
            assert!(!intent.is_presented());
        }
        assert!(session.try_send_input(b"must-not-be-queued").is_err());
        assert!(!session.has_pending_snapshot());
        drop(session);
        assert!(matches!(
            fixture.servers.last_mut().unwrap().await.unwrap(),
            Err(Error::Refused(Refusal::Busy))
        ));
        fixture.servers.pop();
        let ssh = fixture.connections.last_mut().unwrap();
        ssh.abort();
        let _ = ssh.await;
        fixture.connections.pop();
        on_busy(busy_stage);
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[cfg(unix)]
async fn client_end_worker(
    fixture: &mut NativeRuntimeFixture,
    intent: Arc<crate::host_client::EndIntent>,
) -> crate::host_client::Outcome {
    let (stream, permit) = fixture.stream(StreamRole::Control).await;
    let scope = crate::host_client::Scope {
        binding: fixture.binding(),
        request: OperationId::new(),
        generation: 1,
    };
    let binding = scope.binding.clone();
    let worker = crate::host_client::Worker::spawn(
        scope.clone(),
        Arc::new(|| {}),
        move |_, cancel, _, _| async move {
            let mut client = ControlClient::on_authenticated_stream(stream, binding, permit);
            crate::host_client::end_authenticated(&mut client, intent, &cancel).await
        },
    )
    .unwrap();
    client_worker_result(&worker, &scope).await
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires explicitly built owned native helper and fixture child"]
async fn native_mobile_host_retirement_keeps_persistent_and_ends_only_owning_temporary() {
    use crate::host_client::{CreationIntent, CreationMode, Scope};
    use festerm_host_protocol::Lifetime;
    use festerm_session::{Session, SessionEvent, SessionLifecycle, ShutdownResult};
    let mut fixture = NativeRuntimeFixture::new();
    let context = fixture.client_context();
    let mut persistent_target = None;
    for (temporary, label) in [(false, "PERSISTENT"), (true, "TEMPORARY")] {
        let mut creation = fixture.native.creation();
        if temporary {
            creation.lifetime = Lifetime::Temporary {
                reconnect_grace_seconds: 60,
            };
        }
        creation.recipe.args = vec![
            format!("emit:{label}-READY"),
            "read-line".into(),
            format!("echo:{label}"),
            "spin".into(),
        ];
        let intent =
            Arc::new(CreationIntent::new(&context, CreationMode::Create, creation).unwrap());
        let created = client_create_worker(&mut fixture, intent.clone()).await;
        let target = created.session().target.clone();
        let scope = Scope {
            request: OperationId::new(),
            generation: 1,
            binding: fixture.binding(),
        };
        let selection = (target.clone(), intent.creation().attachment.clone());
        let session = Arc::new(
            tokio::time::timeout(
                Duration::from_secs(8),
                client_attach_snapshot_worker(&mut fixture, scope, selection, None, |_| {}),
            )
            .await
            .expect("same-target native retirement attachment did not publish a snapshot"),
        );
        let mut frontend =
            festerm_core::Terminal::new(festerm_core::Dimensions::new(40, 12).unwrap()).unwrap();
        assert!(session.adopt_into(&mut frontend).unwrap());
        tokio::time::timeout(Duration::from_secs(8), async {
            while session.lifecycle() != SessionLifecycle::Running {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        session.try_send_input(b"once\n").unwrap();
        let expected = format!("{label}:once");
        let foreign = if temporary {
            "PERSISTENT:once"
        } else {
            "TEMPORARY:once"
        };
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                if let Ok(SessionEvent::Output(bytes)) = session.try_recv_event() {
                    frontend.ingest(&bytes);
                }
                assert!(!frontend.text_snapshot().text().contains(foreign));
                if frontend.text_snapshot().text().contains(&expected) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let retiring = session.clone();
        assert_eq!(
            tokio::task::spawn_blocking(move || retiring.shutdown(Duration::from_secs(3)))
                .await
                .unwrap()
                .unwrap(),
            ShutdownResult::Stopped
        );
        assert_eq!(session.lifecycle(), SessionLifecycle::Stopped);
        assert!(session.try_send_input(b"never-replay").is_err());
        let lease = fixture.lease(&target);
        assert_eq!(lease["connected"], false);
        assert_eq!(lease["stopped"], temporary);
        if temporary {
            tokio::time::timeout(Duration::from_secs(8), async {
                while festerm_sessiond::list_running_sessions_in(&fixture.native.root)
                    .unwrap()
                    .len()
                    != 1
                {
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
            })
            .await
            .unwrap();
        } else {
            assert_eq!(
                festerm_sessiond::list_running_sessions_in(&fixture.native.root)
                    .unwrap()
                    .len(),
                1
            );
            persistent_target = Some(target.clone());
        }
        drop(session);
    }
    let target = persistent_target.unwrap();
    let mut pending = fixture
        .pending(
            target.clone(),
            festerm_host_protocol::AttachmentId::new(),
            false,
        )
        .await;
    let recovered = pending.take_snapshot().unwrap();
    assert!(recovered.text_snapshot().text().contains("PERSISTENT:once"));
    assert!(!recovered.text_snapshot().text().contains("TEMPORARY:once"));
    let terminal = pending
        .adopt(&CancellationToken::new())
        .await
        .unwrap()
        .spawn()
        .unwrap();
    drop(terminal);
    assert!(
        !fixture.lease(&target)["stopped"].as_bool().unwrap(),
        "client disappearance is not persistent End"
    );
    fixture.shutdown().await;
}

#[cfg(unix)]
fn native_snapshot_ready(session: &crate::host_client::HostSession) -> Result<bool, &'static str> {
    use festerm_session::Session;
    if session.has_pending_snapshot() {
        Ok(true)
    } else if session.lifecycle().is_terminal() {
        Err("native attachment terminated before snapshot")
    } else {
        Ok(false)
    }
}

#[cfg(unix)]
#[tokio::test]
async fn native_snapshot_wait_reports_terminal_busy_without_snapshot_timeout() {
    use crate::host_client::{Failure, HostSession, Scope, Worker};
    struct Wake;
    impl festerm_session::SessionEventNotifier for Wake {
        fn notify(&self) {}
    }
    let scope = Scope {
        request: OperationId::new(),
        generation: 1,
        binding: Binding::new(
            Default::default(),
            "github:fixture".into(),
            "fixture".into(),
        )
        .unwrap(),
    };
    let worker = Worker::spawn(scope, Arc::new(|| {}), |_, _, _, _| async {
        Err(Failure::Control(Error::Refused(
            festerm_host_protocol::Refusal::Busy,
        )))
    })
    .unwrap();
    let session = HostSession::from_worker(worker, Arc::new(Wake));
    let result = tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            match native_snapshot_ready(&session) {
                Ok(false) => tokio::task::yield_now().await,
                result => break result,
            }
        }
    })
    .await
    .expect("completed failure must not wait for the eight-second snapshot deadline");
    assert_eq!(result, Err("native attachment terminated before snapshot"));
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires explicitly built owned native helper and fixture child"]
async fn native_selected_host_creation_worker_adopts_isolated_frontends_and_original_ensure() {
    use crate::host_client::{
        AttachStage, CreationIntent, CreationMode, Failure, Outcome, Scope, Worker,
    };
    use festerm_host_protocol::EnsureDisposition;
    let mut fixture = NativeRuntimeFixture::new();
    let context = fixture.client_context();
    let mut intents = Vec::new();
    let mut targets = Vec::new();
    for label in ["A", "B"] {
        let mut creation = fixture.native.creation();
        creation.recipe.args = vec![
            format!("emit:ready-{label}"),
            "read-line".into(),
            format!("echo:{label}"),
            "spin".into(),
        ];
        let mode = if label == "A" {
            CreationMode::Create
        } else {
            CreationMode::Ensure
        };
        let intent = Arc::new(CreationIntent::new(&context, mode, creation).unwrap());
        let created = client_create_worker(&mut fixture, intent.clone()).await;
        assert_eq!(created.disposition(), EnsureDisposition::Created);
        assert_eq!(created.session().target.logical, intent.creation().logical);
        targets.push(created.session().target.clone());
        intents.push(intent);
    }
    for (intent, target) in intents.iter().zip(&targets) {
        let issued = intent.issued_operation().unwrap();
        let retry = client_create_worker(&mut fixture, intent.clone()).await;
        assert_eq!(&retry.session().target, target);
        assert_eq!(retry.disposition(), EnsureDisposition::Created);
        assert_eq!(intent.issued_operation(), Some(issued));
    }
    let ensure = Arc::new(
        CreationIntent::new(
            &context,
            CreationMode::Ensure,
            intents[0].creation().clone(),
        )
        .unwrap(),
    );
    let resumed = client_create_worker(&mut fixture, ensure).await;
    assert_eq!(resumed.disposition(), EnsureDisposition::Resumed);
    assert_eq!(resumed.session().target, targets[0]);
    assert_eq!(
        festerm_sessiond::list_running_sessions_in(&fixture.native.root)
            .unwrap()
            .len(),
        2
    );

    let mut workers = Vec::new();
    let mut live = Vec::new();
    let mut frontends = Vec::new();
    for (target, intent) in targets.iter().cloned().zip(&intents) {
        let scope = Scope {
            binding: fixture.binding(),
            request: OperationId::new(),
            generation: 2,
        };
        let selection = (target, intent.creation().attachment.clone());
        let directory =
            festerm_sessiond::private_storage::private_directory(&fixture.native.root, false)
                .unwrap();
        let mut generation_lock = Some(
            festerm_sessiond::private_storage::open_private_file(
                &directory,
                std::path::Path::new(&format!(
                    "host-daemon-{}.lock",
                    selection.0.generation.get()
                )),
                false,
            )
            .unwrap(),
        );
        // Like client_attach_snapshot_worker, tolerate only a typed Busy
        // before adoption, retaining the exact scope/target/attachment and
        // one deadline. No creation, activation or terminal input is replayed.
        let (worker, adoption) = tokio::time::timeout(Duration::from_secs(8), async {
            // Force this path through real contention instead of relying on
            // incidental competition with the daemon's lease watcher.
            loop {
                match fs2::FileExt::try_lock_exclusive(generation_lock.as_ref().unwrap()) {
                    Ok(()) => break,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        tokio::time::sleep(Duration::from_millis(25)).await;
                    }
                    Err(error) => panic!("exact generation lease failed: {error}"),
                }
            }
            loop {
                let (stream, permit) = fixture.stream(StreamRole::Terminal).await;
                let selection = selection.clone();
                let worker = Worker::spawn(
                    scope.clone(),
                    Arc::new(|| {}),
                    move |scope, cancel, events, wake| async move {
                        crate::host_client::attach_reserved_authenticated(
                            stream, permit, &scope, selection, &cancel, &events, &wake,
                        )
                        .await
                    },
                )
                .unwrap();
                match client_worker_result(&worker, &scope).await {
                    Outcome::Snapshot(adoption) => {
                        assert!(
                            generation_lock.is_none(),
                            "contention must precede adoption"
                        );
                        break (worker, adoption);
                    }
                    Outcome::Failed(Failure::Attachment {
                        stage: stage @ (AttachStage::Capabilities | AttachStage::Snapshot),
                        error: Error::Refused(festerm_host_protocol::Refusal::Busy),
                    }) => {
                        if stage == AttachStage::Snapshot {
                            drop(generation_lock.take());
                        }
                        drop(worker);
                        assert!(matches!(
                            fixture.servers.last_mut().unwrap().await.unwrap(),
                            Err(Error::Refused(festerm_host_protocol::Refusal::Busy))
                        ));
                        fixture.servers.pop();
                        let ssh = fixture.connections.last_mut().unwrap();
                        ssh.abort();
                        let _ = ssh.await;
                        fixture.connections.pop();
                        tokio::time::sleep(Duration::from_millis(25)).await;
                    }
                    Outcome::Failed(error) => panic!("actual attachment worker: {error:?}"),
                    _ => panic!("real frontend snapshot must precede activation/input"),
                }
            }
        })
        .await
        .expect("same original bounded native attachment fixture deadline");
        assert!(worker.try_receive(&scope).is_none());
        let mut frontend =
            festerm_core::Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap()).unwrap();
        adoption.adopt_into(&scope, &mut frontend).unwrap();
        let Outcome::Attached(handle) = client_worker_result(&worker, &scope).await else {
            panic!("host must independently confirm frontend activation")
        };
        live.push(handle);
        workers.push(worker);
        frontends.push(frontend);
    }
    live[0].input(b"alpha\n").unwrap();
    live[1].input(b"beta\n").unwrap();
    for (index, expected, foreign) in [(0, "A:alpha", "B:beta"), (1, "B:beta", "A:alpha")] {
        let mut observed = Vec::new();
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                let frame = live[index].next_event().await.unwrap();
                if frame.kind() == crate::protocol::OUTPUT {
                    frontends[index].ingest(frame.payload());
                    observed.extend_from_slice(frame.payload());
                    assert!(observed.len() < 64 * 1024);
                    assert!(!observed
                        .windows(foreign.len())
                        .any(|bytes| bytes == foreign.as_bytes()));
                    if observed
                        .windows(expected.len())
                        .any(|bytes| bytes == expected.as_bytes())
                    {
                        break;
                    }
                }
            }
        })
        .await
        .unwrap();
        let text = frontends[index].text_snapshot();
        assert!(
            text.text().contains(expected),
            "actual presented frontend must contain its native child output"
        );
        assert!(!text.text().contains(foreign));
    }
    for (handle, target) in live.iter_mut().zip(&targets) {
        let operation = handle.request_detach().unwrap();
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                let frame = handle.next_event().await.unwrap();
                if frame.kind() == crate::host_terminal::HOST_REPLY {
                    let reply: Envelope<Response> =
                        festerm_host_protocol::decode(frame.payload()).unwrap();
                    assert_eq!(reply.operation, operation);
                    assert!(matches!(reply.body, Response::Detached { target: actual } if actual == *target));
                    break;
                }
            }
        })
        .await
        .unwrap();
    }
    drop(live);
    drop(workers);
    assert_eq!(
        festerm_sessiond::list_running_sessions_in(&fixture.native.root)
            .unwrap()
            .len(),
        2
    );
    fixture.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires explicitly built owned native helper and fixture child"]
async fn native_mobile_host_session_adopts_actual_pty_and_retains_original_until_activation() {
    use crate::host_client::{AttachStage, CreationIntent, CreationMode, Scope};
    use festerm_session::{Session, SessionEvent, SessionLifecycle};
    async fn lock_generation(lease_lock: &std::fs::File) {
        loop {
            match fs2::FileExt::try_lock_exclusive(lease_lock) {
                Ok(()) => return,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                Err(error) => panic!("exact mobile generation lease failed: {error}"),
            }
        }
    }
    let mut fixture = NativeRuntimeFixture::new();
    let context = fixture.client_context();
    let mut creation = fixture.native.creation();
    creation.recipe.args = vec![
        "emit:OWNED-MOBILE".into(),
        "read-line".into(),
        "echo:MOBILE".into(),
        "spin".into(),
    ];
    let intent = Arc::new(CreationIntent::new(&context, CreationMode::Ensure, creation).unwrap());
    let created = client_create_worker(&mut fixture, intent.clone()).await;
    let target = created.session().target.clone();
    let issued = intent.issued_operation().unwrap();
    assert!(!intent.is_presented());
    let mut foreign_creation = fixture.native.creation();
    foreign_creation.recipe.args = vec![
        "read-line".into(),
        "echo:FOREIGN-MOBILE".into(),
        "spin".into(),
    ];
    let foreign_intent =
        Arc::new(CreationIntent::new(&context, CreationMode::Create, foreign_creation).unwrap());
    let foreign_created = client_create_worker(&mut fixture, foreign_intent.clone()).await;
    let foreign_target = foreign_created.session().target.clone();
    assert_ne!(target, foreign_target);
    let native_timeout = Duration::from_secs(30);
    let mut foreign_pending = fixture
        .pending(
            foreign_target.clone(),
            foreign_intent.creation().attachment.clone(),
            false,
        )
        .await;
    let mut foreign_frontend = foreign_pending.take_snapshot().unwrap();
    let mut foreign = foreign_pending
        .adopt(&CancellationToken::new())
        .await
        .unwrap()
        .spawn()
        .unwrap();
    foreign.input(b"independent\n").unwrap();
    let foreign_output = terminal_output_until(&mut foreign, b"FOREIGN-MOBILE:independent").await;
    foreign_frontend.ingest(&foreign_output);
    assert!(foreign_frontend
        .text_snapshot()
        .text()
        .contains("FOREIGN-MOBILE:independent"));
    assert!(!foreign_frontend
        .text_snapshot()
        .text()
        .contains("OWNED-MOBILE"));
    let directory =
        festerm_sessiond::private_storage::private_directory(&fixture.native.root, false).unwrap();
    let lease_lock = festerm_sessiond::private_storage::open_private_file(
        &directory,
        std::path::Path::new(&format!("host-daemon-{}.lock", target.generation.get())),
        false,
    )
    .unwrap();
    let scope = Scope {
        request: OperationId::new(),
        generation: 1,
        binding: fixture.binding(),
    };
    let selection = (target.clone(), intent.creation().attachment.clone());
    let session = tokio::time::timeout(native_timeout, async {
        // The exact generation must refuse attachment while its lease is
        // held. A capability refusal does not exercise that attachment gate.
        lock_generation(&lease_lock).await;
        let mut contended = true;
        let session = client_attach_snapshot_worker(
            &mut fixture,
            scope,
            selection,
            Some(intent.clone()),
            |busy_stage| {
                if contended && busy_stage == AttachStage::Snapshot {
                    fs2::FileExt::unlock(&lease_lock).unwrap();
                    contended = false;
                }
            },
        )
        .await;
        assert!(!contended, "held generation published a snapshot");
        session
    })
    .await
    .expect("same-target native mobile attachment did not publish a snapshot");
    assert_eq!(session.lifecycle(), SessionLifecycle::Starting);
    assert!(
        !intent.is_presented(),
        "starting a worker is not frontend presentation"
    );
    assert!(session.try_send_input(b"must-not-be-queued").is_err());
    let mut frontend =
        festerm_core::Terminal::new(festerm_core::Dimensions::new(40, 12).unwrap()).unwrap();
    assert!(session.adopt_into(&mut frontend).unwrap());
    tokio::time::timeout(native_timeout, async {
        loop {
            match session.lifecycle() {
                SessionLifecycle::Running => break,
                lifecycle if lifecycle.is_terminal() => {
                    panic!("native mobile attachment terminated during activation: {lifecycle:?}")
                }
                _ => tokio::time::sleep(Duration::from_millis(5)).await,
            }
        }
    })
    .await
    .unwrap();
    assert!(intent.is_presented());
    assert_eq!(intent.issued_operation(), Some(issued));
    session.try_send_input(b"once\n").unwrap();
    tokio::time::timeout(native_timeout, async {
        loop {
            if let Ok(SessionEvent::Output(bytes)) = session.try_recv_event() {
                frontend.ingest(&bytes);
            }
            let text = frontend.text_snapshot();
            assert!(!text.text().contains("FOREIGN-MOBILE"));
            if text.text().contains("MOBILE:once") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert!(frontend.text_snapshot().text().contains("OWNED-MOBILE"));
    session.cancel();
    assert!(session.try_send_input(b"never-replay").is_err());
    drop(session);
    let operation = OperationId::new();
    tokio::time::timeout(native_timeout, async {
        // Capabilities and inventory are read-only observations. Cancellation
        // cleanup can make either uncertain; neither outcome proves absence.
        // Stream replacement and every observation share this one deadline.
        let mut control = fixture.observation_control().await;
        lock_generation(&lease_lock).await;
        // Cancellation cleanup can contend with observation. Exercise that
        // exact outcome without treating an Unknown generation as absent.
        let mut contention = Some(lease_lock);
        loop {
            let response = control
                .request(
                    operation.clone(),
                    Request::List { cursor: None },
                    &CancellationToken::new(),
                )
                .await
                .unwrap();
            match response.body {
                Response::Refused {
                    reason:
                        festerm_host_protocol::Refusal::Busy
                        | festerm_host_protocol::Refusal::OutcomeUncertain,
                } => tokio::time::sleep(Duration::from_millis(25)).await,
                Response::Inventory { page } => {
                    assert!(page.next.is_none(), "two-target fixture must fit one page");
                    assert_eq!(
                        page.sessions.len() + page.unknown.len(),
                        2,
                        "cancel lost or duplicated a persistent target"
                    );
                    assert!(
                        [&target, &foreign_target].iter().all(|target| {
                            page.sessions
                                .iter()
                                .any(|session| &session.target == *target)
                                || page.unknown.contains(target)
                        }),
                        "cancel replaced a persistent target"
                    );
                    if let Some(lock) = contention.take() {
                        assert!(
                            page.unknown.contains(&target),
                            "held generation must be uncertain"
                        );
                        drop(lock);
                    }
                    if page.unknown.is_empty() {
                        assert!(page.sessions.iter().any(|session| session.target == target));
                        assert!(page
                            .sessions
                            .iter()
                            .any(|session| session.target == foreign_target));
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                other => panic!("cancel is not detach, end, or absence: {other:?}"),
            }
        }
    })
    .await
    .unwrap();
    drop(foreign);
    fixture.shutdown().await;
}

#[cfg(unix)]
impl NativeRuntimeFixture {
    fn binding(&self) -> Binding {
        Binding::new(
            self.auth.approved.host.host.clone(),
            self.auth.approved.account.clone(),
            "owned-native-runtime".into(),
        )
        .unwrap()
    }

    async fn stream(&mut self, role: StreamRole) -> (ClientConnection, ConnectionPermit) {
        self.stream_on_runtime(role, self.runtime.clone()).await
    }

    async fn stream_on_runtime(
        &mut self,
        role: StreamRole,
        runtime: Arc<HostRuntime<Policy>>,
    ) -> (ClientConnection, ConnectionPermit) {
        let (client, stream, ssh) = self.auth.pair().await;
        let role_label = match &role {
            StreamRole::Control => "control",
            StreamRole::Terminal => "terminal",
            StreamRole::Files => "files",
        };
        self.servers.push(tokio::spawn(async move {
            let result = runtime.serve_stream(stream, CancellationToken::new()).await;
            if let Err(error) = result {
                eprintln!(
                    "native host stream role={role_label} failure={}",
                    native_stream_failure_code(error)
                );
            }
            result
        }));
        self.connections.push(ssh);
        self.auth.authenticate(client, role).await
    }

    async fn control(&mut self) -> ControlClient<ClientConnection> {
        self.try_control().await.unwrap()
    }

    async fn try_control(&mut self) -> Result<ControlClient<ClientConnection>, Error> {
        let (client, permit) = self.stream(StreamRole::Control).await;
        let mut control = ControlClient::on_authenticated_stream(client, self.binding(), permit);
        let capabilities = control.handshake(&CancellationToken::new()).await?;
        assert!(capabilities.ensure && capabilities.create && capabilities.explicit_end);
        assert!(capabilities.attach && capabilities.detach && capabilities.temporary);
        assert!(capabilities.issuance_epoch.is_some());
        Ok(control)
    }

    // Only the post-cancellation read-only observer uses this. In particular,
    // uncertain Create/Ensure/Attach operations must never enter this loop.
    // The caller owns the original bounded observation deadline.
    async fn observation_control(&mut self) -> ControlClient<ClientConnection> {
        loop {
            match self.try_control().await {
                Ok(control) => return control,
                Err(Error::Refused(
                    festerm_host_protocol::Refusal::Busy
                    | festerm_host_protocol::Refusal::OutcomeUncertain,
                )) => {
                    // A framed refusal can leave the server awaiting another
                    // frame. Retire this exact stream and SSH task before a
                    // fresh authenticated permit; do not await a natural exit.
                    let server = self.servers.pop().unwrap();
                    server.abort();
                    let _ = server.await;
                    let ssh = self.connections.pop().unwrap();
                    ssh.abort();
                    let _ = ssh.await;
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                Err(error) => panic!("native read-only observation failed: {error:?}"),
            }
        }
    }

    async fn pending(
        &mut self,
        target: festerm_host_protocol::Target,
        attachment: festerm_host_protocol::AttachmentId,
        takeover: bool,
    ) -> crate::host_terminal::PendingTerminal<ClientConnection> {
        let operation = OperationId::new();
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                let (client, permit) = self.stream(StreamRole::Terminal).await;
                match crate::host_terminal::establish(
                    client,
                    permit,
                    self.binding(),
                    operation.clone(),
                    target.clone(),
                    attachment.clone(),
                    takeover,
                    &CancellationToken::new(),
                )
                .await
                {
                    Ok(pending) => return pending,
                    Err(Error::Refused(festerm_host_protocol::Refusal::Busy)) => {
                        assert!(matches!(
                            self.servers.pop().unwrap().await.unwrap(),
                            Err(Error::Refused(festerm_host_protocol::Refusal::Busy))
                        ));
                        let ssh = self.connections.pop().unwrap();
                        ssh.abort();
                        let _ = ssh.await;
                        tokio::time::sleep(Duration::from_millis(25)).await;
                    }
                    Err(error) => panic!("native pending terminal admission failed: {error:?}"),
                }
            }
        })
        .await
        .expect("same-target pending terminal admission remained busy")
    }

    fn lease(&self, target: &festerm_host_protocol::Target) -> serde_json::Value {
        // Observation of this exact owned fixture only, never runtime authority.
        serde_json::from_slice(
            &std::fs::read(
                self.native
                    .root
                    .join(format!("host-daemon-{}.json", target.generation.get())),
            )
            .unwrap(),
        )
        .unwrap()
    }

    async fn shutdown(self) {
        for server in self.servers {
            let _ = tokio::time::timeout(Duration::from_secs(8), server)
                .await
                .expect("owned runtime stream did not close")
                .expect("owned runtime stream panicked");
        }
        for ssh in self.connections {
            ssh.abort();
            let _ = ssh.await;
        }
    }
}

#[cfg(unix)]
async fn wait_for_local_observation(
    mut observe: impl FnMut() -> Result<
        festerm_sessiond::host_control::LocalObservation,
        festerm_sessiond::host_control::ControlError,
    >,
) -> Result<
    festerm_sessiond::host_control::LocalObservation,
    festerm_sessiond::host_control::ControlError,
> {
    use festerm_sessiond::host_control::ControlError;

    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            match observe() {
                Err(ControlError::Busy) => {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                result => return result,
            }
        }
    })
    .await
    .unwrap_or(Err(ControlError::Busy))
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn local_observation_wait_retries_only_busy_and_preserves_exact_result() {
    use festerm_host_protocol::{Epoch, GenerationId, LogicalSessionId, Target};
    use festerm_sessiond::host_control::{ControlError, LocalObservation, Lookup};

    let target = Target {
        logical: LogicalSessionId::new(),
        generation: GenerationId::new(41).unwrap(),
    };
    let revision = Epoch::new(7).unwrap();
    let mut results = std::collections::VecDeque::from([
        Err(ControlError::Busy),
        Err(ControlError::Busy),
        Ok(LocalObservation {
            target: target.clone(),
            revision,
            revoked: true,
            state: Lookup::Running(target.clone()),
        }),
    ]);
    let mut calls = 0;
    let observed = wait_for_local_observation(|| {
        calls += 1;
        results.pop_front().expect("unexpected observation retry")
    })
    .await
    .unwrap();
    assert_eq!(calls, 3);
    assert!(results.is_empty());
    assert_eq!(observed.target, target);
    assert_eq!(observed.revision, revision);
    assert!(observed.revoked);
    assert_eq!(observed.state, Lookup::Running(target));
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn local_observation_wait_refuses_every_non_busy_error_without_retry() {
    use festerm_sessiond::host_control::ControlError;

    for error in [
        ControlError::Denied,
        ControlError::Revoked,
        ControlError::Unknown,
        ControlError::Stale,
        ControlError::RecipeConflict,
        ControlError::OperationConflict,
        ControlError::AlreadyExists,
        ControlError::Ended,
        ControlError::Cancelled,
        ControlError::Invalid,
        ControlError::Storage,
        ControlError::CommittedButNotPublished,
    ] {
        for initial_busy in [false, true] {
            let mut calls = 0;
            let observed = wait_for_local_observation(|| {
                calls += 1;
                if initial_busy && calls == 1 {
                    Err(ControlError::Busy)
                } else {
                    Err(error)
                }
            })
            .await;
            assert!(matches!(observed, Err(actual) if actual == error));
            assert_eq!(calls, if initial_busy { 2 } else { 1 });
        }
    }
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn local_observation_wait_exhaustion_remains_busy_not_absence() {
    use festerm_sessiond::host_control::ControlError;

    let start = tokio::time::Instant::now();
    let mut calls = 0;
    let observed = wait_for_local_observation(|| {
        calls += 1;
        Err(ControlError::Busy)
    })
    .await;
    assert!(matches!(observed, Err(ControlError::Busy)));
    assert!(calls > 1);
    assert_eq!(start.elapsed(), Duration::from_secs(8));
}

#[cfg(unix)]
async fn issued_request(
    control: &mut ControlClient<ClientConnection>,
    issued: &festerm_tunnel_client::host_control::IssuedControlOperation,
    request: Request,
) -> Response {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let response = control
                .request_issued(issued, request.clone(), &CancellationToken::new())
                .await
                .unwrap()
                .body;
            if matches!(
                response,
                Response::Refused {
                    reason: festerm_host_protocol::Refusal::Busy
                }
            ) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            } else {
                break response;
            }
        }
    })
    .await
    .unwrap()
}

#[cfg(unix)]
async fn create_remote(
    control: &mut ControlClient<ClientConnection>,
    creation: festerm_host_protocol::Creation,
) -> festerm_host_protocol::Target {
    let issued = control.issue_operation().unwrap();
    match issued_request(control, &issued, Request::Create { creation }).await {
        Response::Ensured { session, .. } => session.target,
        response => panic!("remote create failed: {response:?}"),
    }
}

#[cfg(unix)]
async fn terminal_output_until(
    terminal: &mut crate::host_terminal::TerminalHandle,
    expected: &[u8],
) -> Vec<u8> {
    tokio::time::timeout(Duration::from_secs(8), async {
        let mut output = Vec::new();
        loop {
            let frame = terminal.next_event().await.unwrap();
            if frame.kind() == crate::protocol::OUTPUT {
                output.extend_from_slice(frame.payload());
                assert!(output.len() <= festerm_host_protocol::MAX_BYTES_PER_CLIENT);
                if output
                    .windows(expected.len())
                    .any(|bytes| bytes == expected)
                {
                    break output;
                }
            }
        }
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn selected_host_signed_ssh_inventory_uses_the_authenticated_control_stream() {
    let mut fixture = Fixture::new();
    fixture.policy.capabilities.profiles = true;
    *fixture.source.0.lock().await = OwnerVerifier::from_protected_permissions(
        fixture.policy.clone(),
        &[fixture.key.public_key()],
    )
    .unwrap();
    let sessions =
        SessionControl::with_helper(&fixture.root, &std::env::current_exe().unwrap()).unwrap();
    let shared = festerm_host_protocol::LogicalSessionId::new();
    sessions
        .set_profile(
            shared.clone(),
            &OperationId::new().to_string(),
            "Lab shared",
            Default::default(),
            true,
        )
        .unwrap();
    sessions
        .set_profile(
            festerm_host_protocol::LogicalSessionId::new(),
            &OperationId::new().to_string(),
            "Lab private",
            Default::default(),
            false,
        )
        .unwrap();
    let (client, stream, ssh) = fixture.pair().await;
    let runtime = fixture.runtime.clone();
    let server =
        tokio::spawn(async move { runtime.serve_stream(stream, CancellationToken::new()).await });
    let (client, permit) = fixture.authenticate(client, StreamRole::Control).await;
    let binding = Binding::new(
        fixture.approved.host.host.clone(),
        fixture.approved.account.clone(),
        "selected-host-fixture".into(),
    )
    .unwrap();
    let mut client = ControlClient::on_authenticated_stream(client, binding, permit);
    let inventory = crate::host_client::inventory_authenticated(
        &mut client,
        OperationId::new(),
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(inventory.capabilities.inventory);
    assert!(!inventory.capabilities.create && !inventory.capabilities.ensure);
    assert!(inventory.sessions.is_empty() && inventory.unknown.is_empty());
    assert!(inventory.capabilities.profiles);
    assert_eq!(inventory.profiles.len(), 1);
    assert_eq!(inventory.profiles[0].logical, shared);
    assert_eq!(inventory.profiles[0].name, "Lab shared");
    drop(client);
    assert!(server.await.unwrap().is_err());
    ssh.abort();
    let _ = ssh.await;
}

#[tokio::test]
async fn authenticated_runtime_routes_actual_ssh_control_and_rechecks_revocation() {
    let fixture = Fixture::new();
    let (client, stream, ssh) = fixture.pair().await;
    let runtime = fixture.runtime.clone();
    let server =
        tokio::spawn(async move { runtime.serve_stream(stream, CancellationToken::new()).await });
    let original = client.owner_channel_binding().unwrap().clone();
    client._session.rekey_soon().await.unwrap();
    let (client, permit) = fixture.authenticate(client, StreamRole::Control).await;
    assert_eq!(client.owner_channel_binding().unwrap(), &original);
    let binding = Binding::new(
        fixture.approved.host.host.clone(),
        fixture.approved.account.clone(),
        "runtime-test".into(),
    )
    .unwrap();
    let mut client = ControlClient::on_authenticated_stream(client, binding, permit);
    let cancel = CancellationToken::new();
    let caps = client.handshake(&cancel).await.unwrap();
    assert!(caps.inventory);
    assert!(caps.attach && caps.detach);
    assert!(!caps.ensure && !caps.create);
    let inventory = client
        .request(OperationId::new(), Request::List { cursor: None }, &cancel)
        .await
        .unwrap();
    let Response::Inventory { page } = inventory.body else {
        panic!("inventory")
    };
    assert!(page.sessions.is_empty());
    let mut revoked = fixture.policy.clone();
    revoked.remote_access = false;
    revoked.host_epoch = Epoch::new(2).unwrap();
    *fixture.source.0.lock().await =
        OwnerVerifier::from_protected_permissions(revoked, &[fixture.key.public_key()]).unwrap();
    assert!(client
        .request(OperationId::new(), Request::List { cursor: None }, &cancel)
        .await
        .is_err());
    assert!(server.await.unwrap().is_err());
    drop(client);
    ssh.abort();
    let _ = ssh.await;
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires explicitly built owned native helper and fixture child"]
async fn native_authenticated_runtime_routes_two_ssh_terminals_without_cross_session_input() {
    use crate::host_control::tests::native_routes::NativeFixture;
    use festerm_host_protocol::{AttachmentId, IssuedOperation, Refusal, Target};
    use festerm_sessiond::{host_control::ControlError, private_storage as storage};
    use std::path::Path;
    use std::sync::atomic::AtomicBool;

    async fn complete_inventory(
        control: &mut ControlClient<ClientConnection>,
        targets: &[Target],
        cancel: &CancellationToken,
    ) -> festerm_host_protocol::InventoryPage {
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                match control
                    .request(OperationId::new(), Request::List { cursor: None }, cancel)
                    .await
                    .expect("independent inventory stream failed")
                    .body
                {
                    Response::Inventory { page } => {
                        assert_eq!(
                            page.sessions.len() + page.unknown.len(),
                            targets.len(),
                            "native terminal inventory lost or duplicated a target"
                        );
                        assert!(targets.iter().all(|target| {
                            page.sessions
                                .iter()
                                .any(|session| &session.target == target)
                                || page.unknown.contains(target)
                        }));
                        if page.unknown.is_empty() {
                            return page;
                        }
                    }
                    Response::Refused {
                        // Only List is repeated: uncertainty is not absence,
                        // and a fresh read must still prove every exact target.
                        reason: Refusal::Busy | Refusal::OutcomeUncertain,
                    } => {}
                    response => panic!("independent inventory failed: {response:?}"),
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("exact native inventory targets remained uncertain")
    }

    let fixture = Fixture::new();
    let mut native = NativeFixture::new(true);
    native.policy = fixture.policy.clone();
    let sessions = native.control();
    let epoch = sessions
        .issuance_epoch(&fixture.policy.principal, |_| Ok::<_, ControlError>(()))
        .unwrap();
    let mut targets = Vec::new();
    for label in ["A", "B"] {
        let mut creation = native.creation();
        creation.name = Some(format!("owned routing fixture {label}"));
        creation.recipe.args = vec![
            format!("emit:ready-{label}"),
            "read-line".into(),
            format!("echo:{label}"),
            "spin".into(),
        ];
        let operation = IssuedOperation::new(epoch);
        let created = tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                match sessions.ensure(
                    &fixture.policy.principal,
                    &operation,
                    &creation,
                    false,
                    &AtomicBool::new(false),
                    |_| {
                        fixture
                            .source
                            .current_policy()
                            .map_err(|_| ControlError::Denied)
                    },
                ) {
                    Err(ControlError::Busy) => {
                        tokio::time::sleep(Duration::from_millis(25)).await;
                    }
                    result => break result,
                }
            }
        })
        .await
        .expect("native session ensure remained busy")
        .unwrap();
        targets.push(created.summary.target);
    }
    let runtime = Arc::new(HostRuntime::new(sessions, fixture.source.clone()));
    let (client, stream, control_ssh) = fixture.pair().await;
    let control_runtime = runtime.clone();
    let control_server = tokio::spawn(async move {
        control_runtime
            .serve_stream(stream, CancellationToken::new())
            .await
    });
    let (client, permit) = fixture.authenticate(client, StreamRole::Control).await;
    let binding = Binding::new(
        fixture.approved.host.host.clone(),
        fixture.approved.account.clone(),
        "owned-native-runtime".into(),
    )
    .unwrap();
    let mut control = ControlClient::on_authenticated_stream(client, binding.clone(), permit);
    let cancel = CancellationToken::new();
    assert!(control.handshake(&cancel).await.unwrap().inventory);
    let page = complete_inventory(&mut control, &targets, &cancel).await;
    assert_eq!(page.sessions.len(), 2);
    assert!(page.sessions.iter().all(|session| !session.attached));

    let mut live = Vec::new();
    let mut frontends = Vec::new();
    let mut servers = Vec::new();
    let mut connections = Vec::new();
    for target in &targets {
        let scope = crate::host_client::Scope {
            binding: binding.clone(),
            request: OperationId::new(),
            generation: 1,
        };
        let attachment = AttachmentId::new();
        let directory = storage::private_directory(&native.root, false).unwrap();
        let lease_lock = storage::open_private_file(
            &directory,
            Path::new(&format!("host-daemon-{}.lock", target.generation.get())),
            false,
        )
        .unwrap();
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                match fs2::FileExt::try_lock_exclusive(&lease_lock) {
                    Ok(()) => break,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                    Err(error) => panic!("owned terminal lease lock failed: {error}"),
                }
            }
        })
        .await
        .expect("owned terminal lease lock did not become available");
        let mut contention = Some(lease_lock);
        let (presented, handle) = tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                let (client, stream, ssh) = fixture.pair().await;
                let runtime = runtime.clone();
                let server = tokio::spawn(async move {
                    let result = runtime.serve_stream(stream, CancellationToken::new()).await;
                    if let Err(error) = result {
                        eprintln!(
                            "native terminal stream failure={}",
                            native_stream_failure_code(error)
                        );
                    }
                    result
                });
                let (client, permit) = fixture.authenticate(client, StreamRole::Terminal).await;
                let (events, receiver) = flume::bounded(2);
                let worker_scope = scope.clone();
                let worker_cancel = cancel.clone();
                let selection = (target.clone(), attachment.clone());
                let worker = tokio::spawn(async move {
                    crate::host_client::attach_reserved_authenticated(
                        client,
                        permit,
                        &worker_scope,
                        selection,
                        &worker_cancel,
                        &events,
                        &(Arc::new(|| {}) as Arc<dyn Fn() + Send + Sync>),
                    )
                    .await
                });
                let completion = match receiver.recv_async().await {
                    Ok(completion) => completion,
                    Err(_) => match worker.await.expect("native terminal worker panicked") {
                        Err(
                            crate::host_client::Failure::Control(Error::Refused(Refusal::Busy))
                            | crate::host_client::Failure::Attachment {
                                stage:
                                    crate::host_client::AttachStage::Capabilities
                                    | crate::host_client::AttachStage::Snapshot,
                                error: Error::Refused(Refusal::Busy),
                            },
                        ) => {
                            assert!(matches!(
                                server.await.unwrap(),
                                Err(Error::Refused(Refusal::Busy))
                            ));
                            ssh.abort();
                            let _ = ssh.await;
                            drop(contention.take());
                            tokio::time::sleep(Duration::from_millis(25)).await;
                            continue;
                        }
                        Err(error) => {
                            panic!("native terminal stage=before-snapshot failure={error:?}")
                        }
                        Ok(_) => panic!("native terminal worker completed without a snapshot"),
                    },
                };
                assert!(
                    contention.is_none(),
                    "contended admission published a snapshot"
                );
                assert_eq!(completion.scope, scope);
                let crate::host_client::Outcome::Snapshot(adoption) = completion.outcome else {
                    panic!("frontend snapshot must precede Attached")
                };
                let mut presented =
                    festerm_core::Terminal::new(festerm_core::Dimensions::new(80, 24).unwrap())
                        .unwrap();
                adoption.adopt_into(&scope, &mut presented).unwrap();
                let crate::host_client::Outcome::Attached(handle) = worker.await.unwrap().unwrap()
                else {
                    panic!("actual host activation must confirm attachment")
                };
                servers.push(server);
                connections.push(ssh);
                break (presented, handle);
            }
        })
        .await
        .expect("same-target native terminal admission remained busy");
        frontends.push(presented);
        live.push(handle);
    }
    live[0].input(b"alpha\n").unwrap();
    live[1].input(b"beta\n").unwrap();
    for (index, expected, foreign) in [
        (0, b"A:alpha".as_slice(), b"beta".as_slice()),
        (1, b"B:beta".as_slice(), b"alpha".as_slice()),
    ] {
        let observed = tokio::time::timeout(Duration::from_secs(8), async {
            let mut observed = Vec::new();
            loop {
                let frame = live[index].next_event().await.unwrap();
                if frame.kind() == crate::protocol::OUTPUT {
                    frontends[index].ingest(frame.payload());
                    observed.extend_from_slice(frame.payload());
                    assert!(observed.len() <= festerm_host_protocol::MAX_BYTES_PER_CLIENT);
                    if observed
                        .windows(expected.len())
                        .any(|bytes| bytes == expected)
                    {
                        break observed;
                    }
                }
            }
        })
        .await
        .unwrap();
        assert!(!observed
            .windows(foreign.len())
            .any(|bytes| bytes == foreign));
        let text = frontends[index].text_snapshot();
        assert!(text.text().contains(std::str::from_utf8(expected).unwrap()));
        assert!(!text.text().contains(std::str::from_utf8(foreign).unwrap()));
    }
    let page = complete_inventory(&mut control, &targets, &cancel).await;
    assert_eq!(page.sessions.len(), 2);
    assert!(page.sessions.iter().all(|session| session.attached));
    for terminal in &mut live {
        let operation = terminal.request_detach().unwrap();
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                let frame = terminal.next_event().await.unwrap();
                if frame.kind() == crate::host_terminal::HOST_REPLY {
                    let response: Envelope<Response> =
                        festerm_host_protocol::decode(frame.payload()).unwrap();
                    assert_eq!(response.operation, operation);
                    assert!(matches!(response.body, Response::Detached { .. }));
                    break;
                }
            }
        })
        .await
        .unwrap();
    }
    drop(live);
    for server in servers {
        assert!(server.await.unwrap().is_ok());
    }
    assert_eq!(
        festerm_sessiond::list_running_sessions_in(&native.root)
            .unwrap()
            .len(),
        2
    );
    drop(control);
    assert!(control_server.await.unwrap().is_err());
    connections.push(control_ssh);
    for ssh in connections {
        ssh.abort();
        let _ = ssh.await;
    }
    // NativeFixture ends only these exact owned sessions and waits for their
    // recorded processes before removing its protected reconciliation state.
    drop(native);
}

#[tokio::test]
async fn authenticated_runtime_terminal_role_uses_separate_bounded_framing() {
    let fixture = Fixture::new();
    let (client, stream, ssh) = fixture.pair().await;
    let runtime = fixture.runtime.clone();
    let server =
        tokio::spawn(async move { runtime.serve_stream(stream, CancellationToken::new()).await });
    let (mut client, permit) = fixture.authenticate(client, StreamRole::Terminal).await;
    let request = Envelope::new(
        fixture.approved.host.host.clone(),
        OperationId::new(),
        Request::Capabilities {},
    );
    crate::host_terminal::write_contract(
        &mut client,
        &permit,
        crate::host_terminal::HOST_REQUEST,
        &request,
    )
    .await
    .unwrap();
    let frame = crate::host_terminal::read_frame(&mut client, &permit, false)
        .await
        .unwrap();
    assert_eq!(frame.kind(), crate::host_terminal::HOST_REPLY);
    let reply: Envelope<Response> = festerm_host_protocol::decode(frame.payload()).unwrap();
    reply.validate_for(&request).unwrap();
    let Response::Capabilities { capabilities } = reply.body else {
        panic!("terminal capabilities")
    };
    assert!(capabilities.attach && capabilities.detach);
    assert!(!capabilities.inventory && !capabilities.ensure && !capabilities.create);
    drop(frame);
    drop(client);
    assert!(server.await.unwrap().is_err());
    ssh.abort();
    let _ = ssh.await;
}

#[cfg(unix)]
async fn client_end_after_fixture_contention(
    fixture: &mut NativeRuntimeFixture,
    end: &Arc<crate::host_client::EndIntent>,
    mut on_busy: impl FnMut(),
) -> crate::host_client::Outcome {
    use crate::host_client::{Failure, Outcome};
    use festerm_host_protocol::Refusal;

    // A fresh native daemon can temporarily hold its generation lease.
    // Only a typed Busy with this exact owned lease still unstopped permits
    // a fixture retry. Busy can also follow a stop; that remains a failure.
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let outcome = client_end_worker(fixture, end.clone()).await;
            if !matches!(
                outcome,
                Outcome::Failed(Failure::Control(Error::Refused(Refusal::Busy)))
            ) {
                return outcome;
            }
            assert!(!end.is_resolved());
            assert_eq!(
                fixture.lease(end.target())["stopped"].as_bool(),
                Some(false),
                "Busy requires an unstopped exact lease before retry"
            );
            on_busy();
            let server = fixture.servers.pop().unwrap();
            server.abort();
            let _ = server.await;
            let ssh = fixture.connections.pop().unwrap();
            ssh.abort();
            let _ = ssh.await;
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("exact native End remained busy within the fixture deadline")
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires explicitly built owned native helper and fixture child"]
async fn native_authenticated_runtime_end_confirms_original_exact_gone_generation() {
    let mut fixture = NativeRuntimeFixture::new();
    let mut control = fixture.control().await;
    let issued = control.issue_operation().unwrap();
    let creation = fixture.native.creation();
    let Response::Ensured { session, .. } =
        issued_request(&mut control, &issued, Request::Create { creation }).await
    else {
        panic!("native creation must bind an exact generation");
    };
    let target = session.target;
    let context = fixture.client_context();
    let end = Arc::new(crate::host_client::EndIntent::new(&context, target.clone()));
    let original = end.operation().clone();
    let first_end = client_end_after_fixture_contention(&mut fixture, &end, || {}).await;
    assert!(
        matches!(&first_end, crate::host_client::Outcome::Ended { target: ended } if ended == &target),
        "one confirmed End must observe this exact generation gone: outcome={} issued={} resolved={}",
        native_end_outcome_diagnostic(&first_end, &target),
        end.is_issued(),
        end.is_resolved(),
    );
    assert_eq!(end.operation(), &original);
    assert!(end.is_resolved());
    assert!(
        festerm_sessiond::list_running_sessions_in(&fixture.native.root)
            .unwrap()
            .is_empty()
    );
    drop(control);
    fixture.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires explicitly built owned native helper and fixture child"]
async fn native_authenticated_runtime_end_refuses_busy_before_stopping_generation() {
    use crate::host_client::Outcome;
    use festerm_sessiond::private_storage;

    let mut fixture = NativeRuntimeFixture::new();
    let mut control = fixture.control().await;
    let issued = control.issue_operation().unwrap();
    let creation = fixture.native.creation();
    let Response::Ensured { session, .. } =
        issued_request(&mut control, &issued, Request::Create { creation }).await
    else {
        panic!("native creation must bind an exact generation");
    };
    let target = session.target;
    let context = fixture.client_context();
    let end = Arc::new(crate::host_client::EndIntent::new(&context, target.clone()));
    let original = end.operation().clone();

    let directory = private_storage::private_directory(&fixture.native.root, false).unwrap();
    let lock = private_storage::open_private_file(
        &directory,
        std::path::Path::new(&format!("host-daemon-{}.lock", target.generation.get())),
        false,
    )
    .unwrap();
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            match fs2::FileExt::try_lock_exclusive(&lock) {
                Ok(()) => break,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                Err(error) => panic!("exact generation lease failed: {error}"),
            }
        }
    })
    .await
    .expect("could not arrange exact generation lease contention");
    let mut held_lease = Some(lock);
    let mut refused = 0;
    let confirmed = client_end_after_fixture_contention(&mut fixture, &end, || {
        assert!(end.is_issued() && !end.is_resolved());
        assert_eq!(end.operation(), &original);
        refused += 1;
        drop(held_lease.take());
    })
    .await;
    assert!(
        refused > 0,
        "held generation lease must refuse End before its effect"
    );
    assert!(
        matches!(&confirmed, Outcome::Ended { target: ended } if ended == &target),
        "same original End must confirm its exact gone generation: outcome={}",
        native_end_outcome_diagnostic(&confirmed, &target),
    );
    assert_eq!(end.operation(), &original);
    assert!(end.is_resolved());
    drop(control);
    fixture.shutdown().await;
}

#[cfg(all(unix, feature = "testing"))]
#[tokio::test]
#[ignore = "requires explicitly built owned native helper and fixture child"]
async fn native_protected_original_end_reopens_and_settles_exact_generation() {
    use crate::host_client::{
        self,
        originals::{testing, RecoveredIntent},
        CreationIntent, CreationMode, EndIntent, Outcome,
    };
    use festerm_host_protocol::{GenerationId, Refusal, Target};

    let mut fixture = NativeRuntimeFixture::new();
    fixture.auth.approved.account = "github:7".into();
    let (receipt, resolved, store) = testing::memory_fixture_with_store(
        &fixture.auth.root,
        fixture.client_context(),
        fixture.auth.vault.clone(),
    )
    .unwrap();
    fixture.auth.key = Arc::new(
        ClientOwnerKey::open(
            fixture.auth.vault.as_ref(),
            receipt.reference(),
            &fixture.auth.approved,
        )
        .unwrap(),
    );
    assert_eq!(fixture.auth.key.public_key(), receipt.public_key());
    *fixture.auth.source.0.lock().await = OwnerVerifier::from_protected_permissions(
        fixture.auth.policy.clone(),
        &[fixture.auth.key.public_key()],
    )
    .unwrap();
    let context = host_client::ApprovedContext::from_protected_approval(
        fixture.auth.approved.clone(),
        receipt.reference(),
        resolved.endpoint,
        resolved.binding.port,
        resolved.connect_token,
        fixture.binding(),
    )
    .unwrap();
    let creation = Arc::new(
        CreationIntent::new(&context, CreationMode::Create, fixture.native.creation()).unwrap(),
    );
    creation
        .protect_original(store.clone(), "owned native creation review".into())
        .unwrap();
    let mut control = fixture.control().await;
    let Outcome::Created(created) = host_client::create_authenticated(
        &mut control,
        creation.clone(),
        &CancellationToken::new(),
    )
    .await
    .unwrap() else {
        panic!("one protected Create must return its actual helper generation")
    };
    let target = created.session().target.clone();
    let issued = creation.issued_operation().unwrap();
    assert_eq!(creation.confirmed_target().as_ref(), Some(&target));
    drop(created);
    drop(control);
    drop(creation);
    let (store, mut recovered) = testing::reopen(&store, &context).unwrap();
    assert_eq!(recovered.len(), 1);
    let RecoveredIntent::Creation(creation) = recovered.remove(0).intent else {
        panic!("protected creation purpose must survive reopen")
    };
    assert_eq!(creation.issued_operation().as_ref(), Some(&issued));
    let mut control = fixture.control().await;
    let capabilities = control.handshake(&CancellationToken::new()).await.unwrap();
    assert_eq!(capabilities.issuance_epoch, Some(issued.epoch));
    let Outcome::Created(reconciled) = host_client::create_authenticated(
        &mut control,
        creation.clone(),
        &CancellationToken::new(),
    )
    .await
    .unwrap() else {
        panic!("fresh authenticated reopener must reconcile only the original Create")
    };
    assert_eq!(reconciled.session().target, target);
    assert_eq!(creation.issued_operation().as_ref(), Some(&issued));
    assert_eq!(
        festerm_sessiond::list_running_sessions_in(&fixture.native.root)
            .unwrap()
            .len(),
        1,
        "original replay must not launch a duplicate PTY"
    );
    drop(reconciled);
    let wrong = Arc::new(EndIntent::new(
        &context,
        Target {
            logical: target.logical.clone(),
            generation: GenerationId::new(target.generation.get() + 1).unwrap(),
        },
    ));
    wrong
        .protect_original(store.clone(), "owned wrong-generation End review".into())
        .unwrap();
    assert!(matches!(
        client_end_worker(&mut fixture, wrong.clone()).await,
        Outcome::Failed(host_client::Failure::Control(
            festerm_tunnel_client::host_control::Error::Refused(Refusal::Stale)
        ))
    ));
    let end = Arc::new(EndIntent::new(&context, target.clone()));
    end.protect_original(store.clone(), "owned exact End review".into())
        .unwrap();
    let original_end = end.operation().clone();
    // Deliberately unavailable protected observation must retain the original.
    // A missing daemon lease also fails closed; no native-effect attribution is
    // inferred from this fixture's failed first confirmation.
    let lease = fixture
        .native
        .root
        .join(format!("host-daemon-{}.json", target.generation.get()));
    let held = lease.with_extension("protected-original-held");
    let lease_bytes = std::fs::read(&lease).unwrap();
    std::fs::rename(&lease, &held).unwrap();
    let first_end = client_end_worker(&mut fixture, end.clone()).await;
    std::fs::rename(&held, &lease).unwrap();
    assert!(matches!(
        first_end,
        Outcome::Failed(host_client::Failure::Control(
            festerm_tunnel_client::host_control::Error::Refused(Refusal::Unknown)
        ))
    ));
    assert!(end.is_issued() && !end.is_resolved());
    drop(end);
    let (store, recovered) = testing::reopen(&store, &context).unwrap();
    assert_eq!(
        recovered.len(),
        3,
        "unconfirmed End must retain creation and both End originals"
    );
    let end = recovered
        .into_iter()
        .find_map(|original| match original.intent {
            RecoveredIntent::End(end) if end.operation() == &original_end => Some(end),
            _ => None,
        })
        .unwrap();
    assert!(end.is_issued() && !end.is_resolved());
    std::fs::rename(&lease, &held).unwrap();
    let unknown = client_end_worker(&mut fixture, end.clone()).await;
    std::fs::rename(&held, &lease).unwrap();
    assert_eq!(std::fs::read(&lease).unwrap(), lease_bytes);
    assert!(matches!(
        unknown,
        Outcome::Failed(host_client::Failure::Control(
            festerm_tunnel_client::host_control::Error::Refused(Refusal::Unknown)
        ))
    ));
    assert_eq!(end.operation(), &original_end);
    assert!(!end.is_resolved());
    let (store, retained) = testing::reopen(&store, &context).unwrap();
    assert_eq!(
        retained.len(),
        3,
        "Unknown cannot prune either exact original"
    );
    drop(retained);
    assert!(matches!(
        client_end_worker(&mut fixture, end.clone()).await,
        Outcome::Ended { target: ended } if ended == target
    ));
    assert_eq!(end.operation(), &original_end);
    assert!(end.definitively_settles(&creation));
    let (_, remaining) = testing::reopen(&store, &context).unwrap();
    assert_eq!(remaining.len(), 1);
    assert!(
        matches!(&remaining[0].intent, RecoveredIntent::End(retained)
        if retained.operation() == wrong.operation() && retained.target() == wrong.target()
            && !retained.is_resolved())
    );
    assert!(
        festerm_sessiond::list_running_sessions_in(&fixture.native.root)
            .unwrap()
            .is_empty()
    );
    drop(control);
    fixture.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires explicitly built owned native helper and fixture child"]
async fn native_authenticated_runtime_creation_retains_issuer_and_exact_end_authority() {
    use festerm_host_protocol::{EnsureDisposition, Refusal};

    let mut fixture = NativeRuntimeFixture::new();
    let mut control = fixture.control().await;
    let creation = fixture.native.creation();
    let issued = control.issue_operation().unwrap();
    assert!(control
        .request(
            OperationId::new(),
            Request::Create {
                creation: creation.clone(),
            },
            &CancellationToken::new(),
        )
        .await
        .is_err());
    assert!(
        festerm_sessiond::list_running_sessions_in(&fixture.native.root)
            .unwrap()
            .is_empty()
    );
    let created = issued_request(
        &mut control,
        &issued,
        Request::Create {
            creation: creation.clone(),
        },
    )
    .await;
    let Response::Ensured { session, .. } = created else {
        panic!("remote create: {created:?}")
    };
    let target = session.target;
    let Response::Ensured { session, .. } = issued_request(
        &mut control,
        &issued,
        Request::Create {
            creation: creation.clone(),
        },
    )
    .await
    else {
        panic!("unchanged issued retry must resolve the committed generation")
    };
    assert_eq!(session.target, target);
    let resume = control.issue_operation().unwrap();
    assert!(matches!(
        issued_request(
            &mut control,
            &resume,
            Request::Ensure {
                creation: creation.clone(),
            },
        )
        .await,
        Response::Ensured {
            disposition: EnsureDisposition::Resumed,
            ..
        }
    ));
    assert_eq!(
        festerm_sessiond::list_running_sessions_in(&fixture.native.root)
            .unwrap()
            .len(),
        1
    );
    let mut stale = target.clone();
    stale.generation =
        festerm_host_protocol::GenerationId::new(target.generation.get() + 1).unwrap();
    let context = fixture.client_context();
    let stale = Arc::new(crate::host_client::EndIntent::new(&context, stale));
    assert!(matches!(
        client_end_worker(&mut fixture, stale.clone()).await,
        crate::host_client::Outcome::Failed(crate::host_client::Failure::Control(
            festerm_tunnel_client::host_control::Error::Refused(Refusal::Stale)
        ))
    ));
    assert!(stale.is_issued() && !stale.is_resolved());
    let end = Arc::new(crate::host_client::EndIntent::new(&context, target.clone()));
    let original_end = end.operation().clone();
    let actual = client_end_worker(&mut fixture, end.clone()).await;
    assert!(
        matches!(&actual, crate::host_client::Outcome::Ended { target: ended } if ended == &target),
        "native End stage=initial-worker-completion actual={} issued={} resolved={} operation_unchanged={}",
        native_end_outcome_diagnostic(&actual, &target),
        end.is_issued(),
        end.is_resolved(),
        end.operation() == &original_end,
    );
    assert!(
        end.is_issued() && end.is_resolved(),
        "one End confirms only its observed exact gone generation"
    );
    assert_eq!(end.operation(), &original_end);
    tokio::time::timeout(Duration::from_secs(8), async {
        while !festerm_sessiond::list_running_sessions_in(&fixture.native.root)
            .unwrap()
            .is_empty()
        {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let response = control
                .request(
                    OperationId::new(),
                    Request::Lookup {
                        logical: target.logical.clone(),
                    },
                    &CancellationToken::new(),
                )
                .await
                .unwrap();
            if matches!(
                response.body,
                Response::Lookup {
                    result: festerm_host_protocol::LookupResult::Absent { .. }
                }
            ) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    let recreate = control.issue_operation().unwrap();
    let response = issued_request(
        &mut control,
        &recreate,
        Request::Ensure {
            creation: creation.clone(),
        },
    )
    .await;
    let Response::Ensured { session, .. } = response else {
        panic!("known native absence must permit explicit unchanged ensure: {response:?}")
    };
    assert_eq!(session.target.logical, target.logical);
    assert_ne!(session.target.generation, target.generation);
    // A resolved original is refused before handshake or another End RPC.
    let (stream, mut peer) = tokio::io::duplex(1024);
    let permit = ConnectionPermit::reserve(&Budgets::default()).unwrap();
    let mut client = ControlClient::on_authenticated_stream(stream, fixture.binding(), permit);
    assert!(matches!(
        crate::host_client::end_authenticated(&mut client, end.clone(), &CancellationToken::new())
            .await,
        Err(crate::host_client::Failure::Control(
            festerm_tunnel_client::host_control::Error::Contract(
                festerm_host_protocol::ContractError::Stale
            )
        ))
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(25), peer.read_u8())
            .await
            .is_err()
    );
    assert_eq!(end.operation(), &original_end);
    assert!(end.is_resolved());
    // Separately review the old generation afresh: the real server must refuse
    // it as Stale and leave the replacement generation untouched.
    let old_target = Arc::new(crate::host_client::EndIntent::new(&context, target.clone()));
    assert_ne!(old_target.operation(), &original_end);
    assert!(matches!(
        client_end_worker(&mut fixture, old_target.clone()).await,
        crate::host_client::Outcome::Failed(crate::host_client::Failure::Control(
            festerm_tunnel_client::host_control::Error::Refused(Refusal::Stale)
        ))
    ));
    assert!(old_target.is_issued() && !old_target.is_resolved());
    assert_eq!(
        festerm_sessiond::list_running_sessions_in(&fixture.native.root)
            .unwrap()
            .len(),
        1,
        "neither the resolved original nor an old-generation End stops the replacement"
    );
    drop(control);
    fixture.auth.policy.capabilities.creation_allowed = false;
    fixture.auth.policy.grant_epoch = fixture.auth.policy.grant_epoch.next().unwrap();
    *fixture.auth.source.0.lock().await = OwnerVerifier::from_protected_permissions(
        fixture.auth.policy.clone(),
        &[fixture.auth.key.public_key()],
    )
    .unwrap();
    let mut control = fixture.control().await;
    let resume = control.issue_operation().unwrap();
    assert!(matches!(
        issued_request(&mut control, &resume, Request::Ensure { creation }).await,
        Response::Ensured {
            disposition: EnsureDisposition::Resumed,
            ..
        }
    ));
    let virgin = fixture.native.creation();
    for request in [
        Request::Create {
            creation: virgin.clone(),
        },
        Request::Ensure { creation: virgin },
    ] {
        let denied = control.issue_operation().unwrap();
        assert!(matches!(
            issued_request(&mut control, &denied, request).await,
            Response::Refused {
                reason: Refusal::Denied
            }
        ));
    }
    assert_eq!(
        festerm_sessiond::list_running_sessions_in(&fixture.native.root)
            .unwrap()
            .len(),
        1,
        "creation-disabled resume must not authorize virgin execution"
    );
    drop(control);
    fixture.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires explicitly built owned native helper and fixture child"]
async fn native_authenticated_runtime_takeover_waits_for_adoption_and_fences_old_generation() {
    use festerm_host_protocol::{AttachmentId, GenerationId, Refusal};

    let mut fixture = NativeRuntimeFixture::new();
    let mut control = fixture.control().await;
    let mut creation = fixture.native.creation();
    creation.recipe.args = vec![
        "read-line".into(),
        "echo:old-writer".into(),
        "read-line".into(),
        "echo:new-writer".into(),
        "spin".into(),
    ];
    let attachment = creation.attachment.clone();
    let target = create_remote(&mut control, creation).await;
    let mut pending = fixture.pending(target.clone(), attachment, false).await;
    pending.take_snapshot().unwrap();
    let mut old = pending
        .adopt(&CancellationToken::new())
        .await
        .unwrap()
        .spawn()
        .unwrap();
    // This probe qualifies generation refusal, not cross-connection policy-lock
    // contention. The live writer keeps its original policy source; an exact
    // independently verified static copy prevents its brief reads from turning
    // this stale-generation probe into a legitimate Busy refusal.
    let stale_runtime = Arc::new(HostRuntime::new(
        fixture.native.control(),
        independent_static_policy(&fixture.auth),
    ));
    let (client, permit) = fixture
        .stream_on_runtime(StreamRole::Terminal, stale_runtime)
        .await;
    let mut stale = target.clone();
    stale.generation = GenerationId::new(target.generation.get() + 1).unwrap();
    let stale_result = crate::host_terminal::establish(
        client,
        permit,
        fixture.binding(),
        OperationId::new(),
        stale,
        AttachmentId::new(),
        false,
        &CancellationToken::new(),
    )
    .await;
    let Err(observed) = stale_result else {
        panic!("stale generation unexpectedly admitted")
    };
    assert!(
        matches!(&observed, Error::Refused(Refusal::Stale)),
        "stale generation refusal: {observed:?}"
    );
    let mut candidate = fixture.pending(target, AttachmentId::new(), true).await;
    candidate.take_snapshot().unwrap();
    old.input(b"before-adoption\n").unwrap();
    terminal_output_until(&mut old, b"old-writer:before-adoption").await;
    let mut current = candidate
        .adopt(&CancellationToken::new())
        .await
        .unwrap()
        .spawn()
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        while old.next_event().await.is_ok() {}
    })
    .await
    .unwrap();
    assert!(old.input(b"must-not-replay\n").is_err());
    current.input(b"after-adoption\n").unwrap();
    let output = terminal_output_until(&mut current, b"new-writer:after-adoption").await;
    assert!(!output
        .windows(b"must-not-replay".len())
        .any(|bytes| bytes == b"must-not-replay"));
    drop((old, current, control));
    fixture.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires owned native helper and real 60-second heartbeat/grace deadlines"]
async fn native_authenticated_runtime_temporary_heartbeat_and_transport_loss_are_daemon_owned() {
    let mut fixture = NativeRuntimeFixture::new();
    let mut control = fixture.control().await;
    let mut creation = fixture.native.creation();
    creation.lifetime = festerm_host_protocol::Lifetime::Temporary {
        reconnect_grace_seconds: 60,
    };
    let attachment = creation.attachment.clone();
    let target = create_remote(&mut control, creation).await;
    let mut pending = fixture.pending(target.clone(), attachment, false).await;
    assert!(fixture.lease(&target)["pending"].is_object());
    pending.take_snapshot().unwrap();
    let terminal = pending
        .adopt(&CancellationToken::new())
        .await
        .unwrap()
        .spawn()
        .unwrap();
    assert!(terminal.binding().lease.is_some());
    let initial = fixture.lease(&target);
    assert_eq!(initial["connected"], true);
    assert!(initial["pending"].is_null());
    let initial_deadline = initial["deadline_ms"].as_u64().unwrap();
    tokio::time::sleep(Duration::from_secs(65)).await;
    let renewed = fixture.lease(&target);
    assert_eq!(renewed["connected"], true);
    assert!(renewed["deadline_ms"].as_u64().unwrap() > initial_deadline + 40_000);
    assert_eq!(
        festerm_sessiond::list_running_sessions_in(&fixture.native.root)
            .unwrap()
            .len(),
        1
    );
    let held_policy = fixture.auth.source.0.clone().lock_owned().await;
    drop(terminal);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(fixture.lease(&target)["connected"], true);
    drop(held_policy);
    tokio::time::timeout(Duration::from_secs(5), async {
        while fixture.lease(&target)["connected"] != false {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    let lost = fixture.lease(&target);
    assert_eq!(lost["stopped"], false);
    assert_eq!(lost["temporary"], renewed["temporary"]);
    assert_eq!(lost["writer_epoch"], renewed["writer_epoch"]);
    assert_eq!(
        festerm_sessiond::list_running_sessions_in(&fixture.native.root)
            .unwrap()
            .len(),
        1,
        "transport loss must preserve the real reconnect grace"
    );
    tokio::time::timeout(Duration::from_secs(65), async {
        while !festerm_sessiond::list_running_sessions_in(&fixture.native.root)
            .unwrap()
            .is_empty()
        {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    drop(control);
    fixture.shutdown().await;
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires explicitly built owned native helper and fixture child"]
async fn native_authenticated_runtime_live_policy_fences_actions_without_stopping_shells() {
    use festerm_session::{Session, SessionEvent, TerminalSize};

    for revocation in ["key", "host", "session"] {
        let mut fixture = NativeRuntimeFixture::new();
        let mut control = fixture.control().await;
        let mut creation = fixture.native.creation();
        creation.recipe.args = vec![
            "read-line".into(),
            "echo:forbidden-input".into(),
            // Keep the controlled child live through the policy/I/O assertions,
            // then exit through this same approved local attachment.
            "read-line".into(),
            "expect-line-suffix:fixture-cleanup".into(),
            "exit:0".into(),
        ];
        let attachment = creation.attachment.clone();
        let target = create_remote(&mut control, creation).await;
        let mut pending = fixture.pending(target.clone(), attachment, false).await;
        pending.take_snapshot().unwrap();
        let mut terminal = pending
            .adopt(&CancellationToken::new())
            .await
            .unwrap()
            .spawn()
            .unwrap();
        match revocation {
            "session" => fixture
                .native
                .control()
                .revoke_local(&fixture.auth.policy.principal, &target.logical)
                .unwrap(),
            _ => {
                let mut policy = fixture.auth.policy.clone();
                policy.grant_epoch = policy.grant_epoch.next().unwrap();
                if revocation == "host" {
                    policy.remote_access = false;
                }
                let keys = if revocation == "key" {
                    vec![crate::owner_auth::OwnerSigningKey::from_seed(&[29; 32]).public_key()]
                } else {
                    vec![fixture.auth.key.public_key()]
                };
                *fixture.auth.source.0.lock().await =
                    OwnerVerifier::from_protected_permissions(policy, &keys).unwrap();
            }
        }
        let _ = terminal.input(b"must-not-execute\n");
        tokio::time::timeout(Duration::from_secs(3), async {
            while let Ok(frame) = terminal.next_event().await {
                assert_ne!(frame.kind(), crate::protocol::OUTPUT);
            }
        })
        .await
        .unwrap();
        assert_eq!(
            festerm_sessiond::list_running_sessions_in(&fixture.native.root)
                .unwrap()
                .len(),
            1,
            "{revocation} must not stop a persistent daemon"
        );
        let local_control = fixture.native.control();
        let observed = wait_for_local_observation(|| {
            local_control.observe_local(&fixture.auth.policy.principal, &target)
        })
        .await
        .unwrap();
        assert_eq!(observed.target, target);
        assert_eq!(
            observed.state,
            festerm_sessiond::host_control::Lookup::Running(target.clone())
        );
        assert_eq!(observed.revoked, revocation == "session");
        // Persistent local unticketed attachment remains permitted. It is not
        // remote admission and cannot grant a new proof or temporary lease.
        let selected = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Some(selected) =
                    festerm_sessiond::list_unattached_sessions_in(&fixture.native.root)
                        .unwrap()
                        .into_iter()
                        .find(|session| session.created_at_unix_ms == target.generation.get())
                {
                    break selected;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let local = festerm_sessiond::PersistentSession::resume_discovered_in(
            &selected,
            &fixture.native.root,
            festerm_session::noop_session_event_notifier(),
        );
        assert!(local.is_ok(), "{revocation}: local persistent attachment");
        let local = local.unwrap();
        let snapshot = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Some(snapshot) = local.take_recovered_terminal_deferred() {
                    break snapshot;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert!(!snapshot.text_snapshot().text().contains("must-not-execute"));
        local.acknowledge_recovery_adoption();
        let size = TerminalSize::new(81, 25).unwrap();
        local.try_resize(size).unwrap();
        local.try_send_input(b"local-approved\n").unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            let mut observed = Vec::new();
            loop {
                match local.try_recv_event() {
                    Ok(SessionEvent::Output(bytes)) => {
                        observed.extend_from_slice(&bytes);
                        if observed.windows(b"forbidden-input:local-approved".len()).any(|bytes| bytes == b"forbidden-input:local-approved") {
                            assert!(!observed.windows(b"must-not-execute".len()).any(|bytes| bytes == b"must-not-execute"));
                            break;
                        }
                    }
                    Ok(SessionEvent::Lifecycle(state)) if state.is_terminal() => {
                        panic!("{revocation}: local writer activation failed: {state:?}");
                    }
                    _ => {}
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{revocation}: local activation timed out, lifecycle={:?}, lease={:?}, sessions={:?}", local.lifecycle(), fixture.lease(&target), festerm_sessiond::list_running_sessions_in(&fixture.native.root)));
        assert_eq!(
            festerm_sessiond::list_running_sessions_in(&fixture.native.root)
                .unwrap()
                .len(),
            1,
            "{revocation}: controlled child stays live through all assertions"
        );
        // Cleanup is ordinary exit of ONLY this fixture child, not a retry of
        // a mutating End whose Busy could have followed a partial commit.
        local.try_send_input(b"fixture-cleanup\n").unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                match local.try_recv_event() {
                    Ok(SessionEvent::Lifecycle(festerm_session::SessionLifecycle::Exited(
                        exit,
                    ))) => {
                        assert!(exit.success(), "{revocation}: controlled cleanup exit");
                        break;
                    }
                    Ok(_) | Err(festerm_session::SessionTryReceiveError::Empty) => {}
                    Err(error) => panic!("{revocation}: cleanup before exit: {error:?}"),
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("bounded controlled child cleanup exit");
        local.shutdown(Duration::from_secs(2)).unwrap();
        drop(local);
        tokio::time::timeout(Duration::from_secs(5), async {
            while !festerm_sessiond::list_running_sessions_in(&fixture.native.root)
                .unwrap()
                .is_empty()
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("controlled daemon deregisters after child exit");
        drop((terminal, control));
        fixture.shutdown().await;
    }
}

#[tokio::test]
async fn authenticated_runtime_rejects_proof_replayed_on_another_actual_ssh_channel() {
    let fixture = Fixture::new();
    let (mut a, stream_a, ssh_a) = fixture.pair().await;
    let (mut b, stream_b, ssh_b) = fixture.pair().await;
    let stop = CancellationToken::new();
    let runtime_a = fixture.runtime.clone();
    let cancel_a = stop.clone();
    let server_a = tokio::spawn(async move { runtime_a.serve_stream(stream_a, cancel_a).await });
    let budgets = Budgets::default();
    let frame = read_frame(&mut a, &budgets).await.unwrap();
    let Authentication::Challenge { challenge } = frame.decode().unwrap() else {
        panic!("challenge")
    };
    drop(frame);
    // Keep the first exchange pending without holding its policy lease. This
    // tests proof replay, not legitimate refusal of concurrent policy reads.
    let runtime_b = fixture.runtime.clone();
    let server_b = tokio::spawn(async move {
        runtime_b
            .serve_stream(stream_b, CancellationToken::new())
            .await
    });
    let proof = a
        .prove_owner_fixture(
            fixture.vault.as_ref(),
            &fixture.key,
            &fixture.approved,
            &challenge,
        )
        .unwrap();
    let frame = read_frame(&mut b, &budgets).await.unwrap();
    assert!(matches!(
        frame.decode().unwrap(),
        Authentication::Challenge { .. }
    ));
    drop(frame);
    write_frame(&mut b, &budgets, &Authentication::Proof { proof })
        .await
        .unwrap();
    let frame = read_frame(&mut b, &budgets).await.unwrap();
    assert!(matches!(frame.decode().unwrap(), Authentication::Denied {}));
    drop(frame);
    assert_eq!(
        server_b.await.unwrap(),
        Err(Error::Contract(ContractError::Denied))
    );
    stop.cancel();
    assert_eq!(server_a.await.unwrap(), Err(Error::Cancelled));
    drop((a, b));
    ssh_a.abort();
    ssh_b.abort();
    let _ = tokio::join!(ssh_a, ssh_b);
}

#[tokio::test]
async fn authenticated_runtime_bounds_proof_frames_and_client_admission() {
    let fixture = Fixture::new();
    let (mut client, stream, ssh) = fixture.pair().await;
    let runtime = fixture.runtime.clone();
    let server =
        tokio::spawn(async move { runtime.serve_stream(stream, CancellationToken::new()).await });
    let frame = read_frame(&mut client, &Budgets::default()).await.unwrap();
    assert!(matches!(
        frame.decode().unwrap(),
        Authentication::Challenge { .. }
    ));
    drop(frame);
    client
        .write_u32(festerm_host_protocol::CONTROL_FRAME_BYTES as u32 + 1)
        .await
        .unwrap();
    client.flush().await.unwrap();
    assert_eq!(
        server.await.unwrap(),
        Err(Error::Contract(ContractError::Limit))
    );
    drop(client);
    ssh.abort();
    let _ = ssh.await;
    let held: Vec<_> = (0..MAX_CLIENTS)
        .map(|_| ConnectionPermit::reserve(&fixture.runtime.budgets).unwrap())
        .collect();
    let (client, stream, ssh) = fixture.pair().await;
    assert_eq!(
        fixture
            .runtime
            .serve_stream(stream, CancellationToken::new())
            .await,
        Err(Error::Contract(ContractError::Busy))
    );
    drop((held, client));
    ssh.abort();
    let _ = ssh.await;
}

#[tokio::test]
async fn native_proof_publication_guard_rejects_completed_but_invalidated_proof() {
    let fixture = Fixture::new();
    let (client, stream, ssh) = fixture.pair().await;
    let host = fixture.runtime.clone();
    let server =
        tokio::spawn(async move { host.serve_stream(stream, CancellationToken::new()).await });
    let vault = fixture.vault.clone();
    let key = fixture.key.clone();
    let approved = fixture.approved.clone();
    let proved = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let proof_ready = proved.clone();
    let result = authenticate_client_using_guard(
        client,
        ConnectionPermit::reserve(&Budgets::default()).unwrap(),
        StreamRole::Control,
        CancellationToken::new(),
        move |stream, challenge| {
            let proof = stream.prove_owner_fixture(vault.as_ref(), &key, &approved, challenge)?;
            proof_ready.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(proof)
        },
        move || {
            assert!(proved.load(std::sync::atomic::Ordering::SeqCst));
            Err(OwnerKeyError::ProofDenied)
        },
    )
    .await;
    assert!(matches!(
        result,
        Err(Error::Contract(ContractError::Denied))
    ));
    assert!(tokio::time::timeout(Duration::from_secs(2), server)
        .await
        .unwrap()
        .unwrap()
        .is_err());
    let returned: Vec<_> = (0..MAX_CLIENTS)
        .map(|_| ConnectionPermit::reserve(&fixture.runtime.budgets).unwrap())
        .collect();
    drop(returned);
    ssh.abort();
}

#[cfg(feature = "host-routing")]
#[tokio::test]
async fn cancelled_native_proof_keeps_admission_until_blocked_work_drains() {
    let fixture = Fixture::new();
    let budgets = Budgets::default();
    let permit = ConnectionPermit::reserve(&budgets).unwrap();
    let held: Vec<_> = (1..MAX_CLIENTS)
        .map(|_| ConnectionPermit::reserve(&budgets).unwrap())
        .collect();
    let cancel = CancellationToken::new();
    let attempt = ClientOwnerKey::prepare_native_attempt_fixture(
        fixture.vault.as_ref(),
        fixture.key.reference(),
        &fixture.approved,
        cancel.clone(),
    )
    .unwrap();
    let guard = attempt.publication_guard();
    let (client, stream, ssh) = fixture.pair().await;
    let host = fixture.runtime.clone();
    let server =
        tokio::spawn(async move { host.serve_stream(stream, CancellationToken::new()).await });
    let (ready, started) = tokio::sync::oneshot::channel();
    let (release, blocked) = std::sync::mpsc::sync_channel(1);
    let client = tokio::spawn(authenticate_client_using_guard(
        client,
        permit,
        StreamRole::Control,
        cancel.clone(),
        move |stream, challenge| {
            ready.send(()).unwrap();
            blocked.recv_timeout(Duration::from_secs(5)).unwrap();
            stream.prove_native_attempt(attempt, challenge)
        },
        move || guard.check(),
    ));
    tokio::time::timeout(Duration::from_secs(2), started)
        .await
        .unwrap()
        .unwrap();
    cancel.cancel();
    assert!(matches!(client.await.unwrap(), Err(Error::Cancelled)));
    assert!(ConnectionPermit::reserve(&budgets).is_err());
    release.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if ConnectionPermit::reserve(&budgets).is_ok() {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(tokio::time::timeout(Duration::from_secs(2), server)
        .await
        .unwrap()
        .unwrap()
        .is_err());
    drop(held);
    ssh.abort();
}

struct OrdinaryFixturePolicy {
    policy: std::sync::Mutex<crate::ordinary_auth::OrdinaryPolicy>,
    observations: std::sync::atomic::AtomicUsize,
    refuse_observation: std::sync::atomic::AtomicBool,
}
struct OrdinaryFixtureGuard(crate::ordinary_auth::OrdinaryPolicy);
impl host_control::PolicyGuard for OrdinaryFixtureGuard {
    fn view(&self) -> host_control::PolicyView<'_> {
        host_control::PolicyView::Ordinary(&self.0)
    }
}
impl ProtectedPolicySource for OrdinaryFixturePolicy {
    type Guard = OrdinaryFixtureGuard;
    fn current_policy(&self) -> Result<Self::Guard, ContractError> {
        panic!("ordinary authentication must not require an enrolled admin verifier")
    }
    fn current_policy_for(
        &self,
        kind: host_control::AuthorityKind,
    ) -> Result<Self::Guard, ContractError> {
        if kind != host_control::AuthorityKind::Ordinary {
            return Err(ContractError::Denied);
        }
        Ok(OrdinaryFixtureGuard(self.policy.lock().unwrap().clone()))
    }
    fn observe_ordinary<'a>(
        &'a self,
        route: &'a crate::ordinary_auth::OrdinaryRoute,
        cancel: &'a CancellationToken,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), ContractError>> + Send + 'a>>
    {
        Box::pin(async move {
            self.observations
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if cancel.is_cancelled()
                || self
                    .refuse_observation
                    .load(std::sync::atomic::Ordering::SeqCst)
                || self.policy.lock().unwrap().host_info.route != *route
            {
                return Err(ContractError::Denied);
            }
            Ok(())
        })
    }
}

fn ordinary_policy(fixture: &Fixture) -> crate::ordinary_auth::OrdinaryPolicy {
    use crate::ordinary_auth::*;
    OrdinaryPolicy {
        host_info: OrdinaryHostInfo {
            version: ORDINARY_VERSION,
            route: OrdinaryRoute {
                tunnel_id: "owned-runtime".into(),
                cluster: "usw3".into(),
                endpoint_id: format!("{}-relay", fixture.policy.host.host),
                port: 47461,
                host: fixture.policy.host.clone(),
            },
            installation: festerm_host_protocol::HostId::new(),
            principal: fixture.policy.principal.clone(),
            policy_epoch: fixture.policy.grant_epoch,
        },
        session: fixture.policy.clone(),
        files: None,
        denied_keys: Vec::new(),
    }
}

#[tokio::test]
async fn ordinary_encrypted_handshake_observes_each_connection_without_admin_keys() {
    use crate::ordinary_auth::OrdinaryDeviceKey;
    use std::sync::atomic::Ordering::SeqCst;
    let fixture = Fixture::new();
    let mut policy = ordinary_policy(&fixture);
    policy.files = Some(crate::file_protocol::HostPolicy {
        scope: crate::file_protocol::HostScope {
            host: policy.host_info.route.host.host.clone(),
            installation: policy.host_info.installation.clone(),
            epoch: "1".into(),
        },
        filesystem: None,
    });
    let source = Arc::new(OrdinaryFixturePolicy {
        policy: std::sync::Mutex::new(policy.clone()),
        observations: 0.into(),
        refuse_observation: false.into(),
    });
    let sessions =
        SessionControl::with_helper(&fixture.root, &std::env::current_exe().unwrap()).unwrap();
    let runtime = Arc::new(HostRuntime::new(sessions, source.clone()));
    for role in [StreamRole::Control, StreamRole::Terminal, StreamRole::Files] {
        let (client, stream, ssh) = crate::relay_host::tests::admitted_ordinary_pair(
            fixture.ssh_key.clone(),
            policy.host_info.route.clone(),
        )
        .await;
        let host = runtime.clone();
        let server = tokio::spawn(async move {
            host.authenticate_any(
                stream,
                Arc::new(ConnectionPermit::reserve(&host.budgets).unwrap()),
                tokio::time::Instant::now() + AUTH_DEADLINE,
                CancellationToken::new(),
            )
            .await
        });
        let route = policy.host_info.route.clone();
        let expected = route.clone();
        let result = authenticate_ordinary_client_using_guard(
            client,
            ConnectionPermit::reserve(&Budgets::default()).unwrap(),
            route,
            role,
            CancellationToken::new(),
            move |stream, challenge| {
                OrdinaryDeviceKey::from_seed(&[31; 32]).prove(stream, &expected, challenge, role)
            },
            || Ok(()),
        )
        .await
        .unwrap();
        assert_eq!(result.2, policy.host_info);
        let (_, authority, guard, signed_role) = server.await.unwrap().unwrap();
        assert_eq!(authority.kind(), host_control::AuthorityKind::Ordinary);
        assert_eq!(signed_role, Some(role));
        let request = Envelope::new(
            policy.session.host.host.clone(),
            OperationId::new(),
            Request::List { cursor: None },
        );
        assert_eq!(
            authority
                .authorize(
                    host_control::PolicyView::Ordinary(&policy),
                    &request,
                    Epoch::new(1).unwrap(),
                    None
                )
                .is_ok(),
            role != StreamRole::Files
        );
        let host_control::ConnectionAuthority::Ordinary(capability) = &authority else {
            unreachable!()
        };
        assert_eq!(
            capability.authorize_files(&policy).is_ok(),
            role == StreamRole::Files
        );
        drop(guard);
        assert!(capability.authorize_files(&policy).is_err());
        assert!(authority
            .authorize(
                host_control::PolicyView::Ordinary(&policy),
                &request,
                Epoch::new(1).unwrap(),
                None
            )
            .is_err());
        ssh.abort();
    }
    assert_eq!(source.observations.load(SeqCst), 3);
}

#[tokio::test]
async fn ordinary_encrypted_handshake_refuses_observer_deny_key_and_changed_epoch() {
    use crate::ordinary_auth::OrdinaryDeviceKey;
    use std::sync::atomic::Ordering::SeqCst;
    for failure in [
        "observer",
        "denied-key",
        "changed-epoch",
        "wrong-route",
        "wrong-role",
        "wrong-nonce",
        "expired",
    ] {
        let fixture = Fixture::new();
        let mut policy = ordinary_policy(&fixture);
        if failure == "denied-key" {
            policy
                .denied_keys
                .push(OrdinaryDeviceKey::from_seed(&[31; 32]).public_key());
        }
        let source = Arc::new(OrdinaryFixturePolicy {
            policy: std::sync::Mutex::new(policy.clone()),
            observations: 0.into(),
            refuse_observation: (failure == "observer").into(),
        });
        let sessions =
            SessionControl::with_helper(&fixture.root, &std::env::current_exe().unwrap()).unwrap();
        let runtime = Arc::new(HostRuntime::new(sessions, source.clone()));
        let (client, stream, ssh) = crate::relay_host::tests::admitted_ordinary_pair(
            fixture.ssh_key.clone(),
            policy.host_info.route.clone(),
        )
        .await;
        let host = runtime.clone();
        let server = tokio::spawn(async move {
            host.authenticate_any(
                stream,
                Arc::new(ConnectionPermit::reserve(&host.budgets).unwrap()),
                tokio::time::Instant::now()
                    + if failure == "expired" {
                        Duration::from_millis(50)
                    } else {
                        AUTH_DEADLINE
                    },
                CancellationToken::new(),
            )
            .await
        });
        let mut route = policy.host_info.route.clone();
        if failure == "wrong-route" {
            route.tunnel_id = "different".into();
        }
        let expected = route.clone();
        let changed = source.clone();
        let result = authenticate_ordinary_client_using_guard(
            client,
            ConnectionPermit::reserve(&Budgets::default()).unwrap(),
            route,
            StreamRole::Control,
            CancellationToken::new(),
            move |stream, challenge| {
                let mut signed = challenge.clone();
                if failure == "wrong-nonce" {
                    signed.nonce = "00".repeat(32);
                }
                let proof = OrdinaryDeviceKey::from_seed(&[31; 32]).prove(
                    stream,
                    &expected,
                    &signed,
                    if failure == "wrong-role" {
                        StreamRole::Terminal
                    } else {
                        StreamRole::Control
                    },
                )?;
                if failure == "changed-epoch" {
                    let mut current = changed.policy.lock().unwrap();
                    current.host_info.policy_epoch = Epoch::new(2).unwrap();
                    current.session.grant_epoch = Epoch::new(2).unwrap();
                }
                if failure == "expired" {
                    std::thread::sleep(Duration::from_millis(100));
                }
                Ok(proof)
            },
            || Ok(()),
        )
        .await;
        assert!(result.is_err(), "{failure}");
        assert!(
            !matches!(&result, Err(Error::HostPolicyRefreshRequired)),
            "proof or observer refusal must not prescribe host reconfiguration: {failure}"
        );
        if failure == "changed-epoch" {
            assert!(
                matches!(&result, Err(Error::Contract(ContractError::Denied))),
                "{failure}"
            );
        }
        assert!(server.await.unwrap().is_err(), "{failure}");
        assert_eq!(source.observations.load(SeqCst), 1);
        ssh.abort();
    }
}

#[tokio::test]
async fn ordinary_runtime_inventory_excludes_private_profiles_without_admin_verifier() {
    use crate::ordinary_auth::OrdinaryDeviceKey;
    let fixture = Fixture::new();
    let mut policy = ordinary_policy(&fixture);
    policy.session.capabilities.profiles = true;
    policy.session.capabilities.ensure_profile = true;
    let source = Arc::new(OrdinaryFixturePolicy {
        policy: std::sync::Mutex::new(policy.clone()),
        observations: 0.into(),
        refuse_observation: false.into(),
    });
    let sessions =
        SessionControl::with_helper(&fixture.root, &std::env::current_exe().unwrap()).unwrap();
    let shared = festerm_host_protocol::LogicalSessionId::new();
    sessions
        .set_profile(
            shared.clone(),
            &OperationId::new().to_string(),
            "Shared",
            Default::default(),
            true,
        )
        .unwrap();
    let private = festerm_host_protocol::LogicalSessionId::new();
    sessions
        .set_profile(
            private.clone(),
            &OperationId::new().to_string(),
            "Private",
            Default::default(),
            false,
        )
        .unwrap();
    let runtime = Arc::new(HostRuntime::new(sessions, source.clone()));
    let (client, stream, ssh) = crate::relay_host::tests::admitted_ordinary_pair(
        fixture.ssh_key.clone(),
        policy.host_info.route.clone(),
    )
    .await;
    let server =
        tokio::spawn(async move { runtime.serve_stream(stream, CancellationToken::new()).await });
    let route = policy.host_info.route.clone();
    let expected = route.clone();
    let (client, permit, info) = authenticate_ordinary_client_using_guard(
        client,
        ConnectionPermit::reserve(&Budgets::default()).unwrap(),
        route,
        StreamRole::Control,
        CancellationToken::new(),
        move |stream, challenge| {
            OrdinaryDeviceKey::from_seed(&[31; 32]).prove(
                stream,
                &expected,
                challenge,
                StreamRole::Control,
            )
        },
        || Ok(()),
    )
    .await
    .unwrap();
    let binding = Binding::new(
        info.route.host.host,
        "github:runtime-test".into(),
        "ordinary-runtime-test".into(),
    )
    .unwrap();
    let mut client = ControlClient::on_authenticated_stream(client, binding, permit);
    let inventory = crate::host_client::inventory_authenticated(
        &mut client,
        OperationId::new(),
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(inventory.capabilities.inventory && inventory.capabilities.profiles);
    assert!(
        !inventory.capabilities.creation_allowed
            && !inventory.capabilities.create
            && !inventory.capabilities.explicit_end
    );
    assert_eq!(inventory.profiles.len(), 1);
    assert_eq!(inventory.profiles[0].logical, shared);
    let issued = client.issue_operation().unwrap();
    let refused = client
        .request_issued(
            &issued,
            Request::EnsureProfile {
                logical: private,
                revision: Epoch::new(1).unwrap(),
                attachment: festerm_host_protocol::AttachmentId::new(),
            },
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert!(matches!(
        refused.body,
        Response::Refused {
            reason: festerm_host_protocol::Refusal::Stale
        }
    ));
    source.policy.lock().unwrap().session.remote_access = false;
    assert!(client.handshake(&CancellationToken::new()).await.is_err());
    drop(client);
    assert!(server.await.unwrap().is_err());
    ssh.abort();
}

#[tokio::test]
async fn ordinary_client_legacy_challenge_requires_host_update_without_owner_fallback() {
    for role in [StreamRole::Control, StreamRole::Files] {
        let fixture = Fixture::new();
        let route = ordinary_policy(&fixture).host_info.route;
        let (client, stream, ssh) = fixture.pair().await;
        let runtime = fixture.runtime.clone();
        let server =
            tokio::spawn(
                async move { runtime.serve_stream(stream, CancellationToken::new()).await },
            );
        let result = authenticate_ordinary_client_using_guard(
            client,
            ConnectionPermit::reserve(&Budgets::default()).unwrap(),
            route,
            role,
            CancellationToken::new(),
            |_, _| panic!("legacy challenge must not trigger a proof"),
            || Ok(()),
        )
        .await;
        assert!(matches!(result, Err(Error::HostUpdateRequired)));
        assert!(server.await.unwrap().is_err());
        ssh.abort();
    }
}

#[tokio::test]
async fn ordinary_client_cancelled_publication_does_not_adopt_accepted_host_info() {
    use crate::ordinary_auth::OrdinaryDeviceKey;
    for refuse_at in [1, 3] {
        let fixture = Fixture::new();
        let policy = ordinary_policy(&fixture);
        let source = Arc::new(OrdinaryFixturePolicy {
            policy: std::sync::Mutex::new(policy.clone()),
            observations: 0.into(),
            refuse_observation: false.into(),
        });
        let sessions =
            SessionControl::with_helper(&fixture.root, &std::env::current_exe().unwrap()).unwrap();
        let runtime = Arc::new(HostRuntime::new(sessions, source));
        let (client, stream, ssh) = crate::relay_host::tests::admitted_ordinary_pair(
            fixture.ssh_key.clone(),
            policy.host_info.route.clone(),
        )
        .await;
        let host = runtime.clone();
        let server = tokio::spawn(async move {
            host.authenticate_any(
                stream,
                Arc::new(ConnectionPermit::reserve(&host.budgets).unwrap()),
                tokio::time::Instant::now() + AUTH_DEADLINE,
                CancellationToken::new(),
            )
            .await
        });
        let route = policy.host_info.route;
        let expected = route.clone();
        let checks = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = checks.clone();
        let result = authenticate_ordinary_client_using_guard(
            client,
            ConnectionPermit::reserve(&Budgets::default()).unwrap(),
            route,
            StreamRole::Control,
            CancellationToken::new(),
            move |stream, challenge| {
                OrdinaryDeviceKey::from_seed(&[31; 32]).prove(
                    stream,
                    &expected,
                    challenge,
                    StreamRole::Control,
                )
            },
            move || {
                if count.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1 == refuse_at {
                    Err(ContractError::Denied)
                } else {
                    Ok(())
                }
            },
        )
        .await;
        assert!(result.is_err());
        assert_eq!(checks.load(std::sync::atomic::Ordering::SeqCst), refuse_at);
        let accepted = server.await.unwrap();
        assert_eq!(accepted.is_ok(), refuse_at == 3);
        drop(accepted);
        ssh.abort();
    }
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires explicitly built owned native helper and fixture child"]
async fn native_ordinary_generic_durable_create_attach_detach_reconnect_and_private_denial() {
    use crate::ordinary_auth::OrdinaryDeviceKey;
    use festerm_host_protocol::{AttachmentId, EnsureDisposition, Refusal, Target};
    use festerm_sessiond::private_storage as storage;

    async fn exact_inventory(
        control: &mut ControlClient<ClientConnection>,
        target: &Target,
    ) -> crate::host_client::Inventory {
        let operation = OperationId::new();
        tokio::time::timeout(Duration::from_secs(8), async {
            loop {
                match crate::host_client::inventory_authenticated(
                    control,
                    operation.clone(),
                    &CancellationToken::new(),
                )
                .await
                {
                    Err(Error::Refused(Refusal::Busy)) => {}
                    Ok(inventory) => {
                        assert!(
                            inventory.profiles.is_empty(),
                            "generic create invented a profile"
                        );
                        if inventory.sessions.is_empty() && inventory.unknown == [target.clone()] {
                            // Native observation contention is uncertainty about
                            // this committed generation, never absence.
                        } else {
                            assert!(inventory.unknown.is_empty(), "foreign/extra unknown target");
                            assert_eq!(inventory.sessions.len(), 1, "unexpected healthy inventory");
                            assert_eq!(inventory.sessions[0].target, *target);
                            return inventory;
                        }
                    }
                    Err(error) => panic!("ordinary inventory failed: {error:?}"),
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .expect("exact ordinary inventory remained contended")
    }

    async fn stream(
        runtime: Arc<HostRuntime<OrdinaryFixturePolicy>>,
        auth: &Fixture,
        route: crate::ordinary_auth::OrdinaryRoute,
        role: StreamRole,
    ) -> (
        ClientConnection,
        ConnectionPermit,
        tokio::task::JoinHandle<Result<(), Error>>,
        tokio::task::JoinHandle<()>,
    ) {
        let (client, host, ssh) =
            crate::relay_host::tests::admitted_ordinary_pair(auth.ssh_key.clone(), route.clone())
                .await;
        let server =
            tokio::spawn(async move { runtime.serve_stream(host, CancellationToken::new()).await });
        let expected = route.clone();
        let (client, permit, _) = authenticate_ordinary_client_using_guard(
            client,
            ConnectionPermit::reserve(&Budgets::default()).unwrap(),
            route,
            role,
            CancellationToken::new(),
            move |stream, challenge| {
                OrdinaryDeviceKey::from_seed(&[31; 32]).prove(stream, &expected, challenge, role)
            },
            || Ok(()),
        )
        .await
        .unwrap();
        (client, permit, server, ssh)
    }
    let auth = Fixture::new();
    let mut native = crate::host_control::tests::native_routes::NativeFixture::new_in(
        true,
        &std::env::current_dir().unwrap(),
    );
    let mut policy = ordinary_policy(&auth);
    policy.session.capabilities = Capabilities {
        inventory: true,
        profiles: true,
        ensure: true,
        ensure_profile: true,
        create: true,
        attach: true,
        detach: true,
        creation_allowed: true,
        ..Capabilities::default()
    };
    native.policy = policy.session.clone();
    let source = Arc::new(OrdinaryFixturePolicy {
        policy: std::sync::Mutex::new(policy.clone()),
        observations: 0.into(),
        refuse_observation: false.into(),
    });
    let runtime = Arc::new(HostRuntime::new(native.control(), source.clone()));
    let route = policy.host_info.route.clone();
    let binding = Binding::new(
        route.host.host.clone(),
        "github:runtime-test".into(),
        "ordinary-native-fixture".into(),
    )
    .unwrap();
    let (client, permit, server, ssh) =
        stream(runtime.clone(), &auth, route.clone(), StreamRole::Control).await;
    let mut control = ControlClient::on_authenticated_stream(client, binding.clone(), permit);
    let caps = control.handshake(&CancellationToken::new()).await.unwrap();
    assert!(
        caps.create
            && caps.attach
            && caps.creation_allowed
            && !caps.temporary
            && !caps.explicit_end
    );
    let creation = native.creation();
    let issued = control.issue_operation().unwrap();
    let result = issued_request(
        &mut control,
        &issued,
        Request::Create {
            creation: creation.clone(),
        },
    )
    .await;
    let Response::Ensured {
        session,
        disposition: EnsureDisposition::Created,
        ..
    } = result
    else {
        panic!("ordinary create: {result:?}")
    };
    let target = session.target;
    let observed = festerm_sessiond::list_running_sessions_in(&native.root).unwrap();
    let endpoint = &observed[0].session.endpoint;
    eprintln!(
        "owned ordinary fixture socket_bytes={} root_bytes={}",
        endpoint.len(),
        native.root.as_os_str().as_encoded_bytes().len()
    );
    // Exercise the actual ordinary wire path while the exact native generation
    // lease is held. A committed session may be unknown instead of healthy;
    // this must not be mistaken for its absence or trigger another Create.
    let directory = storage::private_directory(&native.root, false).unwrap();
    let lease_lock = storage::open_private_file(
        &directory,
        std::path::Path::new(&format!("host-daemon-{}.lock", target.generation.get())),
        false,
    )
    .unwrap();
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            match fs2::FileExt::try_lock_exclusive(&lease_lock) {
                Ok(()) => break,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    tokio::time::sleep(Duration::from_millis(25)).await;
                }
                Err(error) => panic!("exact generation lease failed: {error}"),
            }
        }
    })
    .await
    .expect("exact generation lease remained busy");
    let contended = crate::host_client::inventory_authenticated(
        &mut control,
        OperationId::new(),
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(contended.sessions.is_empty());
    assert_eq!(contended.unknown.as_slice(), std::slice::from_ref(&target));
    assert!(contended.profiles.is_empty());
    drop(lease_lock);
    let inventory = exact_inventory(&mut control, &target).await;
    assert!(inventory.unknown.is_empty());
    assert_eq!(observed.len(), 1);
    // OFF preserves exact Running reuse and attachment, but denies every new
    // creation. This fixture changes the protected policy in place to isolate
    // admission rules; production settings changes additionally revoke epochs.
    {
        let mut current = source.policy.lock().unwrap();
        current.session.capabilities.creation_allowed = false;
        current.session.capabilities.create = false;
    }
    let reuse = control.issue_operation().unwrap();
    assert!(
        matches!(issued_request(&mut control,&reuse,Request::Ensure{creation:creation.clone()}).await,Response::Ensured{session,..}if session.target==target)
    );
    let new_operation = control.issue_operation().unwrap();
    assert!(matches!(
        issued_request(
            &mut control,
            &new_operation,
            Request::Ensure {
                creation: native.creation()
            }
        )
        .await,
        Response::Refused {
            reason: Refusal::Denied
        }
    ));
    for _ in 0..2 {
        let operation = OperationId::new();
        let attachment = AttachmentId::new();
        // The daemon's nonblocking lease poll can briefly contend admission.
        // As in NativeScenario::pending, repeat only a drained Busy refusal,
        // retaining this exact target and action; never repeat creation.
        let (mut pending, terminal_server, terminal_ssh) =
            tokio::time::timeout(Duration::from_secs(8), async {
                loop {
                    let (client, permit, terminal_server, terminal_ssh) =
                        stream(runtime.clone(), &auth, route.clone(), StreamRole::Terminal).await;
                    match crate::host_terminal::establish(
                        client,
                        permit,
                        binding.clone(),
                        operation.clone(),
                        target.clone(),
                        attachment.clone(),
                        false,
                        &CancellationToken::new(),
                    )
                    .await
                    {
                        Ok(pending) => return (pending, terminal_server, terminal_ssh),
                        Err(Error::Refused(Refusal::Busy)) => {
                            assert!(matches!(
                                terminal_server.await.unwrap(),
                                Err(Error::Refused(Refusal::Busy))
                            ));
                            terminal_ssh.abort();
                            let _ = terminal_ssh.await;
                            tokio::time::sleep(Duration::from_millis(25)).await;
                        }
                        Err(error) => {
                            panic!("ordinary native terminal admission failed: {error:?}")
                        }
                    }
                }
            })
            .await
            .expect("same-target ordinary terminal admission remained busy");
        assert!(pending.take_snapshot().is_some());
        let live = pending.adopt(&CancellationToken::new()).await.unwrap();
        assert_eq!(live.binding().target, target);
        live.detach(&CancellationToken::new()).await.unwrap();
        let _ = tokio::time::timeout(Duration::from_secs(8), terminal_server)
            .await
            .unwrap()
            .unwrap();
        terminal_ssh.abort();
    }
    let private = festerm_host_protocol::LogicalSessionId::new();
    native
        .control()
        .set_profile(
            private.clone(),
            &OperationId::new().to_string(),
            "Private",
            Default::default(),
            false,
        )
        .unwrap();
    let operation = control.issue_operation().unwrap();
    assert!(matches!(
        issued_request(
            &mut control,
            &operation,
            Request::EnsureProfile {
                logical: private.clone(),
                revision: Epoch::new(1).unwrap(),
                attachment: AttachmentId::new()
            }
        )
        .await,
        Response::Refused {
            reason: Refusal::Stale
        }
    ));
    let (client, permit, private_server, private_ssh) =
        stream(runtime.clone(), &auth, route, StreamRole::Terminal).await;
    assert!(crate::host_terminal::establish(
        client,
        permit,
        binding,
        OperationId::new(),
        Target {
            logical: private,
            generation: target.generation
        },
        AttachmentId::new(),
        false,
        &CancellationToken::new()
    )
    .await
    .is_err());
    let _ = tokio::time::timeout(Duration::from_secs(8), private_server)
        .await
        .unwrap()
        .unwrap();
    private_ssh.abort();
    let ended = control
        .request(
            OperationId::new(),
            Request::ExplicitEnd {
                target: target.clone(),
            },
            &CancellationToken::new(),
        )
        .await;
    assert!(ended.is_err() || matches!(ended.unwrap().body, Response::Refused { .. }));
    // Denied administrative control may also close the ordinary stream. Keep
    // the original independent native observer for this no-End-effects oracle.
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            match native.control().inventory(&policy.session.principal, |_| {
                Ok::<_, festerm_sessiond::host_control::ControlError>(())
            }) {
                Err(festerm_sessiond::host_control::ControlError::Busy) => {}
                Ok(inventory)
                    if inventory.sessions.is_empty()
                        && inventory.unknown.len() == 1
                        && inventory.unknown[0].target == target => {}
                Ok(inventory) => {
                    assert!(inventory.unknown.is_empty(), "foreign/extra unknown target");
                    assert_eq!(inventory.sessions.len(), 1, "unexpected final inventory");
                    assert_eq!(inventory.sessions[0].summary.target, target);
                    break;
                }
                Err(error) => panic!("final native inventory failed: {error:?}"),
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("exact final native inventory remained contended");
    assert_eq!(
        festerm_sessiond::list_running_sessions_in(&native.root)
            .unwrap()
            .len(),
        1
    );
    drop(control);
    let _ = tokio::time::timeout(Duration::from_secs(8), server)
        .await
        .unwrap()
        .unwrap();
    ssh.abort();
    // NativeFixture drops only its own daemon via its local privileged cleanup.
}

struct StaleReadyPolicy {
    inner: Arc<OrdinaryFixturePolicy>,
    stale: std::sync::atomic::AtomicBool,
}
impl ProtectedPolicySource for StaleReadyPolicy {
    type Guard = OrdinaryFixtureGuard;
    fn current_policy(&self) -> Result<Self::Guard, ContractError> {
        self.inner.current_policy()
    }
    fn current_policy_for(
        &self,
        kind: host_control::AuthorityKind,
    ) -> Result<Self::Guard, ContractError> {
        if self.stale.load(std::sync::atomic::Ordering::SeqCst) {
            Err(ContractError::Stale)
        } else {
            self.inner.current_policy_for(kind)
        }
    }
    fn observe_ordinary<'a>(
        &'a self,
        route: &'a crate::ordinary_auth::OrdinaryRoute,
        cancel: &'a CancellationToken,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), ContractError>> + Send + 'a>>
    {
        self.inner.observe_ordinary(route, cancel)
    }
}

#[tokio::test]
async fn ordinary_stale_readiness_refuses_typed_then_fresh_preparation_admits_only_non_denied_key()
{
    use crate::host_control::AuthorizationSource;
    use crate::ordinary_auth::OrdinaryDeviceKey;
    let fixture = Fixture::new();
    let mut policy = ordinary_policy(&fixture);
    let source = Arc::new(StaleReadyPolicy {
        inner: Arc::new(OrdinaryFixturePolicy {
            policy: std::sync::Mutex::new(policy.clone()),
            observations: 0.into(),
            refuse_observation: false.into(),
        }),
        stale: false.into(),
    });
    let sessions =
        SessionControl::with_helper(&fixture.root, &std::env::current_exe().unwrap()).unwrap();
    let runtime = Arc::new(HostRuntime::new(sessions, source.clone()));
    let (client, stream, ssh) = crate::relay_host::tests::admitted_ordinary_pair(
        fixture.ssh_key.clone(),
        policy.host_info.route.clone(),
    )
    .await;
    let host = runtime.clone();
    let server = tokio::spawn(async move {
        host.authenticate_any(
            stream,
            Arc::new(ConnectionPermit::reserve(&host.budgets).unwrap()),
            tokio::time::Instant::now() + AUTH_DEADLINE,
            CancellationToken::new(),
        )
        .await
    });
    let route = policy.host_info.route.clone();
    let expected = route.clone();
    let (_client, _permit, _) = authenticate_ordinary_client_using_guard(
        client,
        ConnectionPermit::reserve(&Budgets::default()).unwrap(),
        route,
        StreamRole::Control,
        CancellationToken::new(),
        move |stream, challenge| {
            OrdinaryDeviceKey::from_seed(&[31; 32]).prove(
                stream,
                &expected,
                challenge,
                StreamRole::Control,
            )
        },
        || Ok(()),
    )
    .await
    .unwrap();
    let (_stream, old_authority, _guard, _) = server.await.unwrap().unwrap();
    source
        .stale
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(source
        .with_ordinary(&mut |current| old_authority
            .authorize(
                host_control::PolicyView::Ordinary(current),
                &Envelope::new(
                    current.session.host.host.clone(),
                    OperationId::new(),
                    Request::Capabilities {}
                ),
                Epoch::new(1).unwrap(),
                None
            )
            .map(|_| ()))
        .is_err());
    let (client, stream, old_ssh) = crate::relay_host::tests::admitted_ordinary_pair(
        fixture.ssh_key.clone(),
        policy.host_info.route.clone(),
    )
    .await;
    let host = runtime.clone();
    let server =
        tokio::spawn(async move { host.serve_stream(stream, CancellationToken::new()).await });
    let result = authenticate_ordinary_client_using_guard(
        client,
        ConnectionPermit::reserve(&Budgets::default()).unwrap(),
        policy.host_info.route.clone(),
        StreamRole::Control,
        CancellationToken::new(),
        |_, _| panic!("stale readiness must refuse before proof"),
        || Ok(()),
    )
    .await;
    assert!(matches!(result, Err(Error::HostPolicyRefreshRequired)));
    assert!(server.await.unwrap().is_err());
    old_ssh.abort();
    // Model a newly native-anchor-validated preparation after explicit Enable.
    // This fixture does not authenticate cloud or exercise a native vault.
    policy.host_info.policy_epoch = Epoch::new(2).unwrap();
    policy.session.grant_epoch = Epoch::new(2).unwrap();
    policy
        .denied_keys
        .push(OrdinaryDeviceKey::from_seed(&[31; 32]).public_key());
    assert!(old_authority
        .authorize(
            host_control::PolicyView::Ordinary(&policy),
            &Envelope::new(
                policy.session.host.host.clone(),
                OperationId::new(),
                Request::Capabilities {}
            ),
            Epoch::new(1).unwrap(),
            None
        )
        .is_err());
    let fresh = Arc::new(OrdinaryFixturePolicy {
        policy: std::sync::Mutex::new(policy.clone()),
        observations: 0.into(),
        refuse_observation: false.into(),
    });
    let sessions =
        SessionControl::with_helper(&fixture.root, &std::env::current_exe().unwrap()).unwrap();
    let fresh = Arc::new(HostRuntime::new(sessions, fresh));
    for seed in [31, 32] {
        let (client, stream, new_ssh) = crate::relay_host::tests::admitted_ordinary_pair(
            fixture.ssh_key.clone(),
            policy.host_info.route.clone(),
        )
        .await;
        let host = fresh.clone();
        let server = tokio::spawn(async move {
            host.authenticate_any(
                stream,
                Arc::new(ConnectionPermit::reserve(&host.budgets).unwrap()),
                tokio::time::Instant::now() + AUTH_DEADLINE,
                CancellationToken::new(),
            )
            .await
        });
        let route = policy.host_info.route.clone();
        let expected = route.clone();
        let result = authenticate_ordinary_client_using_guard(
            client,
            ConnectionPermit::reserve(&Budgets::default()).unwrap(),
            route,
            StreamRole::Control,
            CancellationToken::new(),
            move |stream, challenge| {
                OrdinaryDeviceKey::from_seed(&[seed; 32]).prove(
                    stream,
                    &expected,
                    challenge,
                    StreamRole::Control,
                )
            },
            || Ok(()),
        )
        .await;
        assert_eq!(result.is_ok(), seed == 32);
        assert_eq!(server.await.unwrap().is_ok(), seed == 32);
        new_ssh.abort();
    }
    ssh.abort();
}

struct FilesFixture {
    source: Arc<OrdinaryFixturePolicy>,
    runtime: Arc<HostRuntime<OrdinaryFixturePolicy>>,
    root: PathBuf,
    daemon: PathBuf,
    // Drop runtime/root handles before the owning directory fixture.
    fixture: Fixture,
}
impl FilesFixture {
    fn new(write: Option<bool>) -> Self {
        Self::new_with_epoch(write, "1")
    }
    fn new_with_epoch(write: Option<bool>, lifecycle_epoch: &str) -> Self {
        let fixture = Fixture::new();
        let root = fixture.root.join("files");
        std::fs::create_dir(&root).unwrap();
        let file_policy = write.map(|write| crate::file_protocol::Policy {
            start_in: None,
            locations: None,
            delete: false,
            root: root.clone(),
            write,
        });
        let mut policy = ordinary_policy(&fixture);
        policy.session.capabilities = Capabilities::default();
        policy.files = Some(crate::file_protocol::HostPolicy {
            scope: crate::file_protocol::HostScope {
                host: policy.host_info.route.host.host.clone(),
                installation: policy.host_info.installation.clone(),
                epoch: lifecycle_epoch.into(),
            },
            filesystem: file_policy.clone(),
        });
        let source = Arc::new(OrdinaryFixturePolicy {
            policy: std::sync::Mutex::new(policy),
            observations: 0.into(),
            refuse_observation: false.into(),
        });
        let daemon = fixture.root.join("unavailable-daemon");
        let sessions =
            SessionControl::with_helper(&daemon, &std::env::current_exe().unwrap()).unwrap();
        // Any session transaction would encounter an invalid lock/journal. The
        // file service must work independently and leave both canaries intact.
        std::fs::create_dir(daemon.join("host-sessions.lock")).unwrap();
        std::fs::write(daemon.join("host-sessions.json"), b"not a session journal").unwrap();
        let prepared = source.policy.lock().unwrap().files.clone().unwrap();
        let runtime = Arc::new(
            HostRuntime::new(sessions, source.clone())
                .with_filesystem(prepared)
                .unwrap(),
        );
        Self {
            fixture,
            source,
            runtime,
            root,
            daemon,
        }
    }
    async fn connect(
        &self,
        role: StreamRole,
    ) -> (
        ClientConnection,
        ConnectionPermit,
        tokio::task::JoinHandle<Result<(), Error>>,
        tokio::task::JoinHandle<()>,
    ) {
        self.connect_with_cancel(role, CancellationToken::new())
            .await
    }
    async fn connect_with_cancel(
        &self,
        role: StreamRole,
        shutdown: CancellationToken,
    ) -> (
        ClientConnection,
        ConnectionPermit,
        tokio::task::JoinHandle<Result<(), Error>>,
        tokio::task::JoinHandle<()>,
    ) {
        let (client, permit, _, server, ssh) =
            self.connect_info(role, shutdown, &Budgets::default()).await;
        (client, permit, server, ssh)
    }
    async fn connect_info(
        &self,
        role: StreamRole,
        shutdown: CancellationToken,
        budgets: &Budgets,
    ) -> (
        ClientConnection,
        ConnectionPermit,
        crate::ordinary_auth::OrdinaryHostInfo,
        tokio::task::JoinHandle<Result<(), Error>>,
        tokio::task::JoinHandle<()>,
    ) {
        use crate::ordinary_auth::OrdinaryDeviceKey;
        let route = self.source.policy.lock().unwrap().host_info.route.clone();
        let (client, stream, ssh) = crate::relay_host::tests::admitted_ordinary_pair(
            self.fixture.ssh_key.clone(),
            route.clone(),
        )
        .await;
        let host = self.runtime.clone();
        let server = tokio::spawn(async move { host.serve_stream(stream, shutdown).await });
        let expected = route.clone();
        let (client, permit, info) = authenticate_ordinary_client_using_guard(
            client,
            ConnectionPermit::reserve(budgets).unwrap(),
            route,
            role,
            CancellationToken::new(),
            move |stream, challenge| {
                OrdinaryDeviceKey::from_seed(&[39; 32]).prove(stream, &expected, challenge, role)
            },
            || Ok(()),
        )
        .await
        .unwrap();
        (client, permit, info, server, ssh)
    }
    fn scope(&self) -> crate::file_protocol::HostScope {
        self.source
            .policy
            .lock()
            .unwrap()
            .files
            .as_ref()
            .unwrap()
            .scope
            .clone()
    }
    fn assert_no_session_effect(&self) {
        assert!(self.daemon.join("host-sessions.lock").is_dir());
        assert_eq!(
            std::fs::read(self.daemon.join("host-sessions.json")).unwrap(),
            b"not a session journal"
        );
        assert!(!self.daemon.join("sessions.json").exists());
    }
}

#[tokio::test]
async fn host_files_role_uses_explicit_grant_with_no_session_admission_or_daemon_dependency() {
    use crate::file_client::Client;
    use festerm_host_protocol::{
        Resource, MAX_ATTACHMENTS, MAX_CONTROL_OPERATIONS, MAX_PENDING_CREATES, MAX_SESSIONS,
    };
    let fixture = FilesFixture::new(Some(true));
    let limits = [
        (Resource::Control, MAX_CONTROL_OPERATIONS),
        (Resource::Attachment, MAX_ATTACHMENTS),
        (Resource::Session, MAX_SESSIONS),
        (Resource::PendingCreate, MAX_PENDING_CREATES),
    ];
    let mut held = Vec::new();
    for (resource, maximum) in limits {
        for _ in 0..maximum {
            held.push(fixture.runtime.budgets.reserve(resource, 1).unwrap());
        }
        assert!(matches!(
            fixture.runtime.budgets.reserve(resource, 1),
            Err(ContractError::Busy)
        ));
    }
    std::fs::write(fixture.root.join("source"), b"rooted file bytes").unwrap();
    let (stream, _permit, server, ssh) = fixture.connect(StreamRole::Files).await;
    let scope = fixture.scope();
    let (mut client, returned) = Client::open_host(
        stream,
        &scope.host,
        &scope.installation,
        CancellationToken::new(),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(returned, scope);
    let mut sink = Vec::new();
    client.download("/source", &mut sink).await.unwrap();
    assert_eq!(sink, b"rooted file bytes");
    client.mkdir("/folder").await.unwrap();
    let mut source = &b"uploaded bytes"[..];
    client
        .upload("/folder/new", 14, None, &mut source)
        .await
        .unwrap();
    assert_eq!(
        std::fs::read(fixture.root.join("folder/new")).unwrap(),
        b"uploaded bytes"
    );
    fixture.assert_no_session_effect();
    client.cancel();
    assert!(tokio::time::timeout(Duration::from_secs(3), server)
        .await
        .unwrap()
        .unwrap()
        .is_err());
    fixture.assert_no_session_effect();
    ssh.abort();
}

#[tokio::test]
async fn host_files_disabled_readonly_and_scope_mismatches_fail_without_terminal_fallback() {
    use crate::{file_client::Client, file_protocol as rpc};
    let off = FilesFixture::new(None);
    let (stream, _permit, server, ssh) = off.connect(StreamRole::Files).await;
    let scope = off.scope();
    assert!(Client::open_host(
        stream,
        &scope.host,
        &scope.installation,
        CancellationToken::new()
    )
    .await
    .unwrap()
    .is_none());
    assert!(server.await.unwrap().is_ok());
    off.assert_no_session_effect();
    ssh.abort();
    let fixture = FilesFixture::new(Some(false));
    for mismatch in ["host", "installation", "epoch", "legacy"] {
        let (mut stream, _permit, server, ssh) = fixture.connect(StreamRole::Files).await;
        let (kind, bytes) = crate::wire::read_frame(&mut stream).await.unwrap();
        assert_eq!(kind, rpc::HOST_DESCRIPTION);
        let description: rpc::HostDescription = serde_json::from_slice(&bytes).unwrap();
        assert!(!description.filesystem.unwrap().write);
        let mut scope = description.scope;
        match mismatch {
            "host" => scope.host = Default::default(),
            "installation" => scope.installation = Default::default(),
            "epoch" => scope.epoch = "2".into(),
            _ => {}
        }
        let mut open = serde_json::to_value(rpc::HostOpen {
            version: rpc::HOST_VERSION,
            scope,
        })
        .unwrap();
        if mismatch == "legacy" {
            open["target"] = serde_json::json!({"name":"fake","pid":1,"generation":"1"});
        }
        crate::wire::write_frame(&mut stream, rpc::OPEN, &serde_json::to_vec(&open).unwrap())
            .await
            .unwrap();
        assert!(crate::wire::read_frame(&mut stream).await.is_err());
        assert!(server.await.unwrap().is_err());
        fixture.assert_no_session_effect();
        ssh.abort();
    }
    // Send a raw write request so client-side presentation cannot hide a
    // missing server read-only check.
    let (mut stream, _permit, server, ssh) = fixture.connect(StreamRole::Files).await;
    let (_, bytes) = crate::wire::read_frame(&mut stream).await.unwrap();
    let description: rpc::HostDescription = serde_json::from_slice(&bytes).unwrap();
    crate::wire::write_frame(
        &mut stream,
        rpc::OPEN,
        &serde_json::to_vec(&rpc::HostOpen {
            version: rpc::HOST_VERSION,
            scope: description.scope,
        })
        .unwrap(),
    )
    .await
    .unwrap();
    let (kind, _) = crate::wire::read_frame(&mut stream).await.unwrap();
    assert_eq!(kind, rpc::RESPONSE);
    crate::wire::write_frame(
        &mut stream,
        rpc::REQUEST,
        &serde_json::to_vec(&rpc::Request {
            id: 1,
            operation: rpc::Operation::BeginUpload {
                path: "/denied".into(),
                size: "0".into(),
                expected: None,
            },
        })
        .unwrap(),
    )
    .await
    .unwrap();
    let (_, bytes) = crate::wire::read_frame(&mut stream).await.unwrap();
    let response: rpc::Response = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(response.error, Some(rpc::ErrorCode::Denied));
    drop(stream);
    assert!(server.await.unwrap().is_err());
    ssh.abort();
    assert!(!fixture.root.join("denied").exists());
}

#[tokio::test]
async fn host_files_current_grant_change_closes_before_new_request_or_finish() {
    use crate::file_client::{Client, Error as FileError};
    for change in ["off", "write", "root", "epoch", "device"] {
        let fixture = FilesFixture::new(Some(true));
        let (stream, _permit, server, ssh) = fixture.connect(StreamRole::Files).await;
        let scope = fixture.scope();
        let (mut client, _) = Client::open_host(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        let upload = client
            .begin_upload("/not-published", 1, None)
            .await
            .unwrap();
        client.write(&upload, b"x").await.unwrap();
        {
            let mut policy = fixture.source.policy.lock().unwrap();
            match change {
                "off" => policy.files.as_mut().unwrap().filesystem = None,
                "write" => {
                    policy
                        .files
                        .as_mut()
                        .unwrap()
                        .filesystem
                        .as_mut()
                        .unwrap()
                        .write = false
                }
                "root" => {
                    policy
                        .files
                        .as_mut()
                        .unwrap()
                        .filesystem
                        .as_mut()
                        .unwrap()
                        .root = fixture.fixture.root.clone()
                }
                "epoch" => policy.files.as_mut().unwrap().scope.epoch = "2".into(),
                _ => policy.denied_keys.push(
                    crate::ordinary_auth::OrdinaryDeviceKey::from_seed(&[39; 32]).public_key(),
                ),
            }
        }
        assert!(matches!(
            client.finish_upload(&upload).await,
            Err(FileError::UncertainFinish(_))
        ));
        assert!(!client.available());
        assert!(server.await.unwrap().is_err());
        assert!(!fixture.root.join("not-published").exists());
        assert_eq!(std::fs::read_dir(&fixture.root).unwrap().count(), 0);
        fixture.assert_no_session_effect();
        ssh.abort();
        if change == "epoch" {
            // Even a fresh proof cannot rebind an old runtime's retained root
            // and pool to a newer lifecycle scope with the same root string.
            let (stream, _permit, server, ssh) = fixture.connect(StreamRole::Files).await;
            let scope = fixture.scope();
            assert!(Client::open_host(
                stream,
                &scope.host,
                &scope.installation,
                CancellationToken::new()
            )
            .await
            .is_err());
            assert!(server.await.unwrap().is_err());
            ssh.abort();
        }
    }
}

#[tokio::test]
async fn host_files_share_two_stream_slots_across_authenticated_connections() {
    use crate::file_client::Client;
    let fixture = FilesFixture::new(Some(true));
    let scope = fixture.scope();
    let mut held = Vec::new();
    for _ in 0..2 {
        let (stream, permit, server, ssh) = fixture.connect(StreamRole::Files).await;
        let (client, _) = Client::open_host(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        held.push((client, permit, server, ssh));
    }
    let (stream, _permit, server, ssh) = fixture.connect(StreamRole::Files).await;
    let failure = match Client::open_host(
        stream,
        &scope.host,
        &scope.installation,
        CancellationToken::new(),
    )
    .await
    {
        Err(error) => error,
        Ok(_) => panic!("third authenticated Files opening unexpectedly admitted"),
    };
    assert!(
        matches!(
            failure,
            crate::file_client::Error::Remote {
                code: crate::file_protocol::ErrorCode::Busy,
                recovery_path: None,
            }
        ),
        "expected typed Busy for full shared Files pool; actual={failure:?}"
    );
    assert!(server.await.unwrap().is_err());
    ssh.abort();
    for (mut client, _permit, server, ssh) in held {
        client.cancel();
        assert!(server.await.unwrap().is_err());
        ssh.abort();
    }
    let mut reopened = Vec::new();
    for _ in 0..2 {
        let (stream, permit, server, ssh) = fixture.connect(StreamRole::Files).await;
        let (mut client, _) = Client::open_host(
            stream,
            &scope.host,
            &scope.installation,
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .unwrap();
        client.ping().await.unwrap();
        reopened.push((client, permit, server, ssh));
    }
    for (mut client, _permit, server, ssh) in reopened {
        client.cancel();
        assert!(server.await.unwrap().is_err());
        ssh.abort();
    }
    fixture.assert_no_session_effect();
}

#[tokio::test]
async fn host_files_advanced_owner_and_control_proofs_cannot_select_files_authority() {
    let fixture = Fixture::new();
    let (client, stream, ssh) = fixture.pair().await;
    let runtime = fixture.runtime.clone();
    let server =
        tokio::spawn(async move { runtime.serve_stream(stream, CancellationToken::new()).await });
    let (mut client, _permit) = fixture.authenticate(client, StreamRole::Files).await;
    assert!(crate::wire::read_frame(&mut client).await.is_err());
    assert!(server.await.unwrap().is_err());
    ssh.abort();
    let ordinary = FilesFixture::new(Some(true));
    let (mut client, _permit, server, ssh) = ordinary.connect(StreamRole::Control).await;
    // Ordinary dispatch follows the signed role, never this unsigned byte.
    client.write_u8(2).await.unwrap();
    crate::wire::write_frame(
        &mut client,
        crate::file_protocol::OPEN,
        &serde_json::to_vec(&crate::file_protocol::HostOpen {
            version: crate::file_protocol::HOST_VERSION,
            scope: ordinary.scope(),
        })
        .unwrap(),
    )
    .await
    .unwrap();
    assert!(crate::wire::read_frame(&mut client).await.is_err());
    assert!(server.await.unwrap().is_err());
    ordinary.assert_no_session_effect();
    ssh.abort();
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "snake_case")]
    enum OldRole {
        Control,
        Terminal,
    }
    assert!(serde_json::from_str::<OldRole>("\"files\"").is_err());
    assert_eq!(
        serde_json::to_string(&StreamRole::Control).unwrap(),
        "\"control\""
    );
    assert_eq!(
        serde_json::to_string(&StreamRole::Terminal).unwrap(),
        "\"terminal\""
    );
}

#[tokio::test]
async fn host_files_close_isolated_from_parent_and_sibling_but_global_shutdown_propagates() {
    use crate::file_client::Client;
    let fixture = FilesFixture::new(Some(false));
    let parent = CancellationToken::new();
    let scope = fixture.scope();
    let (stream, _first_permit, first_server, first_ssh) = fixture
        .connect_with_cancel(StreamRole::Files, parent.clone())
        .await;
    let (mut first, _) = Client::open_host(
        stream,
        &scope.host,
        &scope.installation,
        CancellationToken::new(),
    )
    .await
    .unwrap()
    .unwrap();
    let (stream, _second_permit, second_server, second_ssh) = fixture
        .connect_with_cancel(StreamRole::Files, parent.clone())
        .await;
    let (mut second, _) = Client::open_host(
        stream,
        &scope.host,
        &scope.installation,
        CancellationToken::new(),
    )
    .await
    .unwrap()
    .unwrap();
    first.cancel();
    assert!(tokio::time::timeout(Duration::from_secs(3), first_server)
        .await
        .unwrap()
        .unwrap()
        .is_err());
    let parent_survived = !parent.is_cancelled();
    let sibling_survived = second.ping().await.is_ok();
    // Drain both owned streams before assertions, including the failing baseline.
    parent.cancel();
    assert!(tokio::time::timeout(Duration::from_secs(3), second_server)
        .await
        .unwrap()
        .unwrap()
        .is_err());
    assert!(second.ping().await.is_err());
    first_ssh.abort();
    second_ssh.abort();
    fixture.assert_no_session_effect();
    assert!(
        parent_survived,
        "closing one Files stream must not cancel the HOST parent"
    );
    assert!(
        sibling_survived,
        "closing one Files stream must not retire its sibling"
    );
}

#[tokio::test]
async fn ordinary_files_connector_uses_fresh_lifecycle_scope_and_retains_its_budget_without_sessions(
) {
    use crate::host_client::ordinary::{files::open_authenticated, OrdinaryAccountGuard};
    use festerm_host_protocol::{Resource, MAX_CLIENTS, MAX_CONTROL_OPERATIONS};
    let fixture = FilesFixture::new_with_epoch(Some(true), "29");
    let budgets = Budgets::default();
    let mut held = Vec::new();
    for _ in 0..MAX_CONTROL_OPERATIONS {
        held.push(
            fixture
                .runtime
                .budgets
                .reserve(Resource::Control, 1)
                .unwrap(),
        );
        held.push(budgets.reserve(Resource::Control, 1).unwrap());
    }
    let other_clients: Vec<_> = (1..MAX_CLIENTS)
        .map(|_| ConnectionPermit::reserve(&budgets).unwrap())
        .collect();
    let (stream, permit, info, server, ssh) = fixture
        .connect_info(StreamRole::Files, CancellationToken::new(), &budgets)
        .await;
    assert_ne!(info.policy_epoch.get().to_string(), fixture.scope().epoch);
    let account = CancellationToken::new();
    let guard = OrdinaryAccountGuard::new(account.clone(), Arc::new(|| Ok(())));
    let mut files = open_authenticated(
        stream,
        permit,
        info.clone(),
        guard,
        &CancellationToken::new(),
        None,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(files.scope(), &fixture.scope());
    assert_eq!(files.host_info(), &info);
    assert!(ConnectionPermit::reserve(&budgets).is_err());
    std::fs::write(fixture.root.join("source"), b"fresh scope").unwrap();
    let directory = files.client().open_directory("/").await.unwrap();
    assert!(files
        .client()
        .read_directory(&directory, 64)
        .await
        .unwrap()
        .entries
        .iter()
        .any(|entry| entry.name == "source"));
    files.client().close(&directory).await.unwrap();
    let mut output = Vec::new();
    files
        .client()
        .download("/source", &mut output)
        .await
        .unwrap();
    assert_eq!(output, b"fresh scope");
    files
        .client()
        .upload("/uploaded", 3, None, &mut &b"new"[..])
        .await
        .unwrap();
    assert_eq!(
        std::fs::read(fixture.root.join("uploaded")).unwrap(),
        b"new"
    );
    fixture.assert_no_session_effect();
    files.client().cancel();
    assert!(!account.is_cancelled());
    let released = ConnectionPermit::reserve(&budgets).unwrap();
    drop(released);
    drop(other_clients);
    assert!(server.await.unwrap().is_err());
    ssh.abort();
}

#[tokio::test]
async fn ordinary_files_connector_close_isolated_and_current_account_fences_existing_operations() {
    use crate::host_client::ordinary::{files::open_authenticated, OrdinaryAccountGuard};
    let fixture = FilesFixture::new(Some(true));
    let account = CancellationToken::new();
    let current = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let checked = current.clone();
    let guard = OrdinaryAccountGuard::new(
        account.clone(),
        Arc::new(move || {
            if checked.load(std::sync::atomic::Ordering::SeqCst) {
                Ok(())
            } else {
                Err(ContractError::Stale)
            }
        }),
    );
    let mut opened = Vec::new();
    let mut tasks = Vec::new();
    for _ in 0..2 {
        let (stream, permit, info, server, ssh) = fixture
            .connect_info(
                StreamRole::Files,
                CancellationToken::new(),
                &Budgets::default(),
            )
            .await;
        opened.push(
            open_authenticated(
                stream,
                permit,
                info,
                guard.clone(),
                &CancellationToken::new(),
                None,
            )
            .await
            .unwrap()
            .unwrap(),
        );
        tasks.push((server, ssh));
    }
    opened[0].client().cancel();
    assert!(!account.is_cancelled());
    opened[1].client().ping().await.unwrap();
    current.store(false, std::sync::atomic::Ordering::SeqCst);
    assert!(matches!(
        opened[1].client().mkdir("/must-not-create").await,
        Err(crate::file_client::Error::Cancelled)
    ));
    assert!(account.is_cancelled());
    assert!(!fixture.root.join("must-not-create").exists());
    assert!(opened[1].check_current().is_err());
    for (server, ssh) in tasks {
        assert!(server.await.unwrap().is_err());
        ssh.abort();
    }
    fixture.assert_no_session_effect();
}

#[tokio::test]
async fn ordinary_files_connector_off_is_not_failure_and_pinned_scope_never_rebinds() {
    use crate::host_client::ordinary::{files::open_authenticated, OrdinaryAccountGuard};
    let off = FilesFixture::new(None);
    let (stream, permit, info, server, ssh) = off
        .connect_info(
            StreamRole::Files,
            CancellationToken::new(),
            &Budgets::default(),
        )
        .await;
    let guard = || OrdinaryAccountGuard::new(CancellationToken::new(), Arc::new(|| Ok(())));
    assert!(open_authenticated(
        stream,
        permit,
        info,
        guard(),
        &CancellationToken::new(),
        None
    )
    .await
    .unwrap()
    .is_none());
    assert!(server.await.unwrap().is_ok());
    ssh.abort();
    let fixture = FilesFixture::new(Some(false));
    for changed in ["host", "installation", "epoch"] {
        let mut pinned = fixture.scope();
        match changed {
            "host" => pinned.host = Default::default(),
            "installation" => pinned.installation = Default::default(),
            _ => pinned.epoch = "2".into(),
        }
        let (stream, permit, info, server, ssh) = fixture
            .connect_info(
                StreamRole::Files,
                CancellationToken::new(),
                &Budgets::default(),
            )
            .await;
        assert!(matches!(
            open_authenticated(
                stream,
                permit,
                info,
                guard(),
                &CancellationToken::new(),
                Some(&pinned)
            )
            .await,
            Err(crate::host_client::ordinary::FilesError::Files(
                crate::file_client::Error::Protocol
            ))
        ));
        assert!(server.await.unwrap().is_err());
        ssh.abort();
    }
    let (stream, permit, info, server, ssh) = fixture
        .connect_info(
            StreamRole::Files,
            CancellationToken::new(),
            &Budgets::default(),
        )
        .await;
    let mut files = open_authenticated(
        stream,
        permit,
        info,
        guard(),
        &CancellationToken::new(),
        Some(&fixture.scope()),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(!files.client().capabilities().write);
    assert!(files.client().mkdir("/denied").await.is_err());
    files.client().cancel();
    assert!(server.await.unwrap().is_err());
    ssh.abort();
    fixture.assert_no_session_effect();
}

#[tokio::test]
async fn ordinary_files_connector_cancelled_or_stale_open_never_publishes_a_handle() {
    use crate::host_client::ordinary::{files::open_authenticated, OrdinaryAccountGuard};
    let fixture = FilesFixture::new(Some(false));
    for stale in [false, true] {
        let (stream, permit, info, server, ssh) = fixture
            .connect_info(
                StreamRole::Files,
                CancellationToken::new(),
                &Budgets::default(),
            )
            .await;
        let cancel = CancellationToken::new();
        if !stale {
            cancel.cancel();
        }
        let guard = OrdinaryAccountGuard::new(
            CancellationToken::new(),
            Arc::new(move || {
                if stale {
                    Err(ContractError::Stale)
                } else {
                    Ok(())
                }
            }),
        );
        assert!(
            open_authenticated(stream, permit, info, guard, &cancel, None)
                .await
                .is_err()
        );
        assert!(server.await.unwrap().is_err());
        ssh.abort();
    }
    fixture.assert_no_session_effect();
}

#[tokio::test]
async fn ordinary_runtime_advertises_independent_termination_consent_on_real_control_channel() {
    use crate::ordinary_auth::OrdinaryDeviceKey;
    for (creation, termination) in [(false, false), (false, true), (true, false), (true, true)] {
        let fixture = Fixture::new();
        let mut policy = ordinary_policy(&fixture);
        policy.session.capabilities.explicit_end = termination;
        policy.session.capabilities.creation_allowed = creation;
        policy.session.capabilities.ensure = true;
        policy.session.capabilities.create = true;
        let source = Arc::new(OrdinaryFixturePolicy {
            policy: std::sync::Mutex::new(policy.clone()),
            observations: 0.into(),
            refuse_observation: false.into(),
        });
        let sessions =
            SessionControl::with_helper(&fixture.root, &std::env::current_exe().unwrap()).unwrap();
        let runtime = Arc::new(HostRuntime::new(sessions, source));
        let (client, stream, ssh) = crate::relay_host::tests::admitted_ordinary_pair(
            fixture.ssh_key.clone(),
            policy.host_info.route.clone(),
        )
        .await;
        let server =
            tokio::spawn(
                async move { runtime.serve_stream(stream, CancellationToken::new()).await },
            );
        let route = policy.host_info.route.clone();
        let expected = route.clone();
        let (client, permit, info) = authenticate_ordinary_client_using_guard(
            client,
            ConnectionPermit::reserve(&Budgets::default()).unwrap(),
            route,
            StreamRole::Control,
            CancellationToken::new(),
            move |stream, challenge| {
                OrdinaryDeviceKey::from_seed(&[31; 32]).prove(
                    stream,
                    &expected,
                    challenge,
                    StreamRole::Control,
                )
            },
            || Ok(()),
        )
        .await
        .unwrap();
        let binding = Binding::new(
            info.route.host.host,
            "github:runtime-test".into(),
            "ordinary-runtime-test".into(),
        )
        .unwrap();
        let mut client = ControlClient::on_authenticated_stream(client, binding, permit);
        let inventory = crate::host_client::inventory_authenticated(
            &mut client,
            OperationId::new(),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(inventory.capabilities.explicit_end, termination);
        assert_eq!(inventory.capabilities.creation_allowed, creation);
        assert!(!inventory.capabilities.temporary);
        assert!(inventory.sessions.is_empty() && inventory.profiles.is_empty());
        drop(client);
        let _ = tokio::time::timeout(Duration::from_secs(2), server)
            .await
            .unwrap();
        ssh.abort();
    }
}
