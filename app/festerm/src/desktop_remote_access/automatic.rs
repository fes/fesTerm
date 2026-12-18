//! Bounded foreground maintenance composed from the existing protected operations.
//! A checkpoint grants no native authority: every step reuses exact scope checks.
use super::*;
use festerm_sessiond::private_storage as storage;
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{fs::File, io, path::Path};

const RECORD: &str = "desktop-access-maintenance.json";
const LOCK: &str = "desktop-access-maintenance.lock";
const LIMIT: usize = 128 * 1024;
const MAX_STEPS: usize = 6;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    schema: u16,
    desired: bool,
    expected: Snapshot,
    approved: Settings,
    release: String,
    target_version: String,
    in_flight: bool,
}

struct Journal {
    directory: File,
    lock: File,
}
impl Drop for Journal {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.lock);
    }
}
impl Journal {
    fn open(root: &Path) -> Result<Option<Self>, Failure> {
        let directory = match storage::private_directory(root, false) {
            Ok(directory) => directory,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Failure::PrivateStorage),
        };
        let lock = storage::open_trusted_lock(&directory, Path::new(LOCK))
            .map_err(|_| Failure::PrivateStorage)?;
        FileExt::try_lock_exclusive(&lock).map_err(|_| Failure::Busy)?;
        Ok(Some(Self { directory, lock }))
    }
    fn read(&self) -> Result<Option<Intent>, Failure> {
        let bytes = match storage::read_private(&self.directory, Path::new(RECORD), LIMIT) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Failure::PrivateStorage),
        };
        let intent: Intent = serde_json::from_slice(&bytes)
            .map_err(|_| Failure::Maintenance(MaintenanceIssue::Invalid))?;
        intent
            .approved
            .validate()
            .map_err(|_| Failure::Maintenance(MaintenanceIssue::Invalid))?;
        if intent.schema != 1
            || intent.target_version.is_empty()
            || intent.target_version.len() > 32
        {
            return Err(Failure::Maintenance(MaintenanceIssue::Invalid));
        }
        Ok(Some(intent))
    }
    fn write(&self, intent: &Intent) -> Result<(), Failure> {
        let bytes = serde_json::to_vec(intent).map_err(|_| Failure::PrivateStorage)?;
        if bytes.len() > LIMIT {
            return Err(Failure::PrivateStorage);
        }
        storage::replace_private(&self.directory, Path::new(RECORD), &bytes)
            .map_err(|_| Failure::PrivateStorage)
    }
    fn clear(&self) -> Result<(), Failure> {
        storage::remove_private_file(&self.directory, Path::new(RECORD))
            .map_err(|_| Failure::PrivateStorage)
    }
}

fn release_identity(report: &Report) -> String {
    // ReleaseMetadata contains public provenance paths, hashes and versions only.
    format!("{:?}", report.release)
}
fn exact(intent: &Intent, report: &Report) -> bool {
    intent.target_version == festerm_host_setup::VERSION
        && matches!(&report.scope, Scope::Present(snapshot) if **snapshot == intent.expected)
        && release_identity(report) == intent.release
}

fn issue(intent: &Intent, report: &Report) -> Option<MaintenanceIssue> {
    let Scope::Present(snapshot) = &report.scope else {
        return Some(MaintenanceIssue::ScopeChanged);
    };
    if !same_identity(&intent.expected, snapshot) {
        Some(MaintenanceIssue::ScopeChanged)
    } else if intent.in_flight {
        Some(MaintenanceIssue::Interrupted)
    } else if **snapshot != intent.expected {
        Some(MaintenanceIssue::HostChanged)
    } else if intent.target_version != festerm_host_setup::VERSION {
        Some(MaintenanceIssue::TargetVersionChanged)
    } else if release_identity(report) != intent.release {
        Some(MaintenanceIssue::ReleaseChanged)
    } else {
        None
    }
}

pub(super) fn refresh_report(root: &Path, mut report: Report) -> Result<Report, Failure> {
    // Maintenance metadata is separate from the freshly protected host scope.
    // A damaged private record must not erase the exact target for revocation.
    let annotated = (|| {
        if let Some(journal) = Journal::open(root)? {
            if let Some(intent) = journal.read()? {
                if matches!(&report.scope, Scope::Present(snapshot) if
                    snapshot.phase == Phase::Removed
                        && snapshot.binding.is_some()
                        && same_identity(&intent.expected, snapshot))
                {
                    if report.failure.is_some() {
                        return Ok(None);
                    }
                    // The lifecycle tombstone is proof of authenticated cloud
                    // absence and native cleanup. It cannot enable a host or
                    // start a shell; only this matching maintenance record can go.
                    // Release metadata is normally absent once the native
                    // registration is removed; a known pending replacement still fences it.
                    if report.release.is_some() {
                        settled_release(&report)?;
                    }
                    journal.clear()?;
                    return Ok(None);
                }
                if let Some(issue) = issue(&intent, &report) {
                    return Err(Failure::Maintenance(issue));
                }
                return Ok(Some(intent.desired));
            }
        }
        Ok(None)
    })();
    match annotated {
        Ok(desired) => report.automatic_desired = desired,
        Err(error) => {
            report.automatic_desired = None;
            report.failure = Some(error);
        }
    }
    Ok(report)
}

fn same_identity(original: &Snapshot, current: &Snapshot) -> bool {
    original.installation == current.installation
        && original.binding == current.binding
        && original.origin == current.origin
}

fn settled_release(current: &Report) -> Result<(), Failure> {
    let release = current.release.as_ref().ok_or(Failure::UpdateBlocked)?;
    if release.replacement.as_ref().is_some_and(|update| {
        matches!(
            update.state,
            festerm_host_setup::services::ReplacementState::Prepared
                | festerm_host_setup::services::ReplacementState::Applying
        )
    }) {
        return Err(Failure::UpdateIncomplete);
    }
    Ok(())
}

pub(super) fn restore_cleanup(
    request: Request,
    cancel: &CancellationToken,
    progress: SyncSender<Progress>,
) -> Result<Report, Failure> {
    restore_cleanup_with(request, cancel, progress, native::execute_step)
}

fn restore_cleanup_with(
    request: Request,
    cancel: &CancellationToken,
    progress: SyncSender<Progress>,
    step: impl FnOnce(Request, &CancellationToken, SyncSender<Progress>) -> Result<Report, Failure>,
) -> Result<Report, Failure> {
    if cancel.is_cancelled() {
        return Err(Failure::Cancelled);
    }
    let Scope::Present(expected) = &request.expected else {
        return Err(Failure::ScopeChanged);
    };
    if request.operation != Operation::RestoreHost
        || expected.origin != Origin::Desktop
        || expected.phase != Phase::CleanupPending
        || expected.binding.is_none()
    {
        return Err(Failure::Reconciliation);
    }
    let journal = Journal::open(&request.root)?.ok_or(Failure::ScopeChanged)?;
    let intent = journal.read()?;
    if intent.as_ref().is_some_and(|intent| {
        !same_identity(&intent.expected, expected) || intent.expected.epoch >= expected.epoch
    }) {
        return Err(Failure::Maintenance(MaintenanceIssue::ScopeChanged));
    }
    let expected = expected.clone();
    let mut report = step(request, cancel, progress)?;
    if report.failure.is_none() {
        if !matches!(&report.scope, Scope::Present(current)
            if same_identity(&expected, current)
                && current.phase == Phase::Disabled
                && Some(current.epoch) == expected.epoch.checked_add(1)
                && current.settings == expected.settings)
        {
            return Err(Failure::ScopeChanged);
        }
        // Only a completed deny-only restore can retire old maintenance.
        // If interrupted here, its older epoch can never replay and the
        // existing Abandon Maintenance review can discard it while Disabled.
        if intent.is_some() {
            report.failure = journal.clear().err();
        }
    }
    report.automatic_desired = None;
    Ok(report)
}

pub(super) fn abandon(
    request: Request,
    cancel: &CancellationToken,
    progress: SyncSender<Progress>,
) -> Result<Report, Failure> {
    abandon_with(request, cancel, progress, native::execute_step)
}

fn abandon_with(
    mut request: Request,
    cancel: &CancellationToken,
    progress: SyncSender<Progress>,
    mut step: impl FnMut(Request, &CancellationToken, SyncSender<Progress>) -> Result<Report, Failure>,
) -> Result<Report, Failure> {
    if request.operation != Operation::AbandonMaintenance || cancel.is_cancelled() {
        return Err(Failure::Cancelled);
    }
    let expected = request.expected.clone();
    let journal = Journal::open(&request.root)?.ok_or(Failure::Reconciliation)?;
    let intent = journal.read()?.ok_or(Failure::Reconciliation)?;
    request.operation = Operation::Refresh;
    let mut current = step(request, cancel, progress)?;
    if current.failure.is_some() {
        return Ok(current);
    }
    if current.scope != expected {
        return Err(Failure::ScopeChanged);
    }
    let Scope::Present(snapshot) = &current.scope else {
        return Err(Failure::ScopeChanged);
    };
    if snapshot.phase != Phase::Disabled
        || snapshot.pending_ticket().is_some()
        || snapshot.installation != intent.expected.installation
        || snapshot.binding != intent.expected.binding
        || snapshot.origin != intent.expected.origin
    {
        return Err(Failure::Reconciliation);
    }
    settled_release(&current)?;
    if cancel.is_cancelled() {
        return Err(Failure::Cancelled);
    }
    // Only this foreground request's private maintenance metadata is removed.
    // Native lifecycle tickets, update receipts and the host remain untouched.
    journal.clear()?;
    current.automatic_desired = None;
    Ok(current)
}

