<!-- agent-navigation: {"domain": "terminal-core", "generator": "2", "model": "mai-code-1.1-flash", "sources": "e652394882124cf1b216f04f4c4d62788e4f08b4d8bf7b380bcd69da9a7a1ed7"} -->
# Terminal core and fixtures

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Terminal core owns VT parsing, screen state, and recovery-safe input and queue semantics for a single presented terminal.

Canonical docs: [tests/fixtures/README.md](../../tests/fixtures/README.md), [docs/standards-and-implementation-notes.md](../../docs/standards-and-implementation-notes.md)

## Parser to output

Use for: When PTY bytes fail at the parser boundary or reset semantics must be checked

- [`Parser`](../../crates/festerm-core/src/parser.rs) — VT parser state machine for CSI/DCS/OSC recovery and ground-state transitions
- [`ingest`](../../crates/festerm-core/src/terminal.rs) — ASCII fast path plus parser loop for raw PTY output

Evidence:
- [`ris_restores_fresh_visible_behavior_after_arbitrary_output`](../../crates/festerm-core/tests/parser_properties.rs) — RIS resets visible state after hostile output
- [`assert_invariants`](../../crates/festerm-core/tests/parser_properties.rs) — Cursor and grid bounds stay valid with arbitrary bytes

Caveats:
- Ground-state ambiguity from raw C1 and UTF-8 bytes is easy to regress.
- CSI parameter overflow and string terminators must reset cleanly.
- Printable ASCII fast path must not bypass parser state or wrap semantics.

## Input transport

Use for: When key, paste, focus, or mouse events must become PTY bytes without mutating the queue

- [`InputEvent`](../../crates/festerm-core/src/input.rs) — UI contract for keys, paste, focus, and mouse events
- [`handle_input`](../../crates/festerm-core/src/terminal.rs) — Mode-aware encoding and atomic queue admission for typed input

Evidence:
- [`prepared_input_matches_core_encoding_without_mutating_the_queue`](../../crates/festerm-core/src/input.rs) — Prepared bytes match terminal modes without mutating queued input

Caveats:
- Mode-dependent bytes differ across DECKPAM and DECAWM.
- Bracketed paste must remain atomic or markers remain unclosed.
- Queue overflow must be observable and sticky.

## Screen reflow

Use for: When resizing, wrapping, or scrollback logic is changing

- [`Screen`](../../crates/festerm-core/src/screen.rs) — Visible grid, dirty rows, and cell ownership for the presented screen
- [`resize_with_content_positions`](../../crates/festerm-core/src/terminal.rs) — Reflows primary screen while preserving logical content anchors across resize

Evidence:
- [`assert_invariants`](../../crates/festerm-core/tests/parser_properties.rs) — Cursor and screen bounds remain valid across arbitrary output

Caveats:
- Two-cell graphemes and continuation cells are easy to break.
- Resize must preserve logical anchors and margins without double-wrap.
- Alternate-screen and scrollback state can drift if not restored together.

## Recovery invariants

Use for: When a live terminal cannot produce a recovery snapshot or preflight must gate deserialization

- [`validate_recovery_snapshot`](../../crates/festerm-core/src/terminal.rs) — Rejects queued replies/input and invalid wrapped or UTF-8 states before adoption
- [`RecoveryAllocationLimits`](../../crates/festerm-core/src/recovery_preflight.rs) — Allocation-only Host Compact32 projection before JSON model decode

Evidence:
- [`recovery_snapshots_validate_terminal_state_before_adoption`](../../crates/festerm-core/src/lib.rs) — Validates parser, UTF-8, screen, and queue state before adoption
- [`recovery_preflight_valid_maximum_both_screens_and_partial_states`](../../crates/festerm-core/src/recovery_preflight/tests.rs) — Preflight accepts valid recovery snapshots and rejects oversized allocations before decode

Caveats:
- Recovery validation must reject queued replies and input even if they are otherwise valid.
- Wide-cluster and margin-edge wrap state must be validated before adoption.
- Allocation preflight must fail before model decode, not after a large allocation.
