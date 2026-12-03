<!-- agent-navigation: {"domain": "sessions", "generator": "2", "model": "mai-code-1.1-flash", "sources": "e6fcdad3baa7c75c005a7553018dec0d8059e858a67fe9e2eafe193c860b3da5"} -->
# Sessions, PTY, serial, and persistence daemon

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns session lifecycle contracts and daemon-backed terminal persistence, including native bindings, PTY recovery, and app-side event ordering in live sessions.

Canonical docs: [ARCHITECTURE.md](../../ARCHITECTURE.md)

## Session contract

Use for: Which lifecycle, queue, and reply rules apply to every backend?

- [`SessionEvent`](../../crates/festerm-session/src/lib.rs) — Lifecycle, output, resize, recovery, and prompt events emitted by backends
- [`Session`](../../crates/festerm-session/src/lib.rs) — Runtime-neutral contract for input, resize, shutdown, and event delivery

Evidence:
- [`automation_epoch_transitions_serialize_with_admission`](../../crates/festerm-session/src/lib.rs) — Proves lifecycle and admission epochs stay ordered across transitions

Caveats:
- Events never mutate Terminal directly.
- SessionLifecycle::Disconnected is not terminal.
- Backend-owned replies suppress duplicate terminal replies.

## Persistent daemon

Use for: How does the daemon persist, reconnect, and recover named sessions?

- [`PersistentSession`](../../crates/festerm-sessiond/src/lib.rs) — Daemon-backed client for resume, reconnect, and recovery sync
- [`mirror_terminal_output`](../../crates/festerm-sessiond/src/main.rs) — Backend-owned mirror drains replies while ingesting terminal bytes

Evidence:
- [`native_discovery_churn_reconnect_pins_generation_and_explicit_registry`](../../crates/festerm-sessiond/tests/native_daemon.rs) — Shows generation pinning and reconnect semantics under churn

Caveats:
- Daemon protocol and recovery schema versions must remain compatible.
- Reconnects intentionally keep same-generation takeover semantics.
- RecoverySync is session-ordered and not shell-controlled output.

## Host binding

Use for: How are authenticated native bindings stored, imported, and published?

- [`Binding`](../../crates/festerm-sessiond/src/native_binding.rs) — Generation-scoped native binding identity and source authority
- [`register_bound_profile`](../../crates/festerm-sessiond/src/host_binding.rs) — Associates an authenticated source with a saved profile before publish

Evidence:
- [`bound_profile_export_off_on_preserves_exact_source_and_writer`](../../crates/festerm-sessiond/src/host_binding.rs) — Prepared profile stays bound to the exact source and writer

Caveats:
- Record and source identity must match the current private-root authority.
- Switch and release are idempotent only under exact generation state.
- Native and host admission preserve the original binding namespace.

## Terminal flow

Use for: How does the app apply output, resize, and recovery events in wire order?

- [`SessionController`](../../app/festerm/src/session_controller.rs) — App-owned terminal writer with pending input and generation tracking
- [`pump_session_events`](../../app/festerm/src/session_controller.rs) — Applies output, resize, recovery, and lifecycle events in order

Evidence:
- [`authoritative_resize_and_output_are_applied_in_wire_order_without_duplicate_replies`](../../app/festerm/src/session_controller.rs) — Shows output and resize ordering while suppressing duplicate backend replies

Caveats:
- terminal_replies_owned_by_backend blocks duplicate forwarding.
- MAX_INGEST_BYTES_PER_SESSION_SLICE bounds a single pump slice.
- Output and resize events are applied in session wire order.
