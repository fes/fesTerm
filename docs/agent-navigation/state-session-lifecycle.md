<!-- agent-navigation: {"cited": ["crates/festerm-pty/src/lib.rs", "crates/festerm-sessiond/src/lib.rs", "crates/festerm-ssh/src/lib.rs", "crates/festerm-tunnel-bridge/src/host_client/session.rs", "crates/festerm-tunnel-bridge/src/mobile.rs"], "domain": "state-session-lifecycle", "generator": "2", "model": "mai-code-1.1-flash", "sources": "cf4c5d695621747565ce4d31f5024a6de734f47982eb7e97fbbfec4dde5a582f", "state_version": "2"} -->
# State model: Session lifecycle

> Generated candidate model of `crates/festerm-session/src/lib.rs::SessionLifecycle`. States and the
> terminal set are parsed from source; transitions are model-proposed and kept
> only if the cited function's body names the target state. Not checked
> against runtime traces; verify in source.

Domain: [Sessions, PTY, serial, and persistence daemon](sessions.md). States: Starting (initial), Running, Stopping, Disconnected, Exited (terminal), Failed (terminal), Stopped (terminal).

| From | To | Trigger | Evidence |
| --- | --- | --- | --- |
| Starting | Running | connection established and authenticated | `crates/festerm-ssh/src/lib.rs::ssh_worker`<br>`crates/festerm-tunnel-bridge/src/host_client/session.rs::refresh` |
| Starting | Failed | permanent auth or connection failure before running | `crates/festerm-ssh/src/lib.rs::ssh_failure_with_kind`<br>`crates/festerm-tunnel-bridge/src/host_client/session.rs::refresh` |
| Starting | Stopped | shutdown requested before transport established | `crates/festerm-ssh/src/lib.rs::ssh_worker`<br>`crates/festerm-sessiond/src/lib.rs::client_worker` |
| Running | Stopping | stop requested | `crates/festerm-pty/src/lib.rs::request_stop` |
| Running | Disconnected | transport lost without durable recovery | `crates/festerm-ssh/src/lib.rs::ssh_worker`<br>`crates/festerm-tunnel-bridge/src/host_client/session.rs::event` |
| Running | Exited | remote process exited | `crates/festerm-ssh/src/lib.rs::ssh_worker` |
| Running | Stopped | host detach response received | `crates/festerm-tunnel-bridge/src/host_client/session.rs::event`<br>`crates/festerm-tunnel-bridge/src/mobile.rs::finish` |
| Stopping | Stopped | shutdown cleanup completed | `crates/festerm-ssh/src/lib.rs::sftp_worker` |
| Disconnected | Starting | user requests reconnect after disconnect | `crates/festerm-ssh/src/lib.rs::ssh_worker` |
| Disconnected | Running | recovery snapshot restored | `crates/festerm-sessiond/src/lib.rs::client_worker` |

## Property checks

- PASS: every state is reachable from Starting (all reachable).
- PASS: terminal states have no outgoing transitions (none).
- PASS: every non-terminal state has an exit (none).
- PASS: every reachable state can reach a terminal state (all can).

## Coverage

Transitions cite 5 of 18 production files that name a variant. A FAIL
or an uncited file means the model may be incomplete, not that the code is wrong.
Uncited: `app/festerm-mobile/src/live_ssh.rs`, `app/festerm/src/app/gallery.rs`, `app/festerm/src/automation/controller.rs`, `app/festerm/src/automation/mod.rs`, `app/festerm/src/multiplexer_churn.rs`, `app/festerm/src/session_controller.rs`, `app/festerm/src/tabs.rs`, `app/festerm/src/tunnel_reconnect.rs`, `crates/festerm-javascript-session/src/lib.rs`, `crates/festerm-serial/src/lib.rs`, `crates/festerm-session/src/lib.rs`, `crates/festerm-tunnel-bridge/src/host_terminal/native.rs`, +1 more.
