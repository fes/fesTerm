<!-- agent-navigation: {"domain": "sessions", "generator": "2", "model": "mai-code-1.1-flash", "sources": "bdc740bf3a8c624b1b107b6ad0a311e63f44e2c5bd34806f584208814dc8f7be"} -->
# Sessions, PTY, serial, and persistence daemon

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns the session lifecycle contract, PTY/serial transport backends, daemon-backed persistence and recovery, and the app-side event ingestion flow.

Canonical docs: [ARCHITECTURE.md](../../ARCHITECTURE.md)

## Session contract

Use for: When checking lifecycle, reply ownership, and backend invariants for every session type

- [`SessionLifecycle`](../../crates/festerm-session/src/lib.rs) — Externally observable lifecycle for running, disconnected, and terminal states
- [`SessionEvent`](../../crates/festerm-session/src/lib.rs) — Ordered backend events for output, recovery, resize, and lifecycle transitions
- [`Session`](../../crates/festerm-session/src/lib.rs) — Backend boundary for I/O, lifecycle, resize, and reply ownership

Evidence:
- [`automation_epoch_invalidates_on_every_transition`](../../crates/festerm-session/src/lib.rs) — Each lifecycle transition invalidates the prior automation epoch
- [`automation_epoch_transitions_serialize_with_admission`](../../crates/festerm-session/src/lib.rs) — Transition ordering must complete before automation admission

Caveats:
- Events never mutate Terminal directly.
- Disconnected is intentionally non-terminal.
- Backend-owned replies suppress duplicate terminal replies.

## PTY and serial

Use for: When choosing which concrete backend owns PTY or serial I/O and queue pressure semantics

- [`LocalPtySession`](../../crates/festerm-pty/src/lib.rs) — Local PTY worker with bounded event and command queues
- [`SerialSession`](../../crates/festerm-serial/src/lib.rs) — Serial adapter with stop ordering and local-only resize semantics

Evidence:
- [`automation_reservation_preserves_order_and_releases_cancelled_slots`](../../crates/festerm-pty/src/lib.rs) — Proves reservation ordering and cancellation under PTY automation
- [`automation_epoch_closes_when_serial_stop_event_is_lost`](../../crates/festerm-serial/src/lib.rs) — Lost stop events cannot leave automation admitted

Caveats:
- Output can coalesce behind backpressure until queue room is available.
- Resize acknowledgements are generation-tagged when supported.
- Lost stop events must never leave automation admitted.

## Persistent daemon

Use for: When tracing how the daemon persists, reconnects, and recovers named sessions

- [`PersistentSession`](../../crates/festerm-sessiond/src/lib.rs) — Attach, reconnect, generation pinning, and takeover logic
- [`mirror_terminal_output`](../../crates/festerm-sessiond/src/main.rs) — Daemon-owned recovery terminal replays mirrored bytes and drains replies

Evidence:
- [`native_discovery_churn_reconnect_pins_generation_and_explicit_registry`](../../crates/festerm-sessiond/tests/native_daemon.rs) — Generation pinning and reconnect semantics under discovery churn
- [`native_ssh_remote_sessiond_adopts_snapshot_and_reattaches_same_live_generation`](../../crates/festerm-sessiond/tests/remote_ssh.rs) — Remote attach and recovery stay on the live generation

Caveats:
- Protocol and recovery schema versions must remain compatible.
- Reconnects keep same-generation takeover semantics.
- RecoverySync is session-ordered and not shell-controlled output.

## Terminal flow

Use for: When following output, resize, and recovery events through wire order and reply draining

- [`pump_session_events`](../../app/festerm/src/session_controller.rs) — Drains session events and applies terminal mutations in order
- [`mirror_terminal_output`](../../crates/festerm-sessiond/src/main.rs) — The intentional backend-owned recovery terminal for mirrored writes

Evidence:
- [`native_daemon_snapshot_matches_fresh_terminal_after_large_output`](../../crates/festerm-sessiond/tests/native_daemon.rs) — Large-output recovery matches the fresh live terminal state
- [`invalid_remote_snapshots_never_adopt_or_displace_the_live_session`](../../crates/festerm-sessiond/tests/remote_ssh.rs) — Invalid recovery payloads are rejected before terminal mutation

Caveats:
- terminal_replies_owned_by_backend blocks duplicate forwarding.
- MAX_INGEST_BYTES_PER_SESSION_SLICE bounds a single pump slice.
- Output and resize events are applied in session wire order.
