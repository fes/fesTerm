<!-- agent-navigation: {"domain": "ssh-sftp", "generator": "2", "model": "mai-code-1.1-flash", "sources": "8a89b1afc4e9321cc456ad55db21084a5b8735be3bac891ae2ab0a8a3875ee7f"} -->
# SSH transport, trust, and SFTP

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns SSH trust enforcement, GUI-backed SFTP session setup, and bounded remote transfer workflows.

Canonical docs: [docs/sftp-ui-design.md](../../docs/sftp-ui-design.md)

## ssh trust gate

Use for: Before shell or SFTP work can proceed, verify host identity and permit or reject the connection.

- [`HostIdentity`](../../crates/festerm-ssh/src/lib.rs) — canonical host and port identity used for trust decisions
- [`SshSession`](../../crates/festerm-ssh/src/lib.rs) — owns transport, auth, and the host-key decision gate
- [`connect_gui_sftp_session`](../../crates/festerm-ssh/src/lib.rs) — pauses GUI SFTP until trust is explicitly resolved

Evidence:
- [`controlled_openssh_interactive_password_interoperability`](../../crates/festerm-ssh/tests/openssh_interop.rs) — host-key prompt appears before password in the OpenSSH path
- [`controlled_openssh_automatic_recovery_stops_when_host_key_change_is_rejected`](../../crates/festerm-ssh/tests/openssh_interop.rs) — rejected key changes stop recovery instead of proceeding

Caveats:
- trust is keyed by canonical host and port, so mismatches are easy to miss
- pending prompts pause the worker without dropping the TCP connection
- a host-key rejection blocks the current connection path instead of auto-recovering

## gui sftp connect

Use for: The GUI must open a raw SFTP session while keeping a dedicated runtime alive across trust prompts.

- [`connect_gui_sftp_session`](../../crates/festerm-ssh/src/lib.rs) — creates a dedicated connect thread and yields trust prompts as needed
- [`GuiSftpSessionConnectOutcome`](../../crates/festerm-ssh/src/lib.rs) — represents connected or trust-paused GUI SFTP states
- [`SftpSession`](../../crates/festerm-ssh/src/sftp.rs) — wraps the authenticated russh SFTP client and keepalive state

Evidence:
- [`controlled_openssh_interactive_password_interoperability`](../../crates/festerm-ssh/tests/openssh_interop.rs) — GUI connect resolves trust before credential handling

Caveats:
- the connect path keeps a dedicated runtime so russh dispatch survives the handshake
- dropping the completion cancels the connect attempt and tears down the thread
- GUI SFTP rejects interactive auth and requires explicit credentials

## sftp transfer queue

Use for: A GUI transfer batch needs deterministic queueing, collision handling, and publication certainty.

- [`SftpTransferRequest`](../../crates/festerm-ssh/src/sftp_transfer.rs) — validates local and remote path pairs before scheduling work
- [`SftpTransferManager`](../../crates/festerm-ssh/src/sftp_transfer.rs) — owns queued transfers, batched review, and event publication
- [`SftpCollisionResolution`](../../crates/festerm-ssh/src/sftp_transfer.rs) — decides replace, skip, keep-both, or batch-scoped conflict handling

Evidence:
- [`single_upload_lost_open_reply_reports_uncertainty_with_primary_error`](../../crates/festerm-ssh/src/sftp.rs) — uncertain open replies preserve uncertainty instead of claiming success
- [`collision_decisions_replace_skip_keep_both_and_apply_to_all_are_batch_scoped`](../../crates/festerm-ssh/src/sftp_transfer.rs) — collision decisions stay within one transfer batch

Caveats:
- remote names and listings are untrusted; validation occurs before any write
- uncertain output is preserved without claiming ownership or deletion authority
- the queue reserves one replacement-review admission at a time

## app remote sftp

Use for: A GUI tab reads remote files or reopens a remote pane after trust resolves.

- [`connect_remote_session`](../../app/festerm/src/sftp_file_manager.rs) — bridges profile auth and host-key resolution into GUI SFTP
- [`RemoteFileCapability`](../../app/festerm/src/remote_files.rs) — binds a live remote read to a verified transport and endpoint identity
- [`LiveRemoteFileRequestor`](../../crates/festerm-ssh/src/lib.rs) — cloned request handle for bounded snapshot reads on one live session

Evidence:
- [`live_remote_file_read_returns_exact_bytes_and_honest_bounds`](../../crates/festerm-ssh/tests/live_remote_files.rs) — remote reads surface exact bytes plus honest max-length boundaries
- [`controlled_openssh_interactive_password_interoperability`](../../crates/festerm-ssh/tests/openssh_interop.rs) — the app path resolves host trust before prompting for credentials

Caveats:
- remote reads are bound to a verified fingerprint and transport generation to avoid stale reads
- terminal and GUI SFTP lifecycles stay separate even when they share a profile
- a host-key prompt is resume-oriented; dropping the completion cancels the connect attempt
