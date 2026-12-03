<!-- agent-navigation: {"domain": "sessions", "generator": "2", "model": "mai-code-1.1-flash", "sources": "ca812b5b87e419fb1589fdfc242a22f250913b5977ce3952c308606e221da7a5"} -->
# Sessions, PTY, serial, and persistence daemon

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns the terminal session contract, PTY/serial backends, daemon-backed persistence, and host-controlled attachment and recovery.

Canonical docs: [ARCHITECTURE.md](../../ARCHITECTURE.md)

## Session contract

Use for: Which lifecycle, queue, and reply rules apply to every backend?

- [`SessionLifecycle`](../../crates/festerm-session/src/lib.rs) — Lifecycle boundary: Disconnected is non-terminal and terminal replies are backend-owned when required.
- [`Session`](../../crates/festerm-session/src/lib.rs) — Backend contract for I/O, resize, lifecycle, automation epoch, and reply ownership.

Evidence:
- [`automation_epoch_invalidates_on_every_transition`](../../crates/festerm-session/src/lib.rs) — Proves each lifecycle transition invalidates the prior automation epoch.
- [`automation_epoch_transitions_serialize_with_admission`](../../crates/festerm-session/src/lib.rs) — Proves transition ordering is required before automation admission.

Caveats:
- Events never mutate Terminal directly.
- SessionLifecycle::Disconnected is intentionally non-terminal.
- Backend-owned replies suppress duplicate terminal replies.

## PTY and serial

Use for: Which concrete backend owns PTY or serial I/O and queue pressure?

- [`LocalPtySession`](../../crates/festerm-pty/src/lib.rs) — Local PTY worker with bounded event and command queues and automation reservation ordering.
- [`SerialSession`](../../crates/festerm-serial/src/lib.rs) — Serial adapter with stop ordering for lost-port failures and local-only resize semantics.

Evidence:
- [`automation_reservation_preserves_order_and_releases_cancelled_slots`](../../crates/festerm-pty/src/lib.rs) — Proves reservation ordering and cancellation under PTY automation.
- [`automation_epoch_closes_when_serial_stop_event_is_lost`](../../crates/festerm-serial/src/lib.rs) — Proves lost stop events cannot leave automation admitted.

Caveats:
- Output can be coalesced behind backpressure until queue room is available.
- Resize acknowledgements are generation-tagged when supported.
- A lost stop event must never leave automation admitted.

## Persistent daemon

Use for: How does the daemon persist, reconnect, and recover named sessions?

- [`PersistentSession`](../../crates/festerm-sessiond/src/lib.rs) — Attach, reconnect, generation pinning, and takeover logic for daemon-backed sessions.
- [`mirror_terminal_output`](../../crates/festerm-sessiond/src/main.rs) — Daemon-owned recovery terminal replays mirrored bytes and drains terminal replies.

Evidence:
- [`native_discovery_churn_reconnect_pins_generation_and_explicit_registry`](../../crates/festerm-sessiond/tests/native_daemon.rs) — Generation pinning and reconnect semantics under discovery churn.
- [`native_ssh_remote_sessiond_adopts_snapshot_and_reattaches_same_live_generation`](../../crates/festerm-sessiond/tests/remote_ssh.rs) — Remote attach and recovery stay on the live generation.

Caveats:
- Protocol and recovery schema versions must remain compatible.
- Reconnects keep same-generation takeover semantics.
- RecoverySync is session-ordered and not shell-controlled output.

## Terminal flow

Use for: How does the app apply output, resize, and recovery events in wire order?

- [`pump_session_events`](../../app/festerm/src/session_controller.rs) — Drains SessionEvent streams and applies output, resize, and recovery mutations in order.

Evidence:
- [`native_daemon_snapshot_matches_fresh_terminal_after_large_output`](../../crates/festerm-sessiond/tests/native_daemon.rs) — Large-output recovery matches the fresh live terminal state.
- [`invalid_remote_snapshots_never_adopt_or_displace_the_live_session`](../../crates/festerm-sessiond/tests/remote_ssh.rs) — Invalid recovery payloads are rejected before terminal mutation.

Caveats:
- terminal_replies_owned_by_backend blocks duplicate forwarding.
- MAX_INGEST_BYTES_PER_SESSION_SLICE bounds a single pump slice.
- Output and resize events are applied in session wire order.

## Host controls

Use for: How are daemon-side attachment, policy, and catalog guarantees enforced?

- [`SessionControl`](../../crates/festerm-sessiond/src/host_control.rs) — Daemon-side registration, exact-generation attachment, and lease publication.

Evidence:
- [`shared_profile_catalog_is_advertised_while_stopped_and_fences_old_revisions`](../../crates/festerm-sessiond/tests/host_control.rs) — Catalog publication and revision fencing hold during stop and attach transitions.
- [`native_attach_publication_waits_for_fresh_policy_without_replaying_attachment`](../../crates/festerm-sessiond/tests/host_control.rs) — Publication waits for fresh policy before durable attachment effects.

Caveats:
- Exact generation and binding identity must match native authority before any state change.
- Catalog reconciliation must refuse stale grants or mismatched namespaces.
- Publication waits for fresh policy before durable attachment effects.
