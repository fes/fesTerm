<!-- agent-navigation: {"cited": ["crates/festerm-javascript-session/src/lib.rs", "crates/festerm-sessiond/src/lib.rs"], "domain": "state-session-lifecycle", "generator": "2", "model": "mai-code-1.1-flash", "sources": "601215f900f70acb00ca4c9e52c8aacc785a405631ffc069d0c6b40e5f0dc2a4", "state_version": "2"} -->
# State model: Session lifecycle

> Generated candidate model of `crates/festerm-session/src/lib.rs::SessionLifecycle`. States and the
> terminal set are parsed from source; transitions are model-proposed and kept
> only if the cited function's body names the target state. Not checked
> against runtime traces; verify in source.

Domain: [Sessions, PTY, serial, and persistence daemon](sessions.md). States: Starting (initial), Running, Stopping, Disconnected, Exited (terminal), Failed (terminal), Stopped (terminal).

| From | To | Trigger | Evidence |
| --- | --- | --- | --- |
| Starting | Running | runtime start succeeded | `crates/festerm-javascript-session/src/lib.rs::runtime_worker` |
| Starting | Failed | reconnect worker startup failed | `crates/festerm-sessiond/src/lib.rs::try_reconnect` |
| Running | Stopping | shutdown requested | `crates/festerm-javascript-session/src/lib.rs::request_stop` |
| Running | Disconnected | transport failed or was displaced | `crates/festerm-sessiond/src/lib.rs::fail_transport`<br>`crates/festerm-sessiond/src/lib.rs::client_worker` |
| Running | Exited | server exit frame received | `crates/festerm-sessiond/src/lib.rs::client_worker` |
| Running | Failed | runtime validation or execution failed | `crates/festerm-javascript-session/src/lib.rs::fail` |
| Stopping | Stopped | runtime closed cleanly | `crates/festerm-javascript-session/src/lib.rs::runtime_worker` |
| Disconnected | Starting | manual reconnect requested | `crates/festerm-sessiond/src/lib.rs::try_reconnect` |
| Failed | Starting | manual reconnect requested | `crates/festerm-sessiond/src/lib.rs::try_reconnect` |

## Property checks

- PASS: every state is reachable from Starting (all reachable).
- FAIL: terminal states have no outgoing transitions (Failed→Starting).
- PASS: every non-terminal state has an exit (none).
- PASS: every reachable state can reach a terminal state (all can).

## Coverage

Transitions cite 2 of 18 production files that name a variant. A FAIL
or an uncited file means the model may be incomplete, not that the code is wrong.
Uncited: `app/festerm-mobile/src/live_ssh.rs`, `app/festerm/src/app/gallery.rs`, `app/festerm/src/automation/controller.rs`, `app/festerm/src/automation/mod.rs`, `app/festerm/src/multiplexer_churn.rs`, `app/festerm/src/session_controller.rs`, `app/festerm/src/tabs.rs`, `app/festerm/src/tunnel_reconnect.rs`, `crates/festerm-pty/src/lib.rs`, `crates/festerm-serial/src/lib.rs`, `crates/festerm-session/src/lib.rs`, `crates/festerm-ssh/src/lib.rs`, +4 more.
