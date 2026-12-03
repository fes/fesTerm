<!-- agent-navigation: {"cited": ["crates/festerm-pty/src/lib.rs", "crates/festerm-ssh/src/lib.rs", "crates/festerm-tunnel-bridge/src/host_client/session.rs"], "domain": "state-session-lifecycle", "generator": "2", "model": "mai-code-1.1-flash", "sources": "469fe2d297b3faabe39afd9df37a842d8feb1ccb708c634da8bfc088ee164adf", "state_version": "2"} -->
# State model: Session lifecycle

> Generated candidate model of `crates/festerm-session/src/lib.rs::SessionLifecycle`. States and the
> terminal set are parsed from source; transitions are model-proposed and kept
> only if the cited function's body names the target state. Not checked
> against runtime traces; verify in source.

Domain: [Sessions, PTY, serial, and persistence daemon](sessions.md). States: Starting (initial), Running, Stopping, Disconnected, Exited (terminal), Failed (terminal), Stopped (terminal).

| From | To | Trigger | Evidence |
| --- | --- | --- | --- |
| Starting | Running | connection established and session is ready | `crates/festerm-ssh/src/lib.rs::ssh_worker` |
| Starting | Disconnected | transport lost before session reached running | `crates/festerm-ssh/src/lib.rs::ssh_worker` |
| Starting | Failed | startup or attach failure | `crates/festerm-tunnel-bridge/src/host_client/session.rs::refresh` |
| Running | Stopping | shutdown requested | `crates/festerm-ssh/src/lib.rs::sftp_worker` |
| Running | Disconnected | transport dropped while session was live | `crates/festerm-ssh/src/lib.rs::ssh_worker` |
| Running | Failed | worker or child process fails | `crates/festerm-pty/src/lib.rs::publish_terminal` |
| Running | Stopped | session detached or ended without running exit | `crates/festerm-tunnel-bridge/src/host_client/session.rs::event` |
| Stopping | Stopped | shutdown finishes cleanly | `crates/festerm-ssh/src/lib.rs::sftp_worker` |
| Disconnected | Starting | manual reconnect requested | `crates/festerm-ssh/src/lib.rs::ssh_worker` |
| Disconnected | Running | reconnect succeeds and session resumes | `crates/festerm-ssh/src/lib.rs::ssh_worker` |

## Property checks

- FAIL: every state is reachable from Starting (Exited).
- PASS: terminal states have no outgoing transitions (none).
- PASS: every non-terminal state has an exit (none).
- PASS: every reachable state can reach a terminal state (all can).

## Coverage

Transitions cite 3 of 18 production files that name a variant. A FAIL
or an uncited file means the model may be incomplete, not that the code is wrong.
Uncited: `app/festerm-mobile/src/live_ssh.rs`, `app/festerm/src/app/gallery.rs`, `app/festerm/src/automation/controller.rs`, `app/festerm/src/automation/mod.rs`, `app/festerm/src/multiplexer_churn.rs`, `app/festerm/src/session_controller.rs`, `app/festerm/src/tabs.rs`, `app/festerm/src/tunnel_reconnect.rs`, `crates/festerm-javascript-session/src/lib.rs`, `crates/festerm-serial/src/lib.rs`, `crates/festerm-session/src/lib.rs`, `crates/festerm-sessiond/src/lib.rs`, +3 more.
