<!-- agent-navigation: {"domain": "sessions", "generator": "2", "model": "mai-code-1.1-flash", "sources": "e458e721796e339c59dfe163ba3774dc41cb80e80f6a07e27b0cd29ec04fd60d"} -->
# Sessions, PTY, serial, and persistence daemon

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns the session lifecycle contract, PTY and serial backends, daemon-backed persistence and recovery, and host-side attach controls for terminal sessions.

Canonical docs: [ARCHITECTURE.md](../../ARCHITECTURE.md)

## Session contract

Use for: When checking lifecycle and reply rules for every backend session implementation

- [`SessionLifecycle`](../../crates/festerm-session/src/lib.rs) — Lifecycle states and terminal-vs-disconnected semantics for each backend
- [`Session`](../../crates/festerm-session/src/lib.rs) — Backend contract for I/O, resize, shutdown, and reply ownership
- [`SessionEvent`](../../crates/festerm-session/src/lib.rs) — Observable backend events the app drains and applies in order

Evidence:
- [`automation_epoch_invalidates_on_every_transition`](../../crates/festerm-session/src/lib.rs) — Each lifecycle transition invalidates the prior automation epoch
- [`automation_epoch_transitions_serialize_with_admission`](../../crates/festerm-session/src/lib.rs) — Transition ordering must complete before automation admission

Caveats:
- Events never mutate Terminal directly.
- Disconnected is intentionally non-terminal.
- Backend-owned replies suppress duplicate terminal replies.

## PTY and serial

Use for: When choosing which backend owns PTY or serial I/O and how queue pressure is handled

- [`LocalPtySession`](../../crates/festerm-pty/src/lib.rs) — Local PTY worker with bounded event and command queues
- [`SerialSession`](../../crates/festerm-serial/src/lib.rs) — Serial adapter with local-only resize semantics and stop ordering
- [`terminal_replies_owned_by_backend`](../../crates/festerm-session/src/lib.rs) — Signals when the backend, not the app terminal, owns terminal protocol replies

Evidence:
- [`automation_reservation_preserves_order_and_releases_cancelled_slots`](../../crates/festerm-pty/src/lib.rs) — Proves reservation ordering and cancellation under PTY automation
- [`automation_epoch_closes_when_serial_stop_event_is_lost`](../../crates/festerm-serial/src/lib.rs) — Lost stop events cannot leave automation admitted

Caveats:
- Output can coalesce behind backpressure until queue room is available.
- Resize acknowledgements are generation-tagged when supported.
- Lost stop events must never leave automation admitted.

## Persistent daemon

Use for: When tracing how the daemon persists, reconnects, and recovers named sessions

- [`PersistentSession`](../../crates/festerm-sessiond/src/lib.rs) — Attach, reconnect, generation pinning, and takeover logic for daemon-backed sessions
- [`mirror_terminal_output`](../../crates/festerm-sessiond/src/main.rs) — Daemon-owned recovery terminal replays mirrored bytes and drains replies
- [`resume_exclusive`](../../crates/festerm-sessiond/src/lib.rs) — Exact-generation attach path without takeover or creation

Evidence:
- [`native_discovery_churn_reconnect_pins_generation_and_explicit_registry`](../../crates/festerm-sessiond/tests/native_daemon.rs) — Generation pinning and reconnect semantics under discovery churn
- [`native_ssh_remote_sessiond_adopts_snapshot_and_reattaches_same_live_generation`](../../crates/festerm-sessiond/tests/remote_ssh.rs) — Remote attach and recovery stay on the live generation

Caveats:
- Protocol and recovery schema versions must remain compatible.
- Reconnects keep same-generation takeover semantics.
- RecoverySync is session-ordered and not shell-controlled output.

## Terminal flow

Use for: When following output, resize, and recovery events through app-level wire order

- [`SessionController`](../../app/festerm/src/session_controller.rs) — Drains backend events, applies terminal mutations, and owns pending writes
- [`pump_session_events`](../../app/festerm/src/session_controller.rs) — Batched drain of session events with output, resize, and lifecycle ordering
- [`MAX_INGEST_BYTES_PER_SESSION_SLICE`](../../app/festerm/src/session_controller.rs) — Bound for a single app-level session ingest slice

Evidence:
- [`native_daemon_snapshot_matches_fresh_terminal_after_large_output`](../../crates/festerm-sessiond/tests/native_daemon.rs) — Large-output recovery matches the fresh live terminal state
- [`invalid_remote_snapshots_never_adopt_or_displace_the_live_session`](../../crates/festerm-sessiond/tests/remote_ssh.rs) — Invalid recovery payloads are rejected before terminal mutation

Caveats:
- terminal_replies_owned_by_backend blocks duplicate forwarding.

## Host controls

Use for: When checking daemon-side attachment, policy, and catalog guarantees

- [`SessionControl`](../../crates/festerm-sessiond/src/host_control.rs) — Daemon-side registration, exact-generation attachment, and lease publication
- [`rotate_issuance`](../../crates/festerm-sessiond/src/host_control.rs) — Advances issuance authority and clears stale operations during policy updates
- [`NativeAdmission`](../../crates/festerm-sessiond/src/host_control.rs) — Policy-guarded native admission fence for host-controlled session state

Evidence:
- [`shared_profile_catalog_is_advertised_while_stopped_and_fences_old_revisions`](../../crates/festerm-sessiond/tests/host_control.rs) — Catalog publication and revision fencing hold during stop and attach transitions
- [`native_attach_publication_waits_for_fresh_policy_without_replaying_attachment`](../../crates/festerm-sessiond/tests/host_control.rs) — Publication waits for fresh policy before durable attachment effects

Caveats:
- Exact generation and binding identity must match native authority before state change.
