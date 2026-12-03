<!-- agent-navigation: {"domain": "sessions", "generator": "2", "model": "mai-code-1.1-flash", "sources": "c4cc0f9bca76d2f059eda2fedfc9476445163255994734bcc5f7af229812e566"} -->
# Sessions, PTY, serial, and persistence daemon

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns the runtime-agnostic session contract, PTY/serial adapters, daemon-backed persistence, and host-control policy around session registration and recovery.

Canonical docs: [ARCHITECTURE.md](../../ARCHITECTURE.md)

## Session contract

Use for: Which lifecycle, queue, and reply rules apply to every backend?

- [`SessionLifecycle`](../../crates/festerm-session/src/lib.rs) — terminal-only rules and disconnected-vs-failed behavior
- [`SessionEvent`](../../crates/festerm-session/src/lib.rs) — ordered output, recovery, resize, and lifecycle events
- [`PersistentSession`](../../crates/festerm-sessiond/src/lib.rs) — daemon-backed client implementing the contract

Evidence:
- [`automation_epoch_invalidates_on_every_transition`](../../crates/festerm-session/src/lib.rs) — admission epochs serialize with lifecycle transitions
- [`automation_epoch_transitions_serialize_with_admission`](../../crates/festerm-session/src/lib.rs) — transition ordering is required for safe automation

Caveats:
- Events never mutate Terminal directly.
- SessionLifecycle::Disconnected is not terminal.
- Backend-owned replies suppress duplicate terminal replies.

## PTY and serial

Use for: Which concrete backend owns PTY or serial I/O and queue pressure?

- [`LocalPtySession`](../../crates/festerm-pty/src/lib.rs) — local PTY backend with process lifetime and I/O
- [`SerialSession`](../../crates/festerm-serial/src/lib.rs) — serial adapter reporting lifecycle and stop ordering

Evidence:
- [`automation_reservation_preserves_order_and_releases_cancelled_slots`](../../crates/festerm-pty/src/lib.rs) — PTY automation reservations stay ordered under cancellation
- [`automation_epoch_closes_when_serial_stop_event_is_lost`](../../crates/festerm-serial/src/lib.rs) — serial sessions cannot leave automation admitted on lost stop

Caveats:
- Output can be coalesced behind backpressure before queue room is available.
- Resize acknowledgements are generation-tagged when supported.
- A lost stop event must never leave automation admitted.

## Persistent daemon

Use for: How does the daemon persist, reconnect, and recover named sessions?

- [`PersistentSession`](../../crates/festerm-sessiond/src/lib.rs) — attach, reconnect, recovery sync, and generation-aware takeover
- [`resume_discovered_in`](../../crates/festerm-sessiond/src/lib.rs) — generation-pinned attach path for unattached daemon sessions
- [`mirror_terminal_output`](../../crates/festerm-sessiond/src/main.rs) — backend-owned terminal mirror that drains recovery bytes

Evidence:
- [`native_discovery_churn_reconnect_pins_generation_and_explicit_registry`](../../crates/festerm-sessiond/tests/native_daemon.rs) — generation pinning and reconnect semantics under churn
- [`native_ssh_remote_sessiond_adopts_snapshot_and_reattaches_same_live_generation`](../../crates/festerm-sessiond/tests/remote_ssh.rs) — remote attach and recovery ordering stay on the live generation

Caveats:
- Protocol and recovery schema versions must remain compatible.
- Reconnects keep same-generation takeover semantics.
- RecoverySync is session-ordered and not shell-controlled output.

## Terminal flow

Use for: How does the app apply output, resize, and recovery events in wire order?

- [`SessionController`](../../app/festerm/src/session_controller.rs) — app-owned terminal writer with pending input and generation tracking
- [`pump_session_events`](../../app/festerm/src/session_controller.rs) — drains SessionEvent stream and applies output and resize in order

Evidence:
- [`native_daemon_snapshot_matches_fresh_terminal_after_large_output`](../../crates/festerm-sessiond/tests/native_daemon.rs) — large-output recovery keeps snapshot consistent with live output
- [`invalid_remote_snapshots_never_adopt_or_displace_the_live_session`](../../crates/festerm-sessiond/tests/remote_ssh.rs) — recovery payloads are rejected before mutating terminal state

Caveats:
- terminal_replies_owned_by_backend blocks duplicate forwarding.
- MAX_INGEST_BYTES_PER_SESSION_SLICE bounds a single pump slice.
- Output and resize events are applied in session wire order.

## Host controls

Use for: How are daemon-side attachment, policy, and catalog guarantees enforced?

- [`SessionControl`](../../crates/festerm-sessiond/src/host_control.rs) — daemon-side registration, exact-generation attachment, and lease publication
- [`CatalogProfileSnapshot`](../../crates/festerm-sessiond/src/catalog_cas.rs) — catalog snapshot reconciles only current native grant and profile state
- [`CatalogMetadataObservation`](../../crates/festerm-sessiond/src/orphan_catalog.rs) — read-only orphan-catalog diagnostics and authorization refusal

Evidence:
- [`shared_profile_catalog_is_advertised_while_stopped_and_fences_old_revisions`](../../crates/festerm-sessiond/tests/host_control.rs) — catalog publication and revision fencing hold across stop and attach transitions
- [`native_attach_publication_waits_for_fresh_policy_without_replaying_attachment`](../../crates/festerm-sessiond/tests/host_control.rs) — attachment publication waits for fresh policy before any durable effect

Caveats:
- Exact generation and binding identity must match native authority before any state change.
- Catalog reconciliation must refuse stale grants or mismatched namespaces.
- Publication waits for fresh policy before durable attachment effects.
