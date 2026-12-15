<!-- agent-navigation: {"domain": "terminal-ui", "generator": "2", "model": "mai-code-1.1-flash", "sources": "63ab58a86b2c1203f29a0cbbd9bb4166d77bf4fa633c02d81279e52eef388623"} -->
# Terminal presentation and rendering

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

The terminal UI owns application-owned input routing, viewport-cached rendering, and native or software repaint selection without terminal session I/O.

Canonical docs: [docs/ui-test-plan.md](../../docs/ui-test-plan.md), [docs/gui-design.md](../../docs/gui-design.md)

## Input routing

Use for: When keys, paste, focus, or mouse events must reach the terminal core without session I/O.

- [`EncodedInputSink`](../../crates/festerm-ui-egui/src/input.rs) — Application-owned sink for encoded bytes and route diagnostics.
- [`route_input`](../../crates/festerm-ui-egui/src/input.rs) — Mode-aware event routing from UI into the core and sink.

Evidence:
- [`warmed_character_routing_does_not_allocate_in_core_or_view`](../../crates/festerm-ui-egui/tests/routed_input_allocations.rs) — Hot-path routing emits bytes without core or view reallocations.

Caveats:
- UI never performs PTY or session I/O.
- Resize stays app-owned unless the backend explicitly owns terminal sizing.
- Selection and focus decisions stay local unless the core accepts the event.

## Render cache

Use for: When terminal output changes or viewport geometry shifts and visible rows must repaint without stale artifacts.

- [`TerminalRenderCache`](../../crates/festerm-ui-egui/src/cache.rs) — Caches visible row snapshots and invalidates stale rows on redraw.
- [`TerminalView`](../../crates/festerm-ui-egui/src/view.rs) — Owns viewport state and requests full redraws for stale geometry.

Evidence:
- [`full_redraw_rebuilds_unchanged_rows_and_preserves_terminal_and_view_state`](../../crates/festerm-ui-egui/src/view.rs) — Full redraw rebuilds stale rows without mutating terminal or view state.

Caveats:
- A full refresh is required on dimension changes and viewport reflow.
- Row correctness depends on matching the live row and screen generation.
- A stale revision or skipped dirty row can leave artifacts after resize or clear.

## Native painting

Use for: When the app selects the Windows Direct2D path instead of ordinary egui painting for terminal frames.

- [`install_from_environment`](../../app/festerm/src/direct2d.rs) — Gates native Direct2D only for eligible Windows Dx12 frame formats.
- [`CompositionSelection`](../../app/festerm/src/direct2d.rs) — Chooses native composition, host-copy, and retained-frame capabilities.

Evidence:
- [`integrated_direct2d_matches_terminal_pixels_and_translucent_fallback`](../../app/festerm/src/direct2d.rs) — Native output matches ordinary renderer pixels and fallback behavior.

Caveats:
- Unsupported frames and device failures must fall back to ordinary egui painting.
- Native Direct2D is gated by Windows x64 Dx12 and eligible framebuffer formats.
- Surface updates stay transparent to terminal state and app-owned input flow.

## Software fallback

Use for: When panel and viewport backgrounds need a software paint path without native composition.

- [`RootPanelBackground`](../../app/festerm/src/software_background.rs) — Rewrites eligible root background fills into a cheaper software paint path.
- [`opaque_window_frame`](../../app/festerm/src/software_background.rs) — Recognizes eligible large opaque window-frame fills for optimization.

Evidence:
- [`root_panel_conversion_leaves_small_cells_ordinary_and_bounds_callbacks`](../../app/festerm/src/software_background.rs) — Only eligible large opaque fills are converted and callback bounds stay correct.

Caveats:
- A frame only uses the optimized path when callback and format checks pass.
- Software painting stays transparent to terminal state and app ownership.
- Opaque replacements must not disturb local focus, selection, or input routing.

## Resize cursor

Use for: When window-edge cursor feedback and resize gestures must respect native decoration and click ownership.

- [`handle_resize_border`](../../crates/festerm-ui-egui/src/chrome.rs) — Starts native or undecorated resize drags on owned edge regions.
- [`set_resize_border_cursor`](../../crates/festerm-ui-egui/src/chrome.rs) — Applies hover feedback without stealing click ownership from controls.

Evidence:
- [`window_resize_cursor_preserves_overlapping_real_close_control_ownership`](../../crates/festerm-ui-egui/src/chrome.rs) — Real controls keep cursor and click ownership while resize feedback remains correct.

Caveats:
- Headless output does not qualify actual OS cursor rectangles.
- Native dragging and DPI are still owned by the platform window manager.
- Hover feedback must never steal cursor ownership from a real control click.
