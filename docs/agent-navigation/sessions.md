<!-- agent-navigation: {"domain": "sessions", "generator": "2", "model": "mai-code-1.1-flash", "sources": "80858253b242edffbce13c5a50bc933d6d7683e5b925e3f934f66ac6fa6b88f8"} -->
# Sessions, PTY, serial, and persistence daemon

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns runtime session lifecycles, PTY-backed local and daemon-backed persistent sessions, and host-scoped lease and binding state for reconnect and recovery.

Canonical docs: [ARCHITECTURE.md](../../ARCHITECTURE.md)

## Session contract

Use for: Which lifecycle, queue, and reply rules apply to every session backend?

- [`SessionEvent`](../../crates/festerm-session/src/lib.rs) — Lifecycle, output, resize, recovery, and control ordering
- [`SessionLifecycle`](../../crates/festerm-session/src/lib.rs) — Terminal and reconnect state transitions
- [`Session`](../../crates/festerm-session/src/lib.rs) — Runtime-neutral backend contract and reply ownership

Evidence:
- [`automation_epoch_transitions_serialize_with_admission`](../../crates/festerm-session/src/lib.rs) — Lifecycle and admission epochs stay ordered across transitions

Caveats:
- Events never mutate Terminal directly.
- SessionLifecycle::Disconnected is not terminal.
- Backend-owned replies are suppressed when terminal replies are mirrored.

## Persistent daemon

Use for: How does the daemon persist, reconnect, and recover named sessions?

- [`PersistentSession`](../../crates/festerm-sessiond/src/lib.rs) — Daemon-backed client for resume, reconnect, and recovery sync
- [`mirror_terminal_output`](../../crates/festerm-sessiond/src/main.rs) — Backend-owned mirror drains replies while ingesting terminal bytes

Evidence:
- [`native_discovery_churn_reconnect_pins_generation_and_explicit_registry`](../../crates/festerm-sessiond/tests/native_daemon.rs) — Generation pinning and reconnect semantics

Caveats:
- Daemon protocol and recovery schema versions must remain compatible.
- Reconnects intentionally keep same-generation takeover policy.
- RecoverySync is session-ordered and not shell-controlled output.

## Host binding

Use for: How are authenticated native bindings stored, imported, and published?

- [`Binding`](../../crates/festerm-sessiond/src/native_binding.rs) — Generation-scoped native binding identity and source authority
- [`ImportedBinding`](../../crates/festerm-sessiond/src/host_binding.rs) — Protected host-side import state for a bound session record
- [`register_bound_profile`](../../crates/festerm-sessiond/src/host_binding.rs) — Associates an authenticated source with a saved profile before publish

Evidence:
- [`bound_profile_export_off_on_preserves_exact_source_and_writer`](../../crates/festerm-sessiond/src/host_binding.rs) — Prepared profile remains bound to the exact source and writer

Caveats:
- Record and source identity must match the current private-root authority.
- Switch and release are idempotent only under exact generation state.
- Native and host admission must preserve the original binding namespace.

## Lease attachment

Use for: How are attachment, lease renewal, and stop states coordinated for a generation?

- [`SessionControl`](../../crates/festerm-sessiond/src/host_control.rs) — Protected host catalog and attachment admission state machine
- [`DaemonLease`](../../crates/festerm-sessiond/src/host_lease.rs) — Persisted generation lease, attachment ticket, and revoke state
- [`DaemonWatch`](../../crates/festerm-sessiond/src/host_lease.rs) — Supervisor guarding deadlines and restart-safe stop decisions

Evidence:
- [`lease_supervisor_restart_and_busy_storage_cannot_restart_expired_grace`](../../crates/festerm-sessiond/src/host_lease.rs) — Restart-safe lease supervision and contention handling

Caveats:
- Per-generation grant and lease states must stay in sync under lock.
- Attachment cancellation and commit outcomes must not race past deadline.
- Stop and revoke paths require exact generation and fresh authorization.

## Terminal flow

Use for: How does the app apply output, resize, and recovery events in wire order?

- [`SessionController`](../../app/festerm/src/session_controller.rs) — App-owned terminal writer with pending input and generation tracking
- [`pump_session_events`](../../app/festerm/src/session_controller.rs) — Applies output, resize, recovery, and lifecycle events in order

Evidence:
- [`authoritative_resize_and_output_are_applied_in_wire_order_without_duplicate_replies`](../../app/festerm/src/session_controller.rs) — Output and resize ordering while suppressing duplicate backend replies

Caveats:
- terminal_replies_owned_by_backend blocks duplicate forwarding.
- pump_session_events respects MAX_INGEST_BYTES_PER_SESSION_SLICE.
- Output and resize events are applied in session wire order.
