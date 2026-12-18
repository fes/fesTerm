<!-- agent-navigation: {"cited": ["crates/festerm-javascript-session/src/lib.rs", "crates/festerm-pty/src/lib.rs", "crates/festerm-serial/src/lib.rs", "crates/festerm-sessiond/src/lib.rs", "crates/festerm-ssh/src/lib.rs", "crates/festerm-tunnel-bridge/src/mobile.rs"], "domain": "state-session-lifecycle", "generator": "2", "model": "mai-code-2-flash", "sources": "83b01fc7be4392f9ef5d8752ef79b3ff8658c7b90ebeaa0b4c991497b9bc8fe4", "state_version": "2"} -->
# State model: Session lifecycle

> Generated candidate model of `crates/festerm-session/src/lib.rs::SessionLifecycle`. States and the
> terminal set are parsed from source; transitions are model-proposed and kept
> only if the cited function's body names the target state. Not checked
> against runtime traces; verify in source.

Domain: [Sessions, PTY, serial, and persistence daemon](sessions.md). States: Starting (initial), Running, Stopping, Disconnected, Exited (terminal), Failed (terminal), Stopped (terminal).

| From | To | Trigger | Evidence |
| --- | --- | --- | --- |
| Starting | Running | Backend successfully establishes and adopts its transport or process | `crates/festerm-sessiond/src/lib.rs::client_worker`<br>`crates/festerm-tunnel-bridge/src/mobile.rs::run` |
| Starting | Disconnected | Initial connection is lost or recovery is unavailable | `crates/festerm-sessiond/src/lib.rs::client_worker`<br>`crates/festerm-ssh/src/lib.rs::ssh_worker` |
| Starting | Failed | Backend startup or process initialization fails | `crates/festerm-ssh/src/lib.rs::ssh_failure_with_kind`<br>`crates/festerm-javascript-session/src/lib.rs::runtime_worker` |
| Starting | Stopped | Shutdown or cancellation interrupts startup | `crates/festerm-sessiond/src/lib.rs::finish_cancelled_reconnect`<br>`crates/festerm-ssh/src/lib.rs::ssh_worker` |
| Running | Stopping | User requests shutdown | `crates/festerm-pty/src/lib.rs::request_stop`<br>`crates/festerm-javascript-session/src/lib.rs::request_stop` |
| Running | Disconnected | The transport is lost without a completed recovery | `crates/festerm-sessiond/src/lib.rs::fail_transport`<br>`crates/festerm-ssh/src/lib.rs::ssh_worker` |
| Running | Exited | The child process or remote shell exits normally | `crates/festerm-pty/src/lib.rs::control_worker`<br>`crates/festerm-sessiond/src/lib.rs::client_worker` |
| Running | Failed | An output, input, resize, or transport worker operation fails | `crates/festerm-pty/src/lib.rs::control_worker`<br>`crates/festerm-javascript-session/src/lib.rs::runtime_worker` |
| Running | Stopped | User detaches or shuts down the session | `crates/festerm-tunnel-bridge/src/mobile.rs::finish` |
| Stopping | Failed | Shutdown cleanup reports a worker failure | `crates/festerm-serial/src/lib.rs::control_worker` |
| Stopping | Stopped | Shutdown cleanup completes | `crates/festerm-serial/src/lib.rs::control_worker`<br>`crates/festerm-javascript-session/src/lib.rs::runtime_worker` |
| Disconnected | Starting | A manual or automatic reconnect begins | `crates/festerm-sessiond/src/lib.rs::try_reconnect_selected`<br>`crates/festerm-ssh/src/lib.rs::ssh_worker` |
| Disconnected | Running | A reconnect successfully establishes a fresh transport | `crates/festerm-sessiond/src/lib.rs::client_worker`<br>`crates/festerm-ssh/src/lib.rs::ssh_worker` |
| Disconnected | Failed | Reconnect worker creation or permanent connection fails | `crates/festerm-sessiond/src/lib.rs::try_reconnect_selected`<br>`crates/festerm-ssh/src/lib.rs::ssh_failure_with_kind` |
| Disconnected | Stopped | User shuts down while disconnected or reconnect is cancelled | `crates/festerm-sessiond/src/lib.rs::finish_cancelled_reconnect` |
| Failed | Starting | A reconnect is requested after a retryable failure | `crates/festerm-sessiond/src/lib.rs::try_reconnect_selected` |

## Property checks

- PASS: every state is reachable from Starting (all reachable).
- FAIL: terminal states have no outgoing transitions (Failed→Starting).
- PASS: every non-terminal state has an exit (none).
- PASS: every reachable state can reach a terminal state (all can).

## Coverage

Transitions cite 6 of 18 production files that name a variant. A FAIL
or an uncited file means the model may be incomplete, not that the code is wrong.
Uncited: `app/festerm-mobile/src/live_ssh.rs`, `app/festerm/src/app/gallery.rs`, `app/festerm/src/automation/controller.rs`, `app/festerm/src/automation/mod.rs`, `app/festerm/src/multiplexer_churn.rs`, `app/festerm/src/session_controller.rs`, `app/festerm/src/tabs.rs`, `app/festerm/src/tunnel_reconnect.rs`, `crates/festerm-session/src/lib.rs`, `crates/festerm-tunnel-bridge/src/host_client/session.rs`, `crates/festerm-tunnel-bridge/src/host_terminal/native.rs`, `crates/festerm-tunnel-bridge/src/transport.rs`.
