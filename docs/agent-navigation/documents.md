<!-- agent-navigation: {"domain": "documents", "generator": "2", "model": "mai-code-1.1-flash", "sources": "7386e4797352530643bc780f31b5741f922b2b7157e3998f7b40415887605048"} -->
# Documents, editor, and Markdown

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns startup activation, shared text state, editor and Markdown viewer routing, and save-as destination checks for local files.

Canonical docs: [docs/text-editor-design.md](../../docs/text-editor-design.md), [docs/markdown-viewer-design.md](../../docs/markdown-viewer-design.md)

## Startup activation

Use for: A new process is launched with --open or needs to forward file-open requests to a live app

- [`prepare_startup`](../../app/festerm/src/document_activation.rs) — chooses primary or forwarded activation mode for a launch
- [`ActivationQueue`](../../app/festerm/src/document_activation.rs) — buffers startup paths and wakes the app when a batch is ready
- [`DocumentActivationServer`](../../app/festerm/src/document_activation.rs) — owns the socket and cross-process queue for file-open requests

Evidence:
- [`parses_open_and_dash_prefixed_paths_without_utf8_loss`](../../app/festerm/src/document_activation.rs) — CLI parsing accepts document paths without byte loss
- [`bounded_queue_reports_full_without_dropping`](../../app/festerm/src/document_activation.rs) — queue capacity is enforced and full batches are reported truthfully

Caveats:
- activation batches must not reorder or silently drop paths
- single-owner endpoints and safe mode must not share normal-mode state

## Shared document state

Use for: The same file is opened across tabs, splits, or reloads

- [`DocumentRegistry`](../../app/festerm/src/documents.rs) — deduplicates open documents by origin and tracks save and reload state
- [`TextDocument`](../../crates/festerm-document/src/text.rs) — shared mutable buffer, dirty points, undo history, and encoding rules

Evidence:
- [`opening_one_path_twice_shares_a_single_buffer`](../../app/festerm/src/documents.rs) — same path reuses one registry entry and view count
- [`opening_a_symlink_alias_reuses_the_loaded_source_authority`](../../app/festerm/src/documents.rs) — equivalent aliases stay bound to one source identity

Caveats:
- alias identity must stay stable across reloads
- dirty/saved points and revision counters must remain coherent under undo

## Editor routing

Use for: A user opens, saves, refreshes, previews, or splits a text document

- [`AppCommand`](../../app/festerm/src/tabs.rs) — app-level actions fan out to open, save, refresh, and preview flows
- [`TextEditorTab`](../../app/festerm/src/text_editor.rs) — view-local caret, scroll, options, and search state bound to a shared document

Evidence:
- [`a_markdown_file_opens_in_preview_and_a_plain_one_opens_in_edit`](../../app/festerm/src/text_editor.rs) — Markdown opens in preview mode while plain text stays in edit mode

Caveats:
- UI actions must not mutate shared document state directly
- closing a view must not close the shared document until the last view is gone

## Markdown preview

Use for: A file is opened as Markdown or a remote snapshot is loaded

- [`MarkdownLoader`](../../crates/festerm-markdown/src/lib.rs) — validates byte limits and parses an immutable Markdown snapshot
- [`MarkdownViewerTab`](../../app/festerm/src/markdown_viewer.rs) — keeps source identity, mode, stale checks, and preview state per tab
- [`open_remote`](../../app/festerm/src/markdown_viewer.rs) — verifies remote bytes and loads them without writing a temp file

Evidence:
- [`open_remote_parses_in_memory_bytes_without_touching_disk`](../../app/festerm/src/markdown_viewer.rs) — remote Markdown loads from verified bytes without a temp file
- [`matches_remote_source_requires_full_remote_identity`](../../app/festerm/src/markdown_viewer.rs) — stale remote snapshots are rejected on owner, hash, path, or generation change

Caveats:
- source identity and stale checks must not silently retarget a different remote origin
- resource approvals are per document and must not inherit across reloads

## Save as flow

Use for: A user chooses a new filename or directory before writing a document

- [`SaveAsPicker`](../../app/festerm/src/save_as.rs) — local-filesystem destination picker that loads folders and validates names
- [`SaveAsOutcome`](../../app/festerm/src/save_as.rs) — machine-readable frame result: save, cancel, or wait

Evidence:
- [`save_as_typing_a_new_name_and_pressing_save_reports_the_joined_path`](../../app/festerm/src/save_as.rs) — the chosen folder and typed filename are joined and reported
- [`save_as_matching_an_existing_file_states_the_overwrite_and_still_saves`](../../app/festerm/src/save_as.rs) — existing-file conflicts are surfaced without blocking a valid save

Caveats:
- save must not silently replace a directory or invalid path
- destination identity must be revalidated before the write commits