pub(super) fn execute(
    request: Request,
    cancel: &CancellationToken,
    progress: SyncSender<Progress>,
) -> Result<Report, Failure> {
    execute_with(request, cancel, progress, native::execute_step)
}

fn execute_with(
    mut request: Request,
    cancel: &CancellationToken,
    progress: SyncSender<Progress>,
    mut step: impl FnMut(Request, &CancellationToken, SyncSender<Progress>) -> Result<Report, Failure>,
) -> Result<Report, Failure> {
    let (desired, reviewed) = match request.operation {
        Operation::ApplyAccess(desired) => (desired, false),
        Operation::ApplyReviewedAccess(desired) => (desired, true),
        _ => return Err(Failure::InvalidDraft),
    };
    if cancel.is_cancelled() {
        return Err(Failure::Cancelled);
    }
    // Revocation never depends on an edited file path or new permission draft.
    if desired {
        // Resolve account-home paths only on the worker, before any service change.
        request
            .draft
            .files
            .resolve_start_in(|| {
                #[cfg(unix)]
                {
                    festerm_unix_security::current_user_home()
                }
                #[cfg(windows)]
                {
                    festerm_windows_security::current_user_profile_and_path().map(|(home, _)| home)
                }
            })
            .map_err(|_| Failure::FileAccessReview)?;
    }
    let mut observation = request.clone();
    observation.operation = Operation::Refresh;
    let mut current = step(observation, cancel, progress.clone())?;
    if current.failure.is_some()
        && (desired
            || !matches!(
                current.failure,
                Some(
                    Failure::Observation {
                        boundary: ObservationBoundary::RunHistory,
                        ..
                    } | Failure::Reconciliation
                        | Failure::Maintenance(
                            MaintenanceIssue::Interrupted
                                | MaintenanceIssue::HostChanged
                                | MaintenanceIssue::ReleaseChanged
                                | MaintenanceIssue::TargetVersionChanged
                                | MaintenanceIssue::Invalid
                        )
                )
            ))
    {
        return Ok(current);
    }
    // A caller must approve the observed scope. Refresh does not convert an
    // outdated view into permission to mutate an unrelated installation.
    if current.scope != request.expected {
        return Err(Failure::ScopeChanged);
    }
    if matches!(&current.scope, Scope::Present(snapshot) if snapshot.phase == Phase::CleanupPending)
    {
        if current.failure.is_none() {
            current.failure = Some(Failure::Reconciliation);
        }
        return Ok(current);
    }
    if !desired
        && matches!(&current.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Removed)
    {
        return Ok(current);
    }
    let journal = match Journal::open(&request.root) {
        Ok(journal) => journal,
        Err(error) if !desired && error != Failure::Busy => {
            return revoke_with_damaged_metadata(
                request, current, cancel, progress, &mut step, error,
            );
        }
        Err(error) => return Err(error),
    };
    let mut intent = match journal.as_ref().map(Journal::read).transpose() {
        Ok(intent) => intent.flatten(),
        Err(error) if !desired => {
            return revoke_with_damaged_metadata(
                request, current, cancel, progress, &mut step, error,
            );
        }
        Err(error) => return Err(error),
    };
    if let Some(retained) = &mut intent {
        if !desired {
            // Revocation may fence the CURRENT exact host even across an
            // interrupted checkpoint, but may never choose a replacement host.
            let Scope::Present(snapshot) = &current.scope else {
                return Err(Failure::ScopeChanged);
            };
            if !same_identity(&retained.expected, snapshot) || snapshot.binding.is_none() {
                return Err(Failure::ScopeChanged);
            }
            retained.desired = false;
            retained.expected = (**snapshot).clone();
            retained.release = release_identity(&current);
            retained.in_flight = true;
            let journal = journal.as_ref().ok_or(Failure::PrivateStorage)?;
            if let Err(error) = journal.write(retained) {
                return revoke_with_damaged_metadata(
                    request, current, cancel, progress, &mut step, error,
                );
            }
            if snapshot.phase != Phase::Disabled {
                if cancel.is_cancelled() {
                    return Err(Failure::Cancelled);
                }
                let mut disable = request.clone();
                disable.operation = Operation::Disable;
                disable.expected = current.scope.clone();
                disable.release = current.release.clone();
                current = step(disable, cancel, progress)?;
                if current.failure.is_some() || cancel.is_cancelled() {
                    return Ok(current);
                }
            }
            let Scope::Present(after) = &current.scope else {
                return Err(Failure::ScopeChanged);
            };
            if !same_identity(&retained.expected, after)
                || after.phase != Phase::Disabled
                || after.pending_ticket().is_some()
            {
                return Err(Failure::Reconciliation);
            }
            settled_release(&current)?;
            journal.clear()?;
            current.automatic_desired = None;
            return Ok(current);
        }
        if !exact(retained, &current) || retained.in_flight {
            current.failure = Some(
                issue(retained, &current).map_or(Failure::Reconciliation, Failure::Maintenance),
            );
            return Ok(current);
        }
        if reviewed
            && request
                .draft
                .settings()
                .map_err(|_| Failure::InvalidDraft)?
                != retained.approved
        {
            current.failure = Some(Failure::ScopeChanged);
            return Ok(current);
        }
        // Only the originally approved policy may finish retained work.
        apply_settings(&mut request.draft, &retained.approved);
    }
    let mut enabled_start: Option<Arc<Snapshot>> = None;
    for _ in 0..MAX_STEPS {
        if cancel.is_cancelled() {
            current.failure = Some(Failure::Cancelled);
            return Ok(current);
        }
        let operation = next_operation(desired, &request.draft, &current)?;
        // Only this invocation's successful Enable may avoid a second Start.
        // All normal version, settings and account gates above still apply;
        // optional missing/stale history must not replay the completed effect.
        let operation = operation.filter(|operation| {
            *operation != Operation::Start
                || !enabled_start.as_ref().is_some_and(|expected| {
                    current.setup_complete
                        && expected.settings.ordinary_access == OrdinaryAccess::ProviderOwner
                        && matches!(&current.scope, Scope::Present(now) if now == expected)
                })
        });
        let Some(operation) = operation else {
            if intent.is_some() {
                journal.as_ref().ok_or(Failure::PrivateStorage)?.clear()?;
            }
            current.automatic_desired = None;
            return Ok(current);
        };
        let Scope::Present(snapshot) = &current.scope else {
            // Only a direct explicit request can enable an absent host. There
            // is no persisted maintenance intent for a not-yet-bound identity.
            if operation != Operation::Enable || intent.is_some() {
                return Err(Failure::ScopeChanged);
            }
            let mut enable = request.clone();
            enable.operation = operation;
            enable.expected = current.scope.clone();
            enable.release = current.release.clone();
            return step(enable, cancel, progress);
        };
        if operation == Operation::Disable && desired && intent.is_none() {
            let approved = request
                .draft
                .settings()
                .map_err(|_| Failure::InvalidDraft)?;
            approved.validate().map_err(|_| Failure::InvalidDraft)?;
            intent = Some(Intent {
                schema: 1,
                desired,
                expected: (**snapshot).clone(),
                approved,
                release: release_identity(&current),
                target_version: festerm_host_setup::VERSION.into(),
                in_flight: false,
            });
        }
        if let Some(retained) = &mut intent {
            // Persist the gap BEFORE mutation. A process death after this point
            // cannot silently substitute a new operation or guess its result.
            retained.in_flight = true;
            journal
                .as_ref()
                .ok_or(Failure::PrivateStorage)?
                .write(retained)?;
        }
        let mut next = request.clone();
        next.operation = operation;
        next.expected = current.scope.clone();
        next.release = current.release.clone();
        let reviewed_start =
            (reviewed && operation == Operation::Start).then(|| next.expected.clone());
        current = step(next, cancel, progress.clone())?;
        if current.failure.is_some() || cancel.is_cancelled() {
            return Ok(current);
        }
        if let Some(expected) = reviewed_start {
            if current.scope != expected {
                return Err(Failure::ScopeChanged);
            }
            // Start returned successfully; readiness is read-only controller work.
            if intent.is_some() {
                journal.as_ref().ok_or(Failure::PrivateStorage)?.clear()?;
            }
            current.automatic_desired = None;
            return Ok(current);
        }
        enabled_start = if operation == Operation::Enable {
            current.enable_start_scope.take()
        } else {
            None
        };
        if let Some(retained) = &mut intent {
            let Scope::Present(after) = &current.scope else {
                return Err(Failure::ScopeChanged);
            };
            if after.installation != retained.expected.installation
                || after.binding != retained.expected.binding
                || after.origin != retained.expected.origin
            {
                return Err(Failure::ScopeChanged);
            }
            retained.expected = (**after).clone();
            retained.release = release_identity(&current);
            retained.in_flight = false;
            journal
                .as_ref()
                .ok_or(Failure::PrivateStorage)?
                .write(retained)?;
            current.automatic_desired = Some(desired);
        }
    }
    current.failure = Some(Failure::Reconciliation);
    Ok(current)
}

