//! Foreground Enable completion and deny-only restoration, never startup recovery.
use super::*;
use crate::enrollment::{EnrollmentSnapshot, OwnerEnrollment};
use tokio_util::sync::CancellationToken;

impl<R: CommandRunner> Services<'_, R> {
    pub(crate) fn restore_cleanup_registration(
        &self,
        stage: &TrustedStage,
        expected: &Snapshot,
        cancel: &CancellationToken,
    ) -> io::Result<Snapshot> {
        if self.context.platform != Platform::Windows
            || expected.origin != Origin::Desktop
            || expected.phase != Phase::CleanupPending
        {
            return Err(refused("host.service_cleanup_restore_unconfirmed"));
        }
        let fence = || {
            if cancel.is_cancelled() {
                return Err(refused("host.cloud_cancelled"));
            }
            if self.fence(expected.epoch, Phase::CleanupPending)? != *expected {
                return Err(refused("host.foreground_scope_changed"));
            }
            Ok(())
        };
        if stage.version() != crate::VERSION {
            return Err(refused("host.native_recovery_current_helpers_required"));
        }
        stage.sessiond_path()?;
        let _operation = self.lease()?;
        fence()?;
        let _runtime = self.with_record(|directory, current| {
            if current != expected {
                return Err(refused("host.foreground_scope_changed"));
            }
            crate::controller::stopped_runtime_lease(directory, current)
        })?;
        self.require_cleanup_replacement_absent()?;
        let (_, prior) = self.registration()?;
        let prior = prior.ok_or_else(|| refused("host.service_cleanup_restore_unconfirmed"))?;
        let mut record = if prior.removed {
            if self.observe(&prior)? != ProcessState::Absent {
                return Err(refused("host.service_cleanup_restore_unconfirmed"));
            }
            let record = self.prepare_registration(stage, expected, true)?;
            if self.observe(&record)? != ProcessState::Absent {
                return Err(refused("host.service_foreign_native_definition"));
            }
            self.with_record(|directory, current| {
                if current != expected
                    || self.read_registration(directory, current)?.as_ref() != Some(&prior)
                {
                    return Err(refused("host.foreground_scope_changed"));
                }
                if cancel.is_cancelled() {
                    return Err(refused("host.cloud_cancelled"));
                }
                // Cleanup advances the epoch; only this repair can reserve a
                // task in it. Retain the reservation before any Create call.
                self.validate_registration(&record, current)?;
                storage::replace_private(
                    directory,
                    Path::new(RECORD),
                    &serde_json::to_vec(&record)
                        .map_err(|_| refused("host.service_invalid_receipt"))?,
                )
            })?;
            record
        } else if prior.epoch == expected.epoch
            && prior.version == 6
            && !prior.retiring_definition
            && prior.resource == definitions::resource(expected, expected.epoch)
            && prior.settings == expected.settings
        {
            prior
        } else {
            return Err(refused("host.service_cleanup_restore_unconfirmed"));
        };
        stage.revalidate_registration(&record)?;
        fence()?;
        let observed = self.task(&record, TaskAction::Query)?;
        match (observed.xml, observed.security) {
            (None, None) if record.native_snapshot.is_none() => {
                if !record.native_submitted {
                    record.native_submitted = true;
                    self.save(&record, expected.epoch, Phase::CleanupPending)?;
                }
                // An interrupted submit may retry only this same reservation;
                // TASK_CREATE never replaces a task if the first call won.
                fence()?;
                self.create_windows_task(&mut record)?;
            }
            (Some(xml), Some(security))
                if record.native_submitted
                    && record.native_security.as_ref() == Some(&security) =>
            {
                if let Some(known) = &record.native_snapshot {
                    if known != &xml {
                        return Err(refused("host.service_foreign_native_definition"));
                    }
                } else {
                    let before = record.clone();
                    record.native_expected = Some(self.expected_task_xml(&record, &xml)?);
                    record.native_snapshot = Some(xml);
                    self.remember_created_task(&before, &record)?;
                }
            }
            _ => return Err(refused("host.service_cleanup_restore_unconfirmed")),
        }
        if !matches!(
            self.observe(&record)?,
            ProcessState::Stopped | ProcessState::Failed
        ) {
            return Err(refused("host.service_cleanup_restore_unconfirmed"));
        }
        stage.revalidate_registration(&record)?;
        self.store
            .complete_desktop_cleanup_restore(expected, |directory, current| {
                if cancel.is_cancelled() {
                    return Err(refused("host.cloud_cancelled"));
                }
                let opened = storage::private_directory(&self.state, false)?;
                if !trusted::same(directory, &opened)?
                    || self.read_registration(directory, current)?.as_ref() != Some(&record)
                {
                    return Err(refused("host.foreground_scope_changed"));
                }
                Ok(())
            })
    }

    pub(crate) fn complete_setup(
        &self,
        selected: &TrustedStage,
        expected: &Snapshot,
        owner: &EnrollmentSnapshot,
        cancel: &CancellationToken,
    ) -> io::Result<Observation> {
        let owners = self.store.owner_enrollment()?;
        self.complete_setup_with(selected, expected, owner, &owners, cancel, |record| {
            let provenance = record
                .provenance
                .as_ref()
                .ok_or_else(|| refused("host.service_signed_provenance_required"))?;
            let root = record
                .executable
                .parent()
                .and_then(Path::parent)
                .ok_or_else(|| refused("host.service_executable_path"))?;
            TrustedStage::reopen_release_cache(provenance, root)
        })
    }

    pub(super) fn complete_setup_with(
        &self,
        selected: &TrustedStage,
        expected: &Snapshot,
        owner: &EnrollmentSnapshot,
        owners: &OwnerEnrollment<'_>,
        cancel: &CancellationToken,
        reopen: impl FnOnce(&Registration) -> io::Result<TrustedStage>,
    ) -> io::Result<Observation> {
        if cancel.is_cancelled() {
            return Err(refused("host.cloud_cancelled"));
        }
        let operation = self.lease()?;
        self.require_replacement_settled()?;
        let (snapshot, prior) = self.reconciled_registration()?;
        if &snapshot != expected || snapshot.phase != Phase::Provisioned {
            return Err(refused("host.service_stale_or_unapproved_operation"));
        }
        let Some(old) = prior else {
            if cancel.is_cancelled() {
                return Err(refused("host.cloud_cancelled"));
            }
            drop(operation);
            return self.install_with_recovery(selected, snapshot.epoch);
        };
        // Preserve the original resumable registration path when no policy or
        // cache-location change needs this narrower stopped operation.
        if old.settings == snapshot.settings && old.executable == selected.path {
            if cancel.is_cancelled() {
                return Err(refused("host.cloud_cancelled"));
            }
            drop(operation);
            return self.install_with_recovery(selected, snapshot.epoch);
        }
        if old.removed
            || old.retiring_definition
            || old.settings.startup != snapshot.settings.startup
        {
            return Err(refused("host.service_explicit_replacement_required"));
        }
        selected.sessiond_path()?;
        let registered = reopen(&old)?;
        registered.sessiond_path()?;
        // Two independently authenticated stages of the SAME complete release;
        // use the registered path, never adopt the selected cache location.
        if selected.version() != crate::VERSION
            || registered.version() != selected.version()
            || registered.bundle_digest() != selected.bundle_digest()
            || registered.path != old.executable
            || registered.digest != old.digest
            || selected.digest != old.digest
        {
            return Err(refused("host.service_authenticated_bundle_changed"));
        }
        let _runtime = self.with_record(|directory, current| {
            if current != &snapshot {
                return Err(refused("host.runtime_consent_changed"));
            }
            match storage::open_private_file(directory, Path::new("host-runtime.lock"), false) {
                Ok(file) => Lease::exclusive(file).map(Some),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    match storage::open_private_file(
                        directory,
                        Path::new("host-runtime.json"),
                        false,
                    ) {
                        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
                        _ => Err(refused("host.runtime_lock_missing_reconciliation_required")),
                    }
                }
                Err(error) => Err(error),
            }
        })?;
        let process = self.observe(&old)?;
        // Windows Failed is an authenticated Ready Task with a historical
        // nonzero result, not a live instance: native Query promotes instances
        // to Running (or retains Queued). Keep that history and shared status;
        // only this lease-fenced policy projection accepts the quiescent Task.
        if (self.context.platform != Platform::Windows
            && !definitions::check_file(&self.context, &old)?)
            || (process != ProcessState::Stopped
                && !(self.context.platform == Platform::Windows && process == ProcessState::Failed)
                && !(self.context.platform == Platform::Macos && process == ProcessState::Absent))
        {
            return Err(refused("host.service_confirmed_stop_required"));
        }
        let mut new = old.clone();
        new.settings.friendly_name = snapshot.settings.friendly_name.clone();
        new.settings.allow_creation = snapshot.settings.allow_creation;
        new.settings.allow_session_termination = snapshot.settings.allow_session_termination;
        new.settings.ordinary_access = snapshot.settings.ordinary_access;
        // Copy only the Files policy already approved in the protected scope,
        // including explicit revocation; the remaining receipt stays pinned.
        new.settings.filesystem = snapshot.settings.filesystem.clone();
        if new.settings != snapshot.settings || definitions::render(&new)? != old.definition {
            return Err(refused("host.service_explicit_replacement_required"));
        }
        registered.sessiond_path()?;
        selected.sessiond_path()?;
        owners.with_current_snapshot(&snapshot, owner, |directory, current| {
            if cancel.is_cancelled() {
                return Err(refused("host.cloud_cancelled"));
            }
            let opened = storage::private_directory(&self.state, false)?;
            if !trusted::same(directory, &opened)?
                || self.read_registration(directory, current)?.as_ref() != Some(&old)
            {
                return Err(refused("host.service_stale_or_unapproved_operation"));
            }
            registered.sessiond_path()?;
            selected.sessiond_path()?;
            self.validate_registration(&new, current)?;
            if cancel.is_cancelled() {
                return Err(refused("host.cloud_cancelled"));
            }
            if new != old {
                // Lifecycle already contains the reviewed target. Only this
                // single protected receipt changes; an interrupted write leaves
                // the old mismatch fail-closed until another explicit Enable.
                storage::replace_private(
                    directory,
                    Path::new(RECORD),
                    &serde_json::to_vec(&new)
                        .map_err(|_| refused("host.service_invalid_receipt"))?,
                )?;
            }
            Ok(observation(current, process))
        })
    }
}
