<!-- agent-navigation: {"domain": "ssh-sftp", "generator": "2", "model": "mai-code-1.1-flash", "sources": "8730b77786d9aa2509acb0662e51e139cbb52b25ad8335006d14352d8772e39d"} -->
# SSH transport, trust, and SFTP

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns SSH trust enforcement, GUI-backed SFTP session setup, and bounded remote transfer workflows.

Canonical docs: [docs/sftp-ui-design.md](../../docs/sftp-ui-design.md)

## ssh trust gate

Use for: The app must accept or reject a host fingerprint before shell or SFTP work continues.

- [`HostIdentity`](../../crates/festerm-ssh/src/lib.rs) — Canonical host and port identity used for trust decisions.
- [`SshSession`](../../crates/festerm-ssh/src/lib.rs) — Owns transport, authentication, and host-key decision gates.
- [`connect_gui_sftp_session`](../../crates/festerm-ssh/src/lib.rs) — Pauses GUI SFTP until the trust prompt is resolved.

Evidence:
- [`controlled_openssh_interactive_password_interoperability`](../../crates/festerm-ssh/tests/openssh_interop.rs) — Host-key prompt appears before password in the OpenSSH path.
- [`controlled_openssh_automatic_recovery_stops_when_host_key_change_is_rejected`](../../crates/festerm-ssh/tests/openssh_interop.rs) — Rejected key changes stop recovery instead of proceeding.

Caveats:
- Host trust is keyed by canonical host and port, so mismatches are easy to miss.
- Pending prompts pause the worker without dropping the TCP connection.
- A host-key rejection blocks the current connection path instead of auto-recovering.

## gui sftp connect

Use for: The GUI opens a raw SFTP session while keeping a dedicated runtime alive through trust prompts.

- [`connect_gui_sftp_session`](../../crates/festerm-ssh/src/lib.rs) — Creates a dedicated connect thread and yields trust prompts as needed.
- [`GuiSftpSessionConnectOutcome`](../../crates/festerm-ssh/src/lib.rs) — Represents connected or trust-paused GUI SFTP states.
- [`SftpSession`](../../crates/festerm-ssh/src/sftp.rs) — Wraps the authenticated russh SFTP client and keepalive state.

Evidence:
- [`controlled_openssh_interactive_password_interoperability`](../../crates/festerm-ssh/tests/openssh_interop.rs) — GUI connect flow resolves trust before credential handling.

Caveats:
- The connect path keeps a dedicated runtime so russh dispatch survives the handshake.
- Dropping the completion cancels the connect attempt and tears down the thread.
- GUI SFTP rejects interactive auth and requires explicit credentials.

## sftp transfer queue

Use for: A GUI transfer batch needs deterministic queueing, collision handling, and publication certainty.

- [`SftpTransferRequest`](../../crates/festerm-ssh/src/sftp_transfer.rs) — Validates local and remote path pairs before scheduling work.
- [`SftpTransferManager`](../../crates/festerm-ssh/src/sftp_transfer.rs) — Owns queued transfers, batched review, and event publication.
- [`SftpCollisionResolution`](../../crates/festerm-ssh/src/sftp_transfer.rs) — Decides replace, skip, keep-both, or batch-scoped conflict handling.

Evidence:
- [`single_upload_lost_open_reply_reports_uncertainty_with_primary_error`](../../crates/festerm-ssh/src/sftp.rs) — Uncertain open replies preserve uncertainty instead of claiming success.
- [`collision_decisions_replace_skip_keep_both_and_apply_to_all_are_batch_scoped`](../../crates/festerm-ssh/src/sftp_transfer.rs) — Collision decisions stay within one transfer batch.

Caveats:
- Remote names and listings are untrusted; validation occurs before any write.
- Uncertain output is preserved without claiming ownership or deletion authority.
- The queue reserves one replacement-review admission at a time.

## app remote sftp

Use for: A GUI tab reads remote files or reopens a remote pane after trust resolves.

- [`connect_remote_session`](../../app/festerm/src/sftp_file_manager.rs) — Bridges profile auth and host-key resolution into GUI SFTP.
- [`RemoteFileCapability`](../../app/festerm/src/remote_files.rs) — Binds a live remote read to a verified transport and endpoint identity.

Evidence:
- [`live_remote_file_read_returns_exact_bytes_and_honest_bounds`](../../crates/festerm-ssh/tests/live_remote_files.rs) — Remote reads surface exact bytes plus honest max-length boundaries.
- [`controlled_openssh_interactive_password_interoperability`](../../crates/festerm-ssh/tests/openssh_interop.rs) — The app path resolves host trust before prompting for credentials.

Caveats:
- Remote reads are bound to a verified fingerprint and transport generation to avoid stale reads.
- Terminal and GUI SFTP lifecycles stay separate even when they share a profile.
- A host-key prompt is resume-oriented; dropping the completion cancels the connect attempt.
