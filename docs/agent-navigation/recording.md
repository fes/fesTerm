<!-- agent-navigation: {"domain": "recording", "generator": "2", "model": "mai-code-1.1-flash", "sources": "d6940598bf45e432f4f038b86480b46be777611c5674ad6ab5e28e0c719674f9"} -->
# Terminal recording and export

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns private terminal capture, privacy enforcement, and synchronized recording export and recovery for terminal sessions.

Canonical docs: [docs/terminal-recording-design.md](../../docs/terminal-recording-design.md), [docs/adr/0077-synchronized-terminal-recording-and-mp4-export.md](../../docs/adr/0077-synchronized-terminal-recording-and-mp4-export.md)

## Record start

Use for: Need to begin capture or confirm a selected session is still eligible before private output is accepted.

- [`begin`](../../app/festerm/src/application/recording.rs) — Validates tab identity, settings, and privacy before a private source is prepared.
- [`start_capture`](../../app/festerm/src/application/recording.rs) — Binds live terminal streams to the prepared source under the privacy guard.
- [`SessionIdentity`](../../app/festerm/src/application/recording.rs) — Locks each tab to session instance and lifecycle generation.

Evidence:
- [`consent_identity_rejects_reconnected_or_replaced_sessions`](../../app/festerm/src/application/recording_tests.rs) — Rejects stale identities before a capture source is accepted.
- [`desktop_consent_requires_an_installed_monitor_and_is_revoked_on_loss`](../../app/festerm/src/application/recording_tests.rs) — Stops a start when privacy monitoring is unavailable or revoked.

Caveats:
- Selected tabs must still be live and valid before source admission.
- Identity or privacy mismatch must cancel before output is committed.
- Prepared capture must roll back if the source or monitor becomes invalid.

## Privacy gate

Use for: Need to understand why capture stops on lock, sleep, consent loss, or opt-out.

- [`PrivacyGuard`](../../app/festerm/src/recording_privacy.rs) — Stops capture when the device privacy monitor reports loss or lifecycle cleanup.
- [`PrivacyTask`](../../app/festerm/src/recording_privacy.rs) — Starts the native privacy monitor and carries cancellation or ready state back.
- [`privacy_loss_callback`](../../app/festerm/src/recording_privacy.rs) — Invokes loss handling before the UI wakes from device privacy changes.

Evidence:
- [`session_privacy_loss_cancels_before_wake_without_a_ui_frame`](../../app/festerm/src/recording_privacy.rs) — Shows loss callbacks cancel before the UI resumes.
- [`desktop_disabling_session_recording_stops_capture_and_retains_the_source`](../../app/festerm/src/application/recording_tests.rs) — Shows opt-out stops capture while keeping the private source.

Caveats:
- Monitor loss must stop capture rather than continue in the background.
- Opt-out cancels active starts and active capture without deleting retained sources.
- The guard binds before output is accepted or the source is rolled back.

## Export stage

Use for: Need to validate a finished capture before video staging and publication.

- [`PrepareTask`](../../crates/festerm-recording-export/src/prepare.rs) — Creates the source manifest and staging lease before capture can begin.
- [`prepare_capture`](../../crates/festerm-recording-export/src/prepare.rs) — Validates destination and creates the private recording source safely.
- [`PreviewTask`](../../crates/festerm-recording-export/src/worker.rs) — Verifies source identity and computes export preview data before staging.
- [`ExportTask`](../../crates/festerm-recording-export/src/worker.rs) — Stages synchronized output and finalizes publication or cleanup.

Evidence:
- [`stages_a_complete_synchronized_set_and_keeps_the_source`](../../crates/festerm-recording-export/tests/export.rs) — Proves staged output is synchronized while the source remains retained.
- [`failure_or_cancellation_removes_staged_videos_but_preserves_source`](../../crates/festerm-recording-export/tests/export.rs) — Proves cleanup removes staged videos without deleting the source.

Caveats:
- Preview and staging must verify source identity and lease freshness before publication.
- Cancellation is only safe after retention is committed and cleanup is finalized.
- Failure paths must remove staged output but preserve the source for recovery.

## Recovery timing

Use for: Need to inspect completion, replay timing, or storage-safety invariants.

- [`PlaybackPlan`](../../crates/festerm-recording/src/playback.rs) — Validates a source timeline and derives synchronized replay frames.
- [`RecordingLease`](../../crates/festerm-recording/src/settings_store/lease.rs) — Protects shared private storage from concurrent mutation and replacement.
- [`verify_for`](../../crates/festerm-recording/src/settings_store/lease.rs) — Checks that a lease still matches the live storage root before use.

Evidence:
- [`lease_excludes_other_operations_and_detects_replacement`](../../crates/festerm-recording/src/settings_store/lease.rs) — Proves the lock blocks concurrent work and rejects replacement.
- [`capture_requires_private_storage_without_a_symlink`](../../crates/festerm-recording/tests/capture.rs) — Rejects unsafe storage before a source is accepted.

Caveats:
- Timeline integrity depends on synchronized stream checkpoints; replay breaks if they diverge.
- Storage replacements or lease changes must reject mutation rather than editing the source.
- Complete, incomplete, and failed outcomes require distinct cleanup and replay handling.
