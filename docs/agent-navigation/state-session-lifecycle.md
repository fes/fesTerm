<!-- agent-navigation: {"cited": ["crates/festerm-javascript-session/src/lib.rs", "crates/festerm-sessiond/src/lib.rs", "crates/festerm-tunnel-bridge/src/mobile.rs"], "domain": "state-session-lifecycle", "generator": "2", "model": "mai-code-1.1-flash", "sources": "ded80780f1506146f08bf7ae88df45a4afa289924eee020d4d9dc61b3c2a114a", "state_version": "2"} -->
# State model: Session lifecycle

> Generated candidate model of `crates/festerm-session/src/lib.rs::SessionLifecycle`. States and the
> terminal set are parsed from source; transitions are model-proposed and kept
> only if the cited function's body names the target state. Not checked
> against runtime traces; verify in source.

Domain: [Sessions, PTY, serial, and persistence daemon](sessions.md). States: Starting (initial), Running, Stopping, Disconnected, Exited (terminal), Failed (terminal), Stopped (terminal).

| From | To | Trigger | Evidence |
| --- | --- | --- | --- |
| Starting | Running | transport connects after adoption | `crates/festerm-sessiond/src/lib.rs::client_worker`<br>`crates/festerm-tunnel-bridge/src/mobile.rs::run` |
| Starting | Disconnected | reconnect attempt fails | `crates/festerm-sessiond/src/lib.rs::reconnect_failed` |
| Running | Stopping | shutdown requested by caller | `crates/festerm-javascript-session/src/lib.rs::request_stop` |
| Running | Disconnected | daemon or transport closes unexpectedly | `crates/festerm-sessiond/src/lib.rs::client_worker`<br>`crates/festerm-tunnel-bridge/src/mobile.rs::finish` |
| Running | Exited | remote session exits cleanly | `crates/festerm-sessiond/src/lib.rs::client_worker` |
| Running | Failed | runtime reports internal failure | `crates/festerm-javascript-session/src/lib.rs::fail` |
| Disconnected | Starting | reconnect requested after transport loss | `crates/festerm-sessiond/src/lib.rs::try_reconnect_selected` |

## Property checks

- FAIL: every state is reachable from Starting (Stopped).
- PASS: terminal states have no outgoing transitions (none).
- FAIL: every non-terminal state has an exit (Stopping).
- FAIL: every reachable state can reach a terminal state (Stopping).

## Coverage

Transitions cite 3 of 18 production files that name a variant. A FAIL
or an uncited file means the model may be incomplete, not that the code is wrong.
Uncited: `app/festerm-mobile/src/live_ssh.rs`, `app/festerm/src/app/gallery.rs`, `app/festerm/src/automation/controller.rs`, `app/festerm/src/automation/mod.rs`, `app/festerm/src/multiplexer_churn.rs`, `app/festerm/src/session_controller.rs`, `app/festerm/src/tabs.rs`, `app/festerm/src/tunnel_reconnect.rs`, `crates/festerm-pty/src/lib.rs`, `crates/festerm-serial/src/lib.rs`, `crates/festerm-session/src/lib.rs`, `crates/festerm-ssh/src/lib.rs`, +3 more.
