<!-- agent-navigation: {"domain": "documents", "generator": "2", "model": "mai-code-1.1-flash", "sources": "d1429bb95a9f2708a0f355b430b781277917cb70671c343cbcab80addaf832d6"} -->
# Documents, editor, and Markdown

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns startup activation, shared document state, editor/Markdown UI routing, and local save-as destination checks.

Canonical docs: [docs/text-editor-design.md](../../docs/text-editor-design.md), [docs/markdown-viewer-design.md](../../docs/markdown-viewer-design.md)

## Startup activation

Use for: A new process starts with --open or needs to forward file-open requests to a live app

- [`prepare_startup`](../../app/festerm/src/document_activation.rs) — selects primary or forwarded file-open mode for a launch

Evidence:
- [`parses_open_and_dash_prefixed_paths_without_utf8_loss`](../../app/festerm/src/document_activation.rs) — CLI parsing keeps --open paths byte-safe

Caveats:
- activation batches must not reorder or silently drop paths
- safe mode must not share normal-mode activation state

## Shared document state

Use for: The same file is opened across tabs, splits, or reloads

- [`DocumentRegistry`](../../app/festerm/src/documents.rs) — deduplicates open documents by origin and keeps one buffer across views

Evidence:
- [`opening_one_path_twice_shares_a_single_buffer`](../../app/festerm/src/documents.rs) — same path reuses one shared buffer and view count

Caveats:
- alias identity must stay stable across reloads
- dirty and save points must remain coherent under undo

## Editor routing

Use for: A user opens, saves, refreshes, previews, or splits a text document

- [`AppCommand`](../../app/festerm/src/tabs.rs) — app-level actions fan out to open, save, refresh, and preview flows

Caveats:
- UI actions must not mutate shared document state directly
- closing a view must not drop the shared object until the last view exits

## Markdown preview

Use for: A file is opened as Markdown or a remote snapshot is loaded

- [`MarkdownViewerTab`](../../app/festerm/src/markdown_viewer.rs) — holds source identity, stale checks, and preview state per tab

Evidence:
- [`open_remote_parses_in_memory_bytes_without_touching_disk`](../../app/festerm/src/markdown_viewer.rs) — remote Markdown loads from verified bytes without a temp file

Caveats:
- source identity and stale checks must not retarget a different remote origin
- resource approvals are per document and cannot be inherited across reloads

## Save as flow

Use for: A user chooses a new filename or directory before writing a document

- [`SaveAsPicker`](../../app/festerm/src/save_as.rs) — local filesystem destination picker that joins folder and typed filename

Evidence:
- [`save_as_typing_a_new_name_and_pressing_save_reports_the_joined_path`](../../app/festerm/src/save_as.rs) — chosen folder and file name are reported as one destination

Caveats:
- save must not silently replace a directory or invalid path
- destination identity must be revalidated before the write commits