fn revoke_with_damaged_metadata(
    mut request: Request,
    mut current: Report,
    cancel: &CancellationToken,
    progress: SyncSender<Progress>,
    step: &mut impl FnMut(Request, &CancellationToken, SyncSender<Progress>) -> Result<Report, Failure>,
    maintenance_failure: Failure,
) -> Result<Report, Failure> {
    // Authority comes solely from this explicit OFF and its exact fresh scope.
    // Corrupt metadata supplies no identity, desired state or cleanup authority.
    let Scope::Present(snapshot) = &current.scope else {
        return Err(Failure::ScopeChanged);
    };
    if snapshot.phase != Phase::Disabled {
        if cancel.is_cancelled() {
            return Err(Failure::Cancelled);
        }
        request.operation = Operation::Disable;
        request.expected = current.scope.clone();
        request.release = current.release.clone();
        current = step(request, cancel, progress)?;
    }
    current.automatic_desired = None;
    if current.failure.is_none()
        || matches!(
            current.failure,
            Some(
                Failure::Reconciliation
                    | Failure::Maintenance(MaintenanceIssue::Invalid)
                    | Failure::Observation {
                        boundary: ObservationBoundary::RunHistory,
                        ..
                    }
            )
        )
    {
        current.failure = Some(maintenance_failure);
    }
    // Leave every maintenance byte in place for explicit local recovery.
    Ok(current)
}

fn apply_settings(draft: &mut Draft, settings: &Settings) {
    draft.friendly_name = settings.friendly_name.clone();
    draft.allow_creation = settings.allow_creation;
    draft.allow_session_termination = settings.allow_session_termination;
    draft.ordinary_access = settings.ordinary_access;
    draft.startup_at_sign_in = settings.startup == Startup::UserSignIn;
    draft.files = FileAccessDraft::from_policy(settings.filesystem.as_ref());
}

pub(super) fn repair_step(view: &View, desired: bool) -> Result<Option<Operation>, Failure> {
    if matches!(&view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::CleanupPending) {
        return match view.failure {
            Some(failure) if !failure.cleanup_retryable() => Err(failure),
            _ => Ok(Some(Operation::Uninstall)),
        };
    }
    if let Some(failure) = view.failure {
        return match failure {
            Failure::Reconciliation | Failure::CloudUncertain if matches!(&view.scope, Scope::Present(snapshot) if matches!(snapshot.phase, Phase::EnableRequested | Phase::Reconciling)) => {
                Ok(Some(Operation::Reconcile))
            }
            _ => Err(failure),
        };
    }
    if view.release.as_ref().is_some_and(|release| {
        release.replacement.as_ref().is_some_and(|replacement| {
            matches!(
                replacement.state,
                festerm_host_setup::services::ReplacementState::Prepared
                    | festerm_host_setup::services::ReplacementState::Applying
            )
        })
    }) {
        return if view.update_eligible()
            && view
                .release
                .as_ref()
                .and_then(|release| release.replacement.as_ref())
                .is_some_and(|replacement| replacement.to_version == festerm_host_setup::VERSION)
        {
            Ok(Some(Operation::Update))
        } else {
            Err(Failure::UpdateBlocked)
        };
    }
    if !desired
        && matches!(&view.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Removed)
    {
        return Ok(None);
    }
    let report = Report {
        scope: view.scope.clone(),
        release: view.release.clone(),
        last_run: view.last_run,
        ..Report::default()
    };
    match next_operation(desired, &view.draft, &report)? {
        Some(Operation::Disable | Operation::Update) => Ok(Some(Operation::ApplyAccess(desired))),
        Some(Operation::Enable) => Ok(Some(Operation::Enable)),
        Some(Operation::Start) => {
            // A missing history is not proof that a host needs restarting.
            match view.last_run {
                Some(
                    festerm_host_setup::controller::RunState::Stopped
                    | festerm_host_setup::controller::RunState::Failed,
                ) => Ok(Some(Operation::Start)),
                _ => Err(Failure::NativeObservationUnqualified),
            }
        }
        None if desired
            && view.last_run == Some(festerm_host_setup::controller::RunState::Starting) =>
        {
            Ok(Some(Operation::Refresh))
        }
        None if desired
            && view.last_run != Some(festerm_host_setup::controller::RunState::Listening) =>
        {
            Err(Failure::NativeObservationUnqualified)
        }
        step => Ok(step),
    }
}

