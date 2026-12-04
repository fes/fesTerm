<!-- agent-navigation: {"domain": "automation", "generator": "2", "model": "mai-code-1.1-flash", "sources": "642922f1d1403ee70cc7e8966e4f811acf1ade0da2978b66255898a311b4f5b6"} -->
# Automation, workflows, and MCP

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns brokered automation authority, frozen workflow inputs, controller enrollment gating, and MCP protocol state around terminal observation and control.

Canonical docs: [docs/automation-design.md](../../docs/automation-design.md)

## Authority kernel

Use for: A native review decides whether a connection may observe or control an exact target and how revocation is enforced.

- [`Broker`](../../crates/festerm-automation/src/broker.rs) — Owns grant state, exact-target revocation, and controller enrollment bounds
- [`NativeApproval`](../../crates/festerm-automation/src/types.rs) — Binds reviewed scope, target refs, and native handoff decisions

Evidence:
- [`workflow_concurrency_is_bounded_per_principal_and_globally`](../../crates/festerm-automation/src/tests.rs) — Shows approvals and starts are bounded and stale inputs are rejected

Caveats:
- A connection is never a grant; only broker-owned approval yields authority.
- Exact target refs and epochs must match or an approval is revoked.
- Grant admission and revocation enforce the same target identity, not bundle name.

## Workflow intake

Use for: A selected bundle, parameter mapping, and native approval are validated before a workflow run starts.

- [`NativeCommand`](../../app/festerm/src/automation/mod.rs) — Routes workflow approval, start, and denial commands from the native UI
- [`FrozenInvocation`](../../crates/festerm-automation-workflow/src/lib.rs) — Binds the reviewed bundle, parameter digest, target map, and requested scope

Evidence:
- [`workflow_concurrency_is_bounded_per_principal_and_globally`](../../crates/festerm-automation/src/tests.rs) — Shows workflow approvals and starts are bounded and cannot replay stale input

Caveats:
- Manifest and parameter digests must match; stale or mismatched workflow input is rejected.
- Scopes are capped by exact target refs and capability checks, not bundle name or path.
- Frozen inputs are projected before any live run; they are not permission to access a session.

## Controller flow

Use for: Adapter channels, privacy gates, and controller enrollment are checked before terminal actions are sent.

- [`freeze_association`](../../app/festerm/src/automation/controller.rs) — Locks a reviewed controller enrollment to its exact target and validity window
- [`FrozenAssociation`](../../app/festerm/src/automation/controller.rs) — Carries the exact identity, target, and validity token for a live enrollment

Evidence:
- [`automation_privacy_loss_revokes_every_principal_and_invalidates_targets`](../../app/festerm/src/automation/tests.rs) — Shows privacy loss and disconnects revoke grants without restoring them

Caveats:
- The privacy gate must close before grant admission or output can proceed.
- Disconnect, privacy loss, and takeover cut old reservations without replaying uncertain actions.
- A frozen association is only valid if target, window, enrollment, and identity still match.

## MCP protocol

Use for: Tool calls, negotiation, and completion semantics are validated for MCP observation and control.

- [`Operation`](../../crates/festerm-automation-mcp/src/lib.rs) — Defines typed protocol operations for pairing, registration, and terminal reads
- [`Machine`](../../crates/festerm-automation-mcp/src/lib.rs) — Owns lifecycle, in-flight IDs, and completion or refusal logic

Evidence:
- [`handshake_sequence_negotiation_and_ping`](../../crates/festerm-automation-mcp/tests/protocol.rs) — Proves initialize, negotiation, and lifecycle transitions across protocol versions
- [`initialization_requires_params_and_discards_untrusted_metadata`](../../crates/festerm-automation-mcp/tests/protocol.rs) — Verifies client metadata and grant-like fields are discarded as untrusted protocol input

Caveats:
- The machine owns protocol state, not transport authentication or authorization.
- Client metadata and JSON-RPC IDs are never treated as identity or grant.
- Staged qualification gates catalog and input features separately from backend authorization.

## JavaScript runtime

Use for: Contained program execution and digest-bound save storage are reviewed without granting automation authority.

- [`JavaScriptProgramLaunch`](../../crates/festerm-automation-js/src/program.rs) — Captures reviewed terminal-only launch capabilities and worker generation
- [`ProgramSupervisor`](../../crates/festerm-automation-js/src/program_supervisor.rs) — Owns confined workers and disclosure fences around process IPC and event delivery
- [`ProgramStorageHost`](../../crates/festerm-automation-js/src/program_storage.rs) — Bounds program save and load requests to host-provided storage

Evidence:
- [`tw2k2_plays_through_the_confined_program_worker`](../../crates/festerm-automation-js/tests/tw2k2_program_compatibility.rs) — Exercises the real confined program worker

Caveats:
- Programs do not gain automation-target authority or unreviewed storage.
- The worker generation and delivery fence must remain live before process IPC or events.
- Developer routes remain default-off and must be selected explicitly.
