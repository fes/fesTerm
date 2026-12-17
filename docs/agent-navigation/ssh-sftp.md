<!-- agent-navigation: {"domain": "ssh-sftp", "generator": "2", "model": "mai-code-1.1-flash", "sources": "10a66c8dcf5cfed4704f8e84aecbab6b62f6821712c1b337742d5dc438648ac1"} -->
# SSH transport, trust, and SFTP

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns authenticated SSH transport setup, host-key trust gates, queued SFTP transfers, and verified remote-file capability binding across the GUI and terminal paths.

Canonical docs: [docs/sftp-ui-design.md](../../docs/sftp-ui-design.md)

## host trust gate

Use for: Before a shell or SFTP session can proceed, verify the canonical host and decide whether to trust a displayed key.

- [`HostIdentity`](../../crates/festerm-ssh/src/lib.rs) — Canonical SSH host and port identity used for trust lookups and persisted keys.
- [`SshSession`](../../crates/festerm-ssh/src/lib.rs) — Owns worker lifetime, auth flow, and host-key gate across reconnects.

Evidence:
- [`controlled_openssh_interactive_password_interoperability`](../../crates/festerm-ssh/tests/openssh_interop.rs) — Shows host-key prompt arrives before password handling in the OpenSSH path.

Caveats:
- Trust is keyed by canonical host and port, so mismatches are easy to miss.
- Pending host prompts pause the worker without dropping the TCP connection.
- A rejected host key blocks the current path instead of silently recovering.

## gui sftp connect

Use for: The GUI opens one raw SFTP session while keeping a dedicated runtime alive through trust prompts.

- [`connect_gui_sftp_session`](../../crates/festerm-ssh/src/lib.rs) — Creates a dedicated connect thread and waits for trust before exposing a session.
- [`GuiSftpSessionConnectOutcome`](../../crates/festerm-ssh/src/lib.rs) — Initial state of a GUI SFTP connect attempt, with optional trust pause.

Evidence:
- [`gui_sftp_reviewed_link_metadata_and_remove_preserve_its_target`](../../crates/festerm-ssh/tests/live_remote_files.rs) — Shows GUI SFTP can be accepted, inspected, and reused after trust resolution.

Caveats:
- The connect path keeps a dedicated runtime so russh dispatch survives the handshake.
- Dropping the completion cancels the connect attempt and tears down the thread.
- GUI SFTP rejects interactive auth and requires explicit credentials.

## transfer queue

Use for: A GUI transfer batch needs deterministic queueing, collision handling, and publication certainty.

- [`SftpTransferRequest`](../../crates/festerm-ssh/src/sftp_transfer.rs) — Validates local and remote path pairs before admitting work into the queue.
- [`SftpTransferManager`](../../crates/festerm-ssh/src/sftp_transfer.rs) — Owns queue admission, collision review, batch ordering, and event publication.

Evidence:
- [`collision_decisions_replace_skip_keep_both_and_apply_to_all_are_batch_scoped`](../../crates/festerm-ssh/src/sftp_transfer.rs) — Proves collision decisions stay within one transfer batch.

Caveats:
- Remote names and listings are untrusted; validation occurs before any write.
- Uncertain output is preserved without claiming delete authority or successful publication.
- The queue reserves one replacement-review admission at a time.

## remote file reads

Use for: A GUI tab reads remote contents or reopens a remote pane only after trust is resolved.

- [`connect_remote_session`](../../app/festerm/src/sftp_file_manager.rs) — Bridges profile auth and host-key resolution into the GUI SFTP path.
- [`RemoteFileCapability`](../../app/festerm/src/remote_files.rs) — Binds a live remote read to a verified transport and endpoint identity.

Evidence:
- [`live_remote_file_read_returns_exact_bytes_and_honest_bounds`](../../crates/festerm-ssh/tests/live_remote_files.rs) — Shows remote reads return exact bytes and honest max-length bounds.

Caveats:
- Remote reads are bound to a verified fingerprint and transport generation to avoid stale reads.
- Terminal and GUI SFTP lifecycles stay separate even when they share a profile.
- A host-key prompt is resume-oriented; dropping the completion cancels the connect attempt.
