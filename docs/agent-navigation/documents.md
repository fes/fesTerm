<!-- agent-navigation: {"domain": "documents", "generator": "2", "model": "mai-code-1.1-flash", "sources": "feaf6e0969f4bb04bb5df35eca432a52d96bbcaba5a702ca2722c380112781ec"} -->
# Documents, editor, and Markdown

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns startup activation, shared document state, editor and Markdown routing, and local save-as checks for open documents.

Canonical docs: [docs/text-editor-design.md](../../docs/text-editor-design.md), [docs/markdown-viewer-design.md](../../docs/markdown-viewer-design.md)

## Startup activation

Use for: A new process starts with --open or forwards file-open requests to a live app.

- [`prepare_startup`](../../app/festerm/src/document_activation.rs) — primary startup handoff for CLI open requests and primary/forwarded mode selection

Evidence:
- [`parses_open_and_dash_prefixed_paths_without_utf8_loss`](../../app/festerm/src/document_activation.rs) — proves --open and -- path batches keep byte-safe CLI parsing

Caveats:
- activation batches must not reorder or silently drop paths
- safe mode must not share normal-mode activation state
- forwarding must not reassign ownership after a live app has already claimed the queue

## Shared document state

Use for: A file is opened across tabs, splits, or reloads and must stay one buffer.

- [`DocumentRegistry`](../../app/festerm/src/documents.rs) — deduplicates open documents by origin and keeps one buffer, undo history, and save state

Evidence:
- [`opening_one_path_twice_shares_a_single_buffer`](../../app/festerm/src/documents.rs) — proves a second open of the same path reuses the same shared object

Caveats:
- alias identity must stay stable across reloads and source refreshes
- dirty and save points must remain coherent under undo and reload races
- view close order must not drop the last shared reference before the final save state is settled

## Editor routing

Use for: A user opens, saves, refreshes, previews, or splits a text document.

- [`AppCommand`](../../app/festerm/src/tabs.rs) — top-level actions fan out to open, save, refresh, preview, and split flows
- [`TextEditorTab`](../../app/festerm/src/text_editor.rs) — per-view text editor state, mode, caret, and command dispatch for one shared document

Caveats:
- UI actions must not mutate shared document state directly
- closing a view must not drop the shared object until the last view exits
- mode changes such as Preview/Edit must not rewrite the underlying document identity

## Markdown preview

Use for: A file is opened as Markdown or a remote snapshot is loaded for reading.

- [`MarkdownViewerTab`](../../app/festerm/src/markdown_viewer.rs) — holds source identity, stale checks, preview state, and approval state per tab

Evidence:
- [`open_remote_parses_in_memory_bytes_without_touching_disk`](../../app/festerm/src/markdown_viewer.rs) — proves verified remote Markdown is loaded from bytes without a temporary file

Caveats:
- source identity and stale checks must not retarget a different remote origin
- resource approvals are per document and cannot be inherited across reloads
- a stale snapshot or load error must not masquerade as a valid document state

## Save as flow

Use for: A user chooses a new filename or directory before writing a document.

- [`SaveAsPicker`](../../app/festerm/src/save_as.rs) — local file-system destination picker that joins a browsed folder and typed filename

Evidence:
- [`save_as_typing_a_new_name_and_pressing_save_reports_the_joined_path`](../../app/festerm/src/save_as.rs) — proves the chosen folder and typed file name become one destination

Caveats:
- save must not silently replace a directory or invalid path
- destination identity must be revalidated before the write commits
- the typed name must not accept path separators or a blank target