fn next_operation(
    desired: bool,
    draft: &Draft,
    report: &Report,
) -> Result<Option<Operation>, Failure> {
    let snapshot = match &report.scope {
        Scope::Absent if desired => return Ok(Some(Operation::Enable)),
        Scope::Absent => return Ok(None),
        Scope::Unobserved => return Err(Failure::RefreshFirst),
        Scope::Present(snapshot) => snapshot,
    };
    if snapshot.phase == Phase::CleanupPending {
        return Err(Failure::Reconciliation);
    }
    if snapshot.phase == Phase::Removed && !desired {
        return Ok(None);
    }
    if !desired && snapshot.phase != Phase::Disabled {
        return Ok(Some(Operation::Disable));
    }
    if !matches!(snapshot.phase, Phase::Disabled | Phase::Provisioned) {
        return Err(Failure::Reconciliation);
    }
    if snapshot.binding.as_ref().is_some_and(|binding| {
        binding.account.strip_prefix("github:") != Some(draft.account.as_str())
    }) && desired
    {
        return Err(Failure::ScopeChanged);
    }
    let update = report
        .release
        .as_ref()
        .is_some_and(|release| release.update_available(festerm_host_setup::VERSION));
    let settings_changed =
        desired && draft.settings().map_err(|_| Failure::InvalidDraft)? != snapshot.settings;
    if snapshot.phase == Phase::Provisioned && (update || settings_changed) {
        return Ok(Some(Operation::Disable));
    }
    if update {
        return Ok(Some(Operation::Update));
    }
    if !desired {
        return Ok(None);
    }
    if snapshot.phase == Phase::Disabled {
        return Ok(Some(Operation::Enable));
    }
    // Missing or older/newer version metadata cannot authorize starting an
    // unqualified service. Update does its own signed provenance checks.
    if report
        .release
        .as_ref()
        .is_none_or(|release| release.recorded_version != festerm_host_setup::VERSION)
    {
        return Err(Failure::UpdateBlocked);
    }
    match report.last_run {
        Some(
            festerm_host_setup::controller::RunState::Listening
            | festerm_host_setup::controller::RunState::Starting,
        ) => Ok(None),
        _ => Ok(Some(Operation::Start)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use festerm_host_setup::lifecycle::{Binding, Origin, Store};

    fn fixture(root: &Path, enabled: bool, version: &str) -> (Request, Report) {
        let draft = Draft {
            account: "42".into(),
            ..Draft::default()
        };
        // The private fixture helper creates an empty directory. Production
        // Store::create correctly refuses existing recordless directories, so
        // remove only this test-owned empty entry before exercising real setup.
        std::fs::remove_dir(root).unwrap();
        let store = Store::create(root, Origin::Desktop, draft.settings().unwrap()).unwrap();
        let mut snapshot = store.snapshot().unwrap();
        snapshot.phase = if enabled {
            Phase::Provisioned
        } else {
            Phase::Disabled
        };
        snapshot.binding = Some(Binding {
            host_id: "00000000-0000-4000-8000-000000000001".into(),
            account: "github:42".into(),
            qualified_tunnel: "cluster/tunnel".into(),
            cloud_incarnation: "incarnation".into(),
            host_key_fingerprint: "fingerprint".into(),
        });
        let scope = Scope::Present(Arc::new(snapshot));
        let release = Some(festerm_host_setup::services::ReleaseMetadata {
            recorded_version: version.into(),
            replacement: None,
        });
        (
            Request {
                metadata_review: None,
                metadata_cancel: None,
                operation: Operation::ApplyAccess(enabled),
                expected: scope.clone(),
                draft,
                root: root.to_owned(),
                cancel_fence: false,
                owned: Arc::new(Mutex::new(None)),
                owner_revision: None,
                sharing: None,
                release: release.clone(),
                bound_enable_discard: None,
            },
            Report {
                scope,
                release,
                last_run: Some(festerm_host_setup::controller::RunState::Listening),
                ..Report::default()
            },
        )
    }

    fn report_copy(report: &Report) -> Report {
        Report {
            scope: report.scope.clone(),
            release: report.release.clone(),
            last_run: report.last_run,
            ..Report::default()
        }
    }

    fn retained(state: &Report) -> Intent {
        let Scope::Present(snapshot) = &state.scope else {
            panic!("snapshot");
        };
        Intent {
            schema: 1,
            desired: true,
            expected: (**snapshot).clone(),
            approved: snapshot.settings.clone(),
            release: release_identity(state),
            target_version: festerm_host_setup::VERSION.into(),
            in_flight: false,
        }
    }

    fn pending_replacement(
        state: festerm_host_setup::services::ReplacementState,
    ) -> festerm_host_setup::services::ReplacementReport {
        festerm_host_setup::services::ReplacementReport {
            operation: "original-update".into(),
            from_version: "0.0.1".into(),
            to_version: festerm_host_setup::VERSION.into(),
            state,
            previous_provenance: None,
            candidate_provenance: None,
            candidate_executable: PathBuf::from("fixture-host"),
            candidate_bundle_sha256: "a".repeat(64),
            meaning: "fixture",
        }
    }

    #[test]
    fn maintenance_refresh_classifies_retained_work_without_replaying_or_exposing_versions() {
        for (case, issue) in [
            ("interrupted", MaintenanceIssue::Interrupted),
            ("host", MaintenanceIssue::HostChanged),
            ("foreign", MaintenanceIssue::ScopeChanged),
            ("release", MaintenanceIssue::ReleaseChanged),
            ("target", MaintenanceIssue::TargetVersionChanged),
        ] {
            let directory = storage::private_test_directory();
            let (_, mut state) = fixture(directory.path(), false, festerm_host_setup::VERSION);
            let mut intent = retained(&state);
            if case == "interrupted" {
                intent.in_flight = true;
                let Scope::Present(snapshot) = &mut state.scope else {
                    unreachable!()
                };
                let snapshot = Arc::make_mut(snapshot);
                snapshot.phase = Phase::CleanupPending;
                snapshot.epoch += 2;
            } else if case == "host" {
                let Scope::Present(snapshot) = &mut state.scope else {
                    unreachable!()
                };
                Arc::make_mut(snapshot).epoch += 1;
            } else if case == "foreign" {
                let Scope::Present(snapshot) = &mut state.scope else {
                    unreachable!()
                };
                Arc::make_mut(snapshot).binding.as_mut().unwrap().account = "github:99".into();
            } else if case == "release" {
                intent.release = "private-release-path".into();
            } else {
                intent.target_version = "99.99.99".into();
            }
            Journal::open(directory.path())
                .unwrap()
                .unwrap()
                .write(&intent)
                .unwrap();
            let private = storage::private_directory(directory.path(), false).unwrap();
            let before = storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap();
            let refreshed = refresh_report(directory.path(), report_copy(&state)).unwrap();
            assert_eq!(refreshed.scope, state.scope, "{case}");
            assert_eq!(
                refreshed.failure,
                Some(Failure::Maintenance(issue)),
                "{case}"
            );
            assert_eq!(refreshed.automatic_desired, None, "{case}");
            assert!(!issue.notice().contains("99.99.99"));
            assert!(!issue.message().contains("private-release-path"));
            assert_eq!(
                storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap(),
                before
            );
        }
    }

    #[test]
    fn maintenance_removed_retires_only_matching_metadata_after_native_settlement() {
        use festerm_host_setup::services::ReplacementState;
        for case in [
            "settled",
            "missing_release",
            "older_target",
            "not_in_flight",
            "foreign_installation",
            "foreign_binding",
            "foreign_origin",
            "unbound",
            "prepared",
            "applying",
            "observation",
            "cleanup_pending",
        ] {
            let directory = storage::private_test_directory();
            let (_, mut state) = fixture(directory.path(), false, festerm_host_setup::VERSION);
            let mut intent = retained(&state);
            intent.in_flight = case != "not_in_flight";
            if case == "older_target" {
                intent.target_version = "0.0.1".into();
            }
            Journal::open(directory.path())
                .unwrap()
                .unwrap()
                .write(&intent)
                .unwrap();
            let private = storage::private_directory(directory.path(), false).unwrap();
            let before = storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap();
            let Scope::Present(snapshot) = &mut state.scope else {
                unreachable!()
            };
            let snapshot = Arc::make_mut(snapshot);
            snapshot.phase = if case == "cleanup_pending" {
                Phase::CleanupPending
            } else {
                Phase::Removed
            };
            snapshot.epoch += 2;
            match case {
                "foreign_installation" => snapshot.installation = uuid::Uuid::new_v4().to_string(),
                "foreign_binding" => {
                    snapshot.binding.as_mut().unwrap().account = "github:99".into()
                }
                "foreign_origin" => snapshot.origin = Origin::Headless,
                "unbound" => snapshot.binding = None,
                _ => {}
            }
            if case == "missing_release" {
                state.release = None;
            } else if matches!(case, "prepared" | "applying") {
                state.release.as_mut().unwrap().replacement =
                    Some(pending_replacement(if case == "prepared" {
                        ReplacementState::Prepared
                    } else {
                        ReplacementState::Applying
                    }));
            } else if case == "observation" {
                state.failure = Some(Failure::Observation {
                    boundary: ObservationBoundary::Scope,
                    kind: io::ErrorKind::WouldBlock,
                });
            }
            let report = refresh_report(
                directory.path(),
                Report {
                    scope: state.scope.clone(),
                    release: state.release.clone(),
                    failure: state.failure,
                    ..Report::default()
                },
            )
            .unwrap();
            let cleared = matches!(
                case,
                "settled" | "missing_release" | "older_target" | "not_in_flight"
            );
            assert_eq!(report.automatic_desired, None, "{case}");
            let journal = Journal::open(directory.path()).unwrap().unwrap();
            assert_eq!(journal.read().unwrap().is_none(), cleared, "{case}");
            if !cleared {
                assert_eq!(
                    storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap(),
                    before,
                    "{case}"
                );
            }
            assert_eq!(
                report.failure,
                match case {
                    "foreign_installation" | "foreign_binding" | "foreign_origin" | "unbound" =>
                        Some(Failure::Maintenance(MaintenanceIssue::ScopeChanged)),
                    "prepared" | "applying" => Some(Failure::UpdateIncomplete),
                    "observation" => state.failure,
                    "cleanup_pending" => Some(Failure::Maintenance(MaintenanceIssue::Interrupted)),
                    _ => None,
                },
                "{case}"
            );
        }
    }

    #[test]
    fn automatic_cleanup_pending_never_rewinds_to_disable_or_rewrites_maintenance() {
        for desired in [false, true] {
            for recorded in [false, true] {
                let directory = storage::private_test_directory();
                let (mut request, mut state) =
                    fixture(directory.path(), false, festerm_host_setup::VERSION);
                let private = storage::private_directory(directory.path(), false).unwrap();
                if recorded {
                    let mut intent = retained(&state);
                    intent.in_flight = true;
                    Journal::open(directory.path())
                        .unwrap()
                        .unwrap()
                        .write(&intent)
                        .unwrap();
                }
                let before = (recorded)
                    .then(|| storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap());
                let Scope::Present(snapshot) = &mut state.scope else {
                    unreachable!()
                };
                let snapshot = Arc::make_mut(snapshot);
                snapshot.phase = Phase::CleanupPending;
                snapshot.epoch += 2;
                request.expected = state.scope.clone();
                request.operation = Operation::ApplyAccess(desired);
                let (progress, _) = mpsc::sync_channel(8);
                let mut calls = Vec::new();
                let result = execute_with(
                    request.clone(),
                    &CancellationToken::new(),
                    progress,
                    |step, _, _| {
                        calls.push(step.operation);
                        Ok(report_copy(&state))
                    },
                )
                .unwrap();
                assert_eq!(calls, [Operation::Refresh]);
                assert_eq!(result.failure, Some(Failure::Reconciliation));
                assert_eq!(
                    next_operation(desired, &request.draft, &state),
                    Err(Failure::Reconciliation)
                );
                let journal = Journal::open(directory.path()).unwrap().unwrap();
                if let Some(before) = before {
                    assert_eq!(
                        storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap(),
                        before
                    );
                } else {
                    assert!(journal.read().unwrap().is_none());
                }
            }
        }
    }

    #[test]
    fn cleanup_restore_retires_only_superseded_matching_maintenance_after_commit() {
        for case in ["success", "interrupted", "foreign", "different result"] {
            let directory = storage::private_test_directory();
            let (mut request, mut state) =
                fixture(directory.path(), false, festerm_host_setup::VERSION);
            let mut intent = retained(&state);
            intent.desired = true;
            intent.in_flight = true;
            intent.target_version = "0.0.1".into();
            if case == "foreign" {
                intent.expected.installation = uuid::Uuid::new_v4().to_string();
            }
            Journal::open(directory.path())
                .unwrap()
                .unwrap()
                .write(&intent)
                .unwrap();
            let Scope::Present(snapshot) = &mut state.scope else {
                unreachable!()
            };
            Arc::make_mut(snapshot).epoch += 2;
            Arc::make_mut(snapshot).phase = Phase::CleanupPending;
            request.expected = state.scope.clone();
            request.operation = Operation::RestoreHost;
            let (progress, _) = mpsc::sync_channel(8);
            let result = restore_cleanup_with(
                request.clone(),
                &CancellationToken::new(),
                progress,
                |step, _, _| {
                    assert_ne!(case, "foreign");
                    assert_eq!(step.expected, request.expected);
                    assert_eq!(step.operation, Operation::RestoreHost);
                    let mut report = report_copy(&state);
                    if case == "interrupted" {
                        report.failure = Some(Failure::Cancelled);
                    } else if let Scope::Present(snapshot) = &mut report.scope {
                        let current = Arc::make_mut(snapshot);
                        current.phase = Phase::Disabled;
                        current.epoch += if case == "success" { 1 } else { 2 };
                    }
                    Ok(report)
                },
            );
            let journal = Journal::open(directory.path()).unwrap().unwrap();
            let retained = journal.read().unwrap();
            match case {
                "success" => {
                    let report = result.unwrap();
                    assert!(report.failure.is_none());
                    assert!(report.automatic_desired.is_none());
                    assert!(retained.is_none());
                }
                "interrupted" => assert_eq!(result.unwrap().failure, Some(Failure::Cancelled)),
                "foreign" => assert_eq!(
                    result.err(),
                    Some(Failure::Maintenance(MaintenanceIssue::ScopeChanged))
                ),
                "different result" => assert_eq!(result.err(), Some(Failure::ScopeChanged)),
                _ => unreachable!(),
            }
            if case != "success" {
                assert_eq!(retained.unwrap().expected, intent.expected);
            }
        }
    }

    #[test]
    fn automatic_enable_start_completion_skips_redundant_start_without_inventing_history() {
        use festerm_host_setup::controller::RunState;
        for enabled in [false, true] {
            for history in [None, Some(RunState::Stopped), Some(RunState::Failed)] {
                let directory = storage::private_test_directory();
                let version = if enabled {
                    "0.0.1"
                } else {
                    festerm_host_setup::VERSION
                };
                let (mut request, mut state) = fixture(directory.path(), enabled, version);
                request.operation = Operation::ApplyAccess(true);
                let root = request.root.clone();
                let (progress, _) = mpsc::sync_channel(8);
                let mut calls = Vec::new();
                let result = execute_with(
                    request,
                    &CancellationToken::new(),
                    progress,
                    |work, _, _| {
                        calls.push(work.operation);
                        let Scope::Present(snapshot) = &mut state.scope else {
                            panic!("scope")
                        };
                        match work.operation {
                            Operation::Refresh => {}
                            Operation::Disable => {
                                Arc::make_mut(snapshot).phase = Phase::Disabled;
                                Arc::make_mut(snapshot).epoch += 1;
                            }
                            Operation::Update => {
                                state.release.as_mut().unwrap().recorded_version =
                                    festerm_host_setup::VERSION.into()
                            }
                            Operation::Enable => {
                                let snapshot = Arc::make_mut(snapshot);
                                snapshot.phase = Phase::Provisioned;
                                snapshot.epoch += 1;
                                snapshot.settings = work.draft.settings().unwrap();
                                state.last_run = history;
                            }
                            _ => panic!("completed Enable must not issue a second Start"),
                        }
                        let mut report = report_copy(&state);
                        if work.operation == Operation::Enable {
                            report.setup_complete = true;
                            let Scope::Present(snapshot) = &report.scope else {
                                unreachable!()
                            };
                            report.enable_start_scope = Some(snapshot.clone());
                            report.process = Some("display metadata is not parsed".into());
                        }
                        Ok(report)
                    },
                )
                .unwrap();
                assert!(result.failure.is_none());
                assert_eq!(result.last_run, history, "do not manufacture Listening");
                assert!(
                    result.enable_start_scope.is_none(),
                    "witness consumed locally"
                );
                assert_eq!(
                    calls,
                    if enabled {
                        vec![
                            Operation::Refresh,
                            Operation::Disable,
                            Operation::Update,
                            Operation::Enable,
                        ]
                    } else {
                        vec![Operation::Refresh, Operation::Enable]
                    }
                );
                assert!(Journal::open(&root)
                    .unwrap()
                    .unwrap()
                    .read()
                    .unwrap()
                    .is_none());
            }
        }
    }

    #[test]
    fn automatic_enable_start_completion_requires_same_invocation_scope_and_normal_gates() {
        for case in [
            "missing", "scope", "version", "failure", "cancel", "refresh",
        ] {
            let directory = storage::private_test_directory();
            let version = if case == "refresh" {
                festerm_host_setup::VERSION
            } else {
                "0.0.1"
            };
            let (request, mut state) = fixture(directory.path(), true, version);
            if case == "refresh" {
                state.last_run = None;
            }
            let root = request.root.clone();
            let cancel = CancellationToken::new();
            let (progress, _) = mpsc::sync_channel(8);
            let mut calls = Vec::new();
            let result = execute_with(request, &cancel, progress, |work, token, _| {
                calls.push(work.operation);
                let Scope::Present(snapshot) = &mut state.scope else {
                    panic!("scope")
                };
                match work.operation {
                    Operation::Refresh => {}
                    Operation::Disable => Arc::make_mut(snapshot).phase = Phase::Disabled,
                    Operation::Update => {
                        state.release.as_mut().unwrap().recorded_version =
                            festerm_host_setup::VERSION.into()
                    }
                    Operation::Enable => {
                        Arc::make_mut(snapshot).phase = Phase::Provisioned;
                        state.last_run = None;
                    }
                    Operation::Start => {
                        state.last_run = Some(festerm_host_setup::controller::RunState::Listening)
                    }
                    _ => panic!("unexpected operation"),
                }
                let mut report = report_copy(&state);
                if work.operation == Operation::Refresh && case == "refresh" {
                    report.setup_complete = true;
                    let Scope::Present(snapshot) = &report.scope else {
                        unreachable!()
                    };
                    report.enable_start_scope = Some(snapshot.clone());
                }
                if work.operation == Operation::Enable {
                    report.setup_complete = true;
                    let Scope::Present(snapshot) = &report.scope else {
                        unreachable!()
                    };
                    let mut witness = snapshot.clone();
                    if case == "scope" {
                        Arc::make_mut(&mut witness).settings.friendly_name =
                            "same epoch, changed scope".into();
                    }
                    if case != "missing" {
                        report.enable_start_scope = Some(witness);
                    }
                    if case == "version" {
                        report.release = None;
                    }
                    if case == "failure" {
                        report.failure = Some(Failure::OwnerApproval);
                    }
                    if case == "cancel" {
                        token.cancel();
                    }
                }
                Ok(report)
            });
            assert_eq!(
                calls.iter().filter(|op| **op == Operation::Start).count(),
                usize::from(matches!(case, "missing" | "scope" | "refresh")),
                "{case}"
            );
            if case == "refresh" {
                assert_eq!(calls, [Operation::Refresh, Operation::Start]);
            }
            if case == "version" {
                assert!(matches!(result, Err(Failure::UpdateBlocked)));
            } else {
                let report = result.unwrap();
                assert_eq!(
                    report.failure,
                    (case == "failure").then_some(Failure::OwnerApproval)
                );
            }
            let retained = Journal::open(&root).unwrap().unwrap().read().unwrap();
            assert_eq!(
                retained.is_some(),
                matches!(case, "version" | "failure" | "cancel"),
                "{case}"
            );
            if matches!(case, "failure" | "cancel") {
                assert!(retained.unwrap().in_flight);
            }
        }
    }

    #[test]
    fn automatic_update_and_policy_apply_checkpoint_before_disable_and_restore_on() {
        let directory = storage::private_test_directory();
        let (mut request, mut state) = fixture(directory.path(), true, "0.0.1");
        request.draft.allow_creation = true;
        let root = request.root.clone();
        let mut calls = Vec::new();
        let cancel = CancellationToken::new();
        let (progress, _) = mpsc::sync_channel(8);
        let result = execute_with(request, &cancel, progress, |request, _, _| {
            calls.push(request.operation);
            assert_eq!(request.expected, state.scope);
            if request.operation == Operation::Refresh {
                return Ok(report_copy(&state));
            }
            let private = storage::private_directory(&root, false).unwrap();
            let bytes = storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap();
            let intent: Intent = serde_json::from_slice(&bytes).unwrap();
            assert!(intent.in_flight);
            assert!(intent.desired);
            assert!(intent.approved.allow_creation);
            assert_eq!(Scope::Present(Arc::new(intent.expected)), state.scope);
            let Scope::Present(snapshot) = &mut state.scope else {
                panic!("snapshot");
            };
            let snapshot = Arc::make_mut(snapshot);
            match request.operation {
                Operation::Disable => {
                    snapshot.phase = Phase::Disabled;
                    snapshot.epoch += 1;
                }
                Operation::Update => {
                    state.release.as_mut().unwrap().recorded_version =
                        festerm_host_setup::VERSION.into()
                }
                Operation::Enable => {
                    snapshot.phase = Phase::Provisioned;
                    snapshot.epoch += 1;
                    snapshot.settings = request.draft.settings().unwrap();
                }
                _ => panic!("unexpected maintenance operation"),
            }
            Ok(report_copy(&state))
        })
        .unwrap();
        assert!(result.failure.is_none());
        assert_eq!(
            calls,
            [
                Operation::Refresh,
                Operation::Disable,
                Operation::Update,
                Operation::Enable
            ]
        );
        assert!(Journal::open(&root)
            .unwrap()
            .unwrap()
            .read()
            .unwrap()
            .is_none());
    }

    #[test]
    fn automatic_step_failures_reopen_original_journal_without_replay_or_restore() {
        for failed in [Operation::Disable, Operation::Update, Operation::Enable] {
            for report_failure in [false, true] {
                for effect_committed in [false, true] {
                    let directory = storage::private_test_directory();
                    let (request, mut state) = fixture(directory.path(), true, "0.0.1");
                    let mut calls = Vec::new();
                    let (progress, _) = mpsc::sync_channel(8);
                    let outcome = execute_with(
                        request.clone(),
                        &CancellationToken::new(),
                        progress,
                        |step, _, _| {
                            calls.push(step.operation);
                            assert_eq!(step.expected, state.scope);
                            if step.operation == Operation::Refresh {
                                return Ok(report_copy(&state));
                            }
                            // Read the actual durable checkpoint without trying
                            // to acquire its already-held maintenance lock.
                            let private =
                                storage::private_directory(directory.path(), false).unwrap();
                            let bytes =
                                storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap();
                            let intent: Intent = serde_json::from_slice(&bytes).unwrap();
                            assert!(intent.in_flight);
                            assert!(intent.desired);
                            assert_eq!(Scope::Present(Arc::new(intent.expected)), state.scope);
                            if step.operation != failed || effect_committed {
                                let Scope::Present(snapshot) = &mut state.scope else {
                                    panic!("snapshot");
                                };
                                let snapshot = Arc::make_mut(snapshot);
                                match step.operation {
                                    Operation::Disable => {
                                        snapshot.phase = Phase::Disabled;
                                        snapshot.epoch += 1;
                                    }
                                    Operation::Update => {
                                        state.release.as_mut().unwrap().recorded_version =
                                            festerm_host_setup::VERSION.into();
                                    }
                                    Operation::Enable => {
                                        snapshot.phase = Phase::Provisioned;
                                        snapshot.epoch += 1;
                                        snapshot.settings = step.draft.settings().unwrap();
                                    }
                                    _ => panic!("unexpected mutation"),
                                }
                            }
                            if step.operation == failed {
                                if !report_failure {
                                    return Err(Failure::SignedBundle);
                                }
                                let mut result = report_copy(&state);
                                result.failure = Some(Failure::SignedBundle);
                                return Ok(result);
                            }
                            Ok(report_copy(&state))
                        },
                    );
                    match outcome {
                        Ok(report) => {
                            assert!(report_failure);
                            assert_eq!(report.failure, Some(Failure::SignedBundle));
                        }
                        Err(error) => {
                            assert!(!report_failure);
                            assert_eq!(error, Failure::SignedBundle);
                        }
                    }
                    let expected = [
                        Operation::Refresh,
                        Operation::Disable,
                        Operation::Update,
                        Operation::Enable,
                    ];
                    let failed_index = expected.iter().position(|step| *step == failed).unwrap();
                    assert_eq!(calls, expected[..=failed_index]);
                    let private = storage::private_directory(directory.path(), false).unwrap();
                    let checkpoint =
                        storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap();
                    // Reopen after execute_with releases its journal owner.
                    {
                        let journal = Journal::open(directory.path()).unwrap().unwrap();
                        let intent = journal.read().unwrap().unwrap();
                        assert!(intent.in_flight);
                        assert!(intent.desired);
                    }
                    let refreshed = refresh_report(directory.path(), report_copy(&state)).unwrap();
                    assert_eq!(
                        refreshed.failure,
                        Some(Failure::Maintenance(MaintenanceIssue::Interrupted))
                    );
                    assert_eq!(refreshed.automatic_desired, None);
                    let mut restart = request;
                    restart.expected = state.scope.clone();
                    restart.release = state.release.clone();
                    let (progress, _) = mpsc::sync_channel(8);
                    let mut restart_calls = Vec::new();
                    let reopened = execute_with(
                        restart,
                        &CancellationToken::new(),
                        progress,
                        |step, _, _| {
                            restart_calls.push(step.operation);
                            Ok(report_copy(&state))
                        },
                    )
                    .unwrap();
                    assert_eq!(restart_calls, [Operation::Refresh]);
                    assert_eq!(
                        reopened.failure,
                        Some(Failure::Maintenance(MaintenanceIssue::Interrupted))
                    );
                    assert_eq!(reopened.automatic_desired, None);
                    assert_eq!(
                        storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap(),
                        checkpoint,
                        "uncertain {failed:?} must retain its original checkpoint"
                    );
                }
            }
        }
    }

    #[test]
    fn reviewed_repair_yields_after_start_without_replaying_stale_history() {
        for (history, changed) in [
            (None, false),
            (
                Some(festerm_host_setup::controller::RunState::Stopped),
                false,
            ),
            (
                Some(festerm_host_setup::controller::RunState::Failed),
                false,
            ),
            (None, true),
        ] {
            let directory = storage::private_test_directory();
            let (mut request, mut state) =
                fixture(directory.path(), true, festerm_host_setup::VERSION);
            request.operation = Operation::ApplyReviewedAccess(true);
            state.last_run = Some(festerm_host_setup::controller::RunState::Stopped);
            let Scope::Present(snapshot) = &state.scope else {
                unreachable!()
            };
            Journal::open(directory.path())
                .unwrap()
                .unwrap()
                .write(&Intent {
                    schema: 1,
                    desired: true,
                    expected: (**snapshot).clone(),
                    approved: snapshot.settings.clone(),
                    release: release_identity(&state),
                    target_version: festerm_host_setup::VERSION.into(),
                    in_flight: false,
                })
                .unwrap();
            let mut calls = Vec::new();
            let (progress, _) = std::sync::mpsc::sync_channel(3);
            let result = execute_with(
                request,
                &CancellationToken::new(),
                progress,
                |request, _, _| {
                    calls.push(request.operation);
                    match request.operation {
                        Operation::Refresh => {}
                        Operation::Start => {
                            state.last_run = history;
                            if changed {
                                let Scope::Present(snapshot) = &mut state.scope else {
                                    unreachable!()
                                };
                                Arc::make_mut(snapshot).epoch += 1;
                            }
                        }
                        _ => panic!("reviewed Start must never replay"),
                    }
                    Ok(report_copy(&state))
                },
            );
            assert_eq!(calls, [Operation::Refresh, Operation::Start]);
            let retained = Journal::open(directory.path())
                .unwrap()
                .unwrap()
                .read()
                .unwrap();
            if changed {
                assert!(matches!(result, Err(Failure::ScopeChanged)));
                assert!(retained.unwrap().in_flight);
            } else {
                let result = result.unwrap();
                assert!(result.failure.is_none());
                assert_eq!(result.last_run, history);
                assert!(retained.is_none());
            }
        }
    }

    #[test]
    fn reviewed_repair_refuses_retained_permissions_not_shown_in_consent() {
        for matching in [false, true] {
            let directory = storage::private_test_directory();
            let (mut request, mut state) =
                fixture(directory.path(), false, festerm_host_setup::VERSION);
            let Scope::Present(snapshot) = &mut state.scope else {
                unreachable!()
            };
            Arc::make_mut(snapshot).settings.allow_creation = true;
            let approved = snapshot.settings.clone();
            request.expected = state.scope.clone();
            request.draft.allow_creation = matching;
            request.operation = Operation::ApplyReviewedAccess(true);
            let Scope::Present(snapshot) = &state.scope else {
                unreachable!()
            };
            let intent = Intent {
                schema: 1,
                desired: true,
                expected: (**snapshot).clone(),
                approved,
                release: release_identity(&state),
                target_version: festerm_host_setup::VERSION.into(),
                in_flight: false,
            };
            Journal::open(directory.path())
                .unwrap()
                .unwrap()
                .write(&intent)
                .unwrap();
            let private = storage::private_directory(directory.path(), false).unwrap();
            let before = storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap();
            let mut calls = Vec::new();
            let (progress, _) = std::sync::mpsc::sync_channel(3);
            let result = execute_with(
                request,
                &CancellationToken::new(),
                progress,
                |request, _, _| {
                    calls.push(request.operation);
                    match request.operation {
                        Operation::Refresh => {}
                        Operation::Enable if matching => {
                            assert!(request.draft.allow_creation);
                            let Scope::Present(snapshot) = &mut state.scope else {
                                unreachable!()
                            };
                            Arc::make_mut(snapshot).phase = Phase::Provisioned;
                        }
                        _ => panic!("unreviewed permission changes must never mutate"),
                    }
                    Ok(report_copy(&state))
                },
            )
            .unwrap();
            if matching {
                assert!(result.failure.is_none());
                assert_eq!(calls, [Operation::Refresh, Operation::Enable]);
            } else {
                assert_eq!(result.failure, Some(Failure::ScopeChanged));
                assert_eq!(calls, [Operation::Refresh]);
                assert_eq!(
                    storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap(),
                    before
                );
            }
        }
    }

    #[test]
    fn automatic_retained_intent_rejects_foreign_identity_release_and_target_version() {
        for changed in [
            "installation",
            "host",
            "account",
            "tunnel",
            "incarnation",
            "key",
            "origin",
            "release",
            "target_version",
        ] {
            let directory = storage::private_test_directory();
            let (request, state) = fixture(directory.path(), true, "0.0.1");
            let Scope::Present(snapshot) = &state.scope else {
                panic!("snapshot");
            };
            let mut intent = Intent {
                schema: 1,
                desired: true,
                expected: (**snapshot).clone(),
                approved: snapshot.settings.clone(),
                release: release_identity(&state),
                target_version: festerm_host_setup::VERSION.into(),
                in_flight: false,
            };
            let binding = intent.expected.binding.as_mut().unwrap();
            match changed {
                "installation" => intent.expected.installation = uuid::Uuid::new_v4().to_string(),
                "host" => binding.host_id = uuid::Uuid::new_v4().to_string(),
                "account" => binding.account = "github:43".into(),
                "tunnel" => binding.qualified_tunnel = "other/tunnel".into(),
                "incarnation" => binding.cloud_incarnation = "other-incarnation".into(),
                "key" => binding.host_key_fingerprint = "other-fingerprint".into(),
                "origin" => intent.expected.origin = Origin::Headless,
                "release" => intent.release.push_str("changed-release"),
                "target_version" => intent.target_version = "99.0.0".into(),
                _ => unreachable!(),
            }
            {
                let journal = Journal::open(directory.path()).unwrap().unwrap();
                journal.write(&intent).unwrap();
            }
            let private = storage::private_directory(directory.path(), false).unwrap();
            let checkpoint = storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap();
            let refreshed = refresh_report(directory.path(), report_copy(&state)).unwrap();
            assert_eq!(refreshed.scope, state.scope, "{changed}");
            let issue = match changed {
                "release" => MaintenanceIssue::ReleaseChanged,
                "target_version" => MaintenanceIssue::TargetVersionChanged,
                _ => MaintenanceIssue::ScopeChanged,
            };
            assert_eq!(
                refreshed.failure,
                Some(Failure::Maintenance(issue)),
                "{changed}"
            );
            assert_eq!(refreshed.automatic_desired, None, "{changed}");
            for desired in [true, false] {
                // Explicit Off may ignore obsolete release/version metadata for
                // the SAME host; a foreign identity can never authorize it.
                if !desired && matches!(changed, "release" | "target_version") {
                    continue;
                }
                let mut request = request.clone();
                request.operation = Operation::ApplyAccess(desired);
                let (progress, _) = mpsc::sync_channel(8);
                let mut calls = Vec::new();
                let result = execute_with(
                    request,
                    &CancellationToken::new(),
                    progress,
                    |step, _, _| {
                        calls.push(step.operation);
                        Ok(report_copy(&state))
                    },
                );
                assert_eq!(calls, [Operation::Refresh], "{changed}");
                if desired {
                    let result = result.unwrap();
                    assert_eq!(
                        result.failure,
                        Some(Failure::Maintenance(issue)),
                        "{changed}"
                    );
                    assert_eq!(result.automatic_desired, None, "{changed}");
                } else {
                    assert!(matches!(result, Err(Failure::ScopeChanged)), "{changed}");
                }
            }
            assert_eq!(
                storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap(),
                checkpoint,
                "{changed} must not retarget or discard the original journal"
            );
        }
    }

    #[test]
    fn automatic_updates_disabled_host_without_enabling_or_persisting_on() {
        let directory = storage::private_test_directory();
        let (request, mut state) = fixture(directory.path(), false, "0.0.1");
        let mut calls = Vec::new();
        let (progress, _) = mpsc::sync_channel(8);
        let result = execute_with(
            request,
            &CancellationToken::new(),
            progress,
            |request, _, _| {
                calls.push(request.operation);
                if request.operation == Operation::Update {
                    state.release.as_mut().unwrap().recorded_version =
                        festerm_host_setup::VERSION.into();
                }
                Ok(report_copy(&state))
            },
        )
        .unwrap();
        assert_eq!(calls, [Operation::Refresh, Operation::Update]);
        assert!(
            matches!(result.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Disabled)
        );
    }

    #[test]
    fn automatic_crash_gap_and_foreign_scope_refuse_replay_and_inferred_desire() {
        let directory = storage::private_test_directory();
        let (request, state) = fixture(directory.path(), true, festerm_host_setup::VERSION);
        let Scope::Present(snapshot) = &state.scope else {
            panic!("snapshot");
        };
        {
            let journal = Journal::open(directory.path()).unwrap().unwrap();
            journal
                .write(&Intent {
                    schema: 1,
                    desired: true,
                    expected: (**snapshot).clone(),
                    approved: snapshot.settings.clone(),
                    release: release_identity(&state),
                    target_version: festerm_host_setup::VERSION.into(),
                    in_flight: true,
                })
                .unwrap();
        }
        let refresh = refresh_report(directory.path(), report_copy(&state)).unwrap();
        assert_eq!(
            refresh.failure,
            Some(Failure::Maintenance(MaintenanceIssue::Interrupted))
        );
        assert_eq!(refresh.automatic_desired, None);
        let (progress, _) = mpsc::sync_channel(8);
        let mut calls = Vec::new();
        let result = execute_with(
            request,
            &CancellationToken::new(),
            progress,
            |request, _, _| {
                calls.push(request.operation);
                Ok(report_copy(&state))
            },
        )
        .unwrap();
        assert_eq!(calls, [Operation::Refresh]);
        assert_eq!(
            result.failure,
            Some(Failure::Maintenance(MaintenanceIssue::Interrupted))
        );
        {
            let journal = Journal::open(directory.path()).unwrap().unwrap();
            let mut intent = journal.read().unwrap().unwrap();
            intent.in_flight = false;
            intent.expected.epoch += 1;
            journal.write(&intent).unwrap();
        }
        let refresh = refresh_report(directory.path(), report_copy(&state)).unwrap();
        assert_eq!(
            refresh.failure,
            Some(Failure::Maintenance(MaintenanceIssue::HostChanged))
        );
        assert_eq!(refresh.automatic_desired, None);
    }

    #[test]
    fn automatic_cancel_after_disable_never_updates_or_reenables() {
        let directory = storage::private_test_directory();
        let (request, mut state) = fixture(directory.path(), true, "0.0.1");
        let cancel = CancellationToken::new();
        let (progress, _) = mpsc::sync_channel(8);
        let mut calls = Vec::new();
        let result = execute_with(request, &cancel, progress, |request, token, _| {
            calls.push(request.operation);
            if request.operation == Operation::Disable {
                let Scope::Present(snapshot) = &mut state.scope else {
                    panic!("snapshot");
                };
                Arc::make_mut(snapshot).phase = Phase::Disabled;
                token.cancel();
            }
            Ok(report_copy(&state))
        })
        .unwrap();
        assert_eq!(calls, [Operation::Refresh, Operation::Disable]);
        assert!(
            matches!(result.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Disabled)
        );
        assert!(
            Journal::open(directory.path())
                .unwrap()
                .unwrap()
                .read()
                .unwrap()
                .unwrap()
                .in_flight
        );
    }

    #[test]
    fn automatic_rejects_changed_account_removed_host_and_unobserved_scope() {
        let directory = storage::private_test_directory();
        let (mut request, mut report) =
            fixture(directory.path(), true, festerm_host_setup::VERSION);
        request.draft.account = "43".into();
        assert_eq!(
            next_operation(true, &request.draft, &report),
            Err(Failure::ScopeChanged)
        );
        request.draft.account = "42".into();
        let Scope::Present(snapshot) = &mut report.scope else {
            panic!("snapshot");
        };
        Arc::make_mut(snapshot).phase = Phase::Removed;
        assert_eq!(
            next_operation(true, &request.draft, &report),
            Err(Failure::Reconciliation)
        );
        assert_eq!(next_operation(false, &request.draft, &report), Ok(None));
        report.scope = Scope::Unobserved;
        assert_eq!(
            next_operation(true, &request.draft, &report),
            Err(Failure::RefreshFirst)
        );
    }

    #[test]
    fn automatic_removed_host_off_is_idempotent_without_rewriting_maintenance() {
        let directory = storage::private_test_directory();
        let (mut request, mut state) =
            fixture(directory.path(), false, festerm_host_setup::VERSION);
        let mut intent = retained(&state);
        intent.in_flight = true;
        Journal::open(directory.path())
            .unwrap()
            .unwrap()
            .write(&intent)
            .unwrap();
        let private = storage::private_directory(directory.path(), false).unwrap();
        let before = storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap();
        let Scope::Present(snapshot) = &mut state.scope else {
            unreachable!()
        };
        Arc::make_mut(snapshot).phase = Phase::Removed;
        request.expected = state.scope.clone();
        request.operation = Operation::ApplyAccess(false);
        let (progress, _) = mpsc::sync_channel(8);
        let mut calls = Vec::new();
        let result = execute_with(
            request,
            &CancellationToken::new(),
            progress,
            |step, _, _| {
                calls.push(step.operation);
                Ok(report_copy(&state))
            },
        )
        .unwrap();
        assert_eq!(calls, [Operation::Refresh]);
        assert!(result.failure.is_none());
        assert_eq!(
            storage::read_private(&private, Path::new(RECORD), LIMIT).unwrap(),
            before
        );
    }

    #[test]
    fn maintenance_abandon_requires_same_disabled_host_and_finished_native_update() {
        for case in [
            "safe", "enabled", "foreign", "stale", "prepared", "applying",
        ] {
            let directory = storage::private_test_directory();
            let (mut request, mut report) =
                fixture(directory.path(), true, festerm_host_setup::VERSION);
            let Scope::Present(original) = &report.scope else {
                panic!("snapshot");
            };
            {
                let journal = Journal::open(directory.path()).unwrap().unwrap();
                journal
                    .write(&Intent {
                        schema: 1,
                        desired: true,
                        expected: (**original).clone(),
                        approved: original.settings.clone(),
                        release: release_identity(&report),
                        // Discarding a completed maintenance request also works after
                        // an app upgrade; a foreign version still cannot resume it.
                        target_version: "0.0.1".into(),
                        in_flight: true,
                    })
                    .unwrap();
            }
            let Scope::Present(snapshot) = &mut report.scope else {
                panic!("snapshot");
            };
            Arc::make_mut(snapshot).phase = Phase::Disabled;
            if case == "enabled" {
                Arc::make_mut(snapshot).phase = Phase::Provisioned;
            }
            if case == "foreign" {
                Arc::make_mut(snapshot).binding.as_mut().unwrap().account = "github:other".into();
            }
            request.expected = report.scope.clone();
            if case == "stale" {
                let Scope::Present(snapshot) = &mut report.scope else {
                    panic!("snapshot");
                };
                Arc::make_mut(snapshot).epoch += 1;
            }
            if matches!(case, "prepared" | "applying") {
                report.release.as_mut().unwrap().replacement =
                    Some(festerm_host_setup::services::ReplacementReport {
                        operation: "original-update".into(),
                        from_version: "0.0.1".into(),
                        to_version: festerm_host_setup::VERSION.into(),
                        state: if case == "prepared" {
                            festerm_host_setup::services::ReplacementState::Prepared
                        } else {
                            festerm_host_setup::services::ReplacementState::Applying
                        },
                        previous_provenance: None,
                        candidate_provenance: None,
                        candidate_executable: PathBuf::from("fixture-host"),
                        candidate_bundle_sha256: "a".repeat(64),
                        meaning: "Original native operation.",
                    });
            }
            request.operation = Operation::AbandonMaintenance;
            let (progress, _) = mpsc::sync_channel(8);
            let mut calls = Vec::new();
            let result = abandon_with(
                request,
                &CancellationToken::new(),
                progress,
                |request, _, _| {
                    calls.push(request.operation);
                    Ok(report_copy(&report))
                },
            );
            assert_eq!(calls, [Operation::Refresh]);
            assert_eq!(result.is_ok(), case == "safe", "{case}");
            let journal = Journal::open(directory.path()).unwrap().unwrap();
            assert_eq!(journal.read().unwrap().is_none(), case == "safe", "{case}");
        }
    }
    #[test]
    fn explicit_off_fences_interrupted_steps_without_validating_unsaved_permissions() {
        for phase in [
            Phase::Provisioned,
            Phase::EnableRequested,
            Phase::Reconciling,
            Phase::StopRequested,
            Phase::Disabled,
        ] {
            let directory = storage::private_test_directory();
            let (mut request, mut report) =
                fixture(directory.path(), true, festerm_host_setup::VERSION);
            let Scope::Present(original) = &report.scope else {
                panic!("snapshot");
            };
            {
                let journal = Journal::open(directory.path()).unwrap().unwrap();
                journal
                    .write(&Intent {
                        schema: 1,
                        desired: true,
                        expected: (**original).clone(),
                        approved: original.settings.clone(),
                        release: release_identity(&report),
                        target_version: "0.0.1".into(),
                        in_flight: true,
                    })
                    .unwrap();
            }
            let Scope::Present(snapshot) = &mut report.scope else {
                panic!("snapshot");
            };
            let snapshot = Arc::make_mut(snapshot);
            snapshot.phase = phase;
            snapshot.epoch += 1;
            // Unapplied policy edits and stale runtime history never block revoke.
            request.draft.files.enabled = true;
            request.draft.files.root = PathBuf::from("invalid-relative-root");
            request.draft.files.start_in = "~/../escape".into();
            report.failure = Some(Failure::Observation {
                boundary: ObservationBoundary::RunHistory,
                kind: io::ErrorKind::WouldBlock,
            });
            request.operation = Operation::ApplyAccess(false);
            request.expected = report.scope.clone();
            let (progress, _) = mpsc::sync_channel(8);
            let mut calls = Vec::new();
            let result = execute_with(
                request,
                &CancellationToken::new(),
                progress,
                |request, _, _| {
                    calls.push(request.operation);
                    let mut result = report_copy(&report);
                    if request.operation == Operation::Refresh {
                        result.failure = report.failure;
                    } else {
                        assert_eq!(request.operation, Operation::Disable);
                        assert_eq!(request.expected, report.scope);
                        let Scope::Present(snapshot) = &mut report.scope else {
                            panic!("snapshot");
                        };
                        Arc::make_mut(snapshot).phase = Phase::Disabled;
                        result = report_copy(&report);
                    }
                    Ok(result)
                },
            )
            .unwrap();
            assert_eq!(
                calls,
                if phase == Phase::Disabled {
                    vec![Operation::Refresh]
                } else {
                    vec![Operation::Refresh, Operation::Disable]
                },
                "{phase:?}"
            );
            assert!(
                matches!(result.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Disabled)
            );
            assert!(Journal::open(directory.path())
                .unwrap()
                .unwrap()
                .read()
                .unwrap()
                .is_none());
        }
    }
    #[test]
    fn corrupt_maintenance_preserves_scope_and_cannot_block_exact_off_revocation() {
        for warning in [
            None,
            Some(Failure::Reconciliation),
            Some(Failure::Maintenance(MaintenanceIssue::Invalid)),
            Some(Failure::Observation {
                boundary: ObservationBoundary::RunHistory,
                kind: io::ErrorKind::WouldBlock,
            }),
        ] {
            let directory = storage::private_test_directory();
            let (mut request, mut state) =
                fixture(directory.path(), true, festerm_host_setup::VERSION);
            let corrupt = b"{interrupted invalid maintenance record";
            let private = storage::private_directory(directory.path(), false).unwrap();
            storage::replace_private(&private, Path::new(RECORD), corrupt).unwrap();
            let observed = refresh_report(directory.path(), report_copy(&state)).unwrap();
            assert_eq!(observed.scope, state.scope);
            assert_eq!(
                observed.failure,
                Some(Failure::Maintenance(MaintenanceIssue::Invalid))
            );
            assert_eq!(observed.automatic_desired, None);
            request.operation = Operation::ApplyAccess(false);
            request.draft.files.enabled = true;
            request.draft.files.root = PathBuf::from("unapplied-invalid-root");
            let (progress, _) = mpsc::sync_channel(8);
            let mut calls = Vec::new();
            let result = execute_with(
                request,
                &CancellationToken::new(),
                progress,
                |request, _, _| {
                    calls.push(request.operation);
                    assert_eq!(request.expected, state.scope);
                    if request.operation == Operation::Disable {
                        let Scope::Present(snapshot) = &mut state.scope else {
                            panic!("snapshot");
                        };
                        Arc::make_mut(snapshot).phase = Phase::Disabled;
                    }
                    let mut report = report_copy(&state);
                    if request.operation == Operation::Refresh {
                        report.failure = warning;
                    }
                    Ok(report)
                },
            )
            .unwrap();
            assert_eq!(calls, [Operation::Refresh, Operation::Disable]);
            assert!(
                matches!(result.scope, Scope::Present(snapshot) if snapshot.phase == Phase::Disabled)
            );
            assert_eq!(
                result.failure,
                Some(Failure::Maintenance(MaintenanceIssue::Invalid))
            );
            assert_eq!(result.automatic_desired, None);
            assert_eq!(
                storage::read_private(&private, Path::new(RECORD), LIMIT)
                    .unwrap()
                    .as_slice(),
                corrupt
            );
        }
    }
}
