<!-- agent-navigation: {"domain": "sessions", "generator": "2", "model": "mai-code-1.1-flash", "sources": "e6fcdad3baa7c75c005a7553018dec0d8059e858a67fe9e2eafe193c860b3da5"} -->
# Sessions, PTY, serial, and persistence daemon

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Owns session lifecycle contracts, daemon-backed PTY persistence, binding authority, and app-side terminal event ingestion for local and recovered sessions.

Canonical docs: [ARCHITECTURE.md](../../ARCHITECTURE.md)

## Session contract

Use for: Which lifecycle, queue, and reply rules apply to every backend?

- [`crates/festerm-session/src/lib.rs`](../../crates/festerm-session/src/lib.rs) — Core backend contract for lifecycle, output, resize, recovery, and reply ownership.
- [`crates/festerm-session/src/automation_input.rs`](../../crates/festerm-session/src/automation_input.rs) — Bounded automation input and queue admission for backend-driven session control.

Evidence:
- [`crates/festerm-session/src/lib.rs`](../../crates/festerm-session/src/lib.rs) — Lifecycle and admission epochs stay ordered across transitions.

Caveats:
- Events never mutate Terminal directly.
- SessionLifecycle::Disconnected is not terminal.
- Backend-owned replies suppress duplicate terminal replies.

## Persistent daemon

Use for: How does the daemon persist, reconnect, and recover named sessions?

- [`crates/festerm-sessiond/src/lib.rs`](../../crates/festerm-sessiond/src/lib.rs) — Daemon-backed client for attach, reconnect, recovery sync, and generation-aware takeover.
- [`crates/festerm-sessiond/src/main.rs`](../../crates/festerm-sessiond/src/main.rs) — Server-side PTY mirror drains backend replies while consuming terminal bytes.

Evidence:
- [`crates/festerm-sessiond/tests/native_daemon.rs`](../../crates/festerm-sessiond/tests/native_daemon.rs) — Shows generation pinning and reconnect semantics under churn.
- [`crates/festerm-sessiond/tests/remote_ssh.rs`](../../crates/festerm-sessiond/tests/remote_ssh.rs) — Covers remote attach and recovery ordering for daemon-backed sessions.

Caveats:
- Protocol and recovery schema versions must stay compatible.
- Reconnects keep same-generation takeover semantics.
- RecoverySync is session-ordered and not shell-controlled output.

## Host binding

Use for: How are authenticated native bindings stored, imported, and published?

- [`crates/festerm-sessiond/src/native_binding.rs`](../../crates/festerm-sessiond/src/native_binding.rs) — Generation-scoped native binding identity and source authority for a protected session.
- [`crates/festerm-sessiond/src/host_binding.rs`](../../crates/festerm-sessiond/src/host_binding.rs) — Associates an authenticated source with a saved profile before publish or switch.

Evidence:
- [`crates/festerm-sessiond/src/host_binding.rs`](../../crates/festerm-sessiond/src/host_binding.rs) — Prepared profiles stay bound to the exact source and writer.

Caveats:
- Record and source identity must match the current private-root authority.
- Switch and release are idempotent only under exact generation state.
- Native and host admission preserve the original binding namespace.

## Terminal flow

Use for: How does the app apply output, resize, and recovery events in wire order?

- [`app/festerm/src/session_controller.rs`](../../app/festerm/src/session_controller.rs) — App-owned terminal writer with pending input, generation tracking, and event pumping.

Evidence:
- [`app/festerm/src/session_controller.rs`](../../app/festerm/src/session_controller.rs) — Applies output and resize events in wire order while suppressing duplicate backend replies.

Caveats:
- terminal_replies_owned_by_backend blocks duplicate forwarding.
- MAX_INGEST_BYTES_PER_SESSION_SLICE bounds a single pump slice.
- Output and resize events are applied in session wire order.
