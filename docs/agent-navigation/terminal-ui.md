<!-- agent-navigation: {"domain": "terminal-ui", "generator": "2", "model": "mai-code-2-flash", "sources": "c362da9ddf6090ae374ef5c11b415692ad9b3922cbd67c7c1a031e89dc50778d"} -->
# Terminal presentation and rendering

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

The terminal UI owns viewport rendering and input presentation while app code selects native, software, or ordinary egui paint paths.

Canonical docs: [docs/ui-test-plan.md](../../docs/ui-test-plan.md), [docs/gui-design.md](../../docs/gui-design.md)

## Input routing

Use for: Keys, paste, focus, mouse reports, or resize notifications must reach terminal code without session I/O.

- [`EncodedInputSink`](../../crates/festerm-ui-egui/src/input.rs) — Application-owned sink for encoded bytes and content-free routing diagnostics.
- [`route_input`](../../crates/festerm-ui-egui/src/input.rs) — Mode-aware encoder draining bytes into the sink without PTY or session access.
- [`TerminalView`](../../crates/festerm-ui-egui/src/view.rs) — Viewport and event adapter owning focus, selection, paste, and mouse policy.

Evidence:
- [`warmed_character_routing_does_not_allocate_in_core_or_view`](../../crates/festerm-ui-egui/tests/routed_input_allocations.rs) — Warmed routing emits bytes without allocating in core or view.

Caveats:
- UI never performs PTY or session I/O.
- Selection and focus decisions remain local unless the core owns or accepts the event.
- Resize forwarding is application-owned and backend-owned resize must be explicitly signaled.

## Grid render flow

Use for: Terminal snapshots change or viewport geometry shifts and visible cells must be rebuilt or repainted.

- [`TerminalView`](../../crates/festerm-ui-egui/src/view.rs) — Owns viewport state and requests redraws for stale geometry or explicit refresh.
- [`TerminalRenderCache`](../../crates/festerm-ui-egui/src/cache.rs) — Caches visible rendered rows and revises changed or fully refreshed rows.
- [`ResizeTracker`](../../crates/festerm-ui-egui/src/cache.rs) — Debounces terminal size requests and applies accepted terminal resize outcomes.
- [`paint_grid`](../../crates/festerm-ui-egui/src/renderer.rs) — Paints cached cells, glyph runs, colors, selection, and cursor presentation.

Evidence:
- [`full_redraw_rebuilds_unchanged_rows_and_preserves_terminal_and_view_state`](../../crates/festerm-ui-egui/src/view.rs) — Full redraw rebuilds rows without mutating terminal or view state.
- [`all_dirty_changed_grid_invalidates_all_revisions`](../../crates/festerm-ui-egui/src/cache.rs) — Changed-grid invalidation covers row revision correctness.
- [`rendered_terminal_frames_match_reviewed_snapshots`](../../crates/festerm-ui-egui/src/renderer.rs) — Production renderer pixels are checked against reviewed snapshots.

Caveats:
- Dimension or viewport-offset changes require full refresh.
- Row validity depends on matching live row and screen generation.
- Skipped dirty rows or stale revisions can leave stale or mispositioned content.

## Native Direct2D painting

Use for: The app may replace ordinary egui composition for eligible terminal frames on Windows.

- [`install_from_environment`](../../app/festerm/src/direct2d.rs) — Installs the native painter when adapter and frame conditions pass.
- [`CompositionSelection`](../../app/festerm/src/direct2d.rs) — Selects native, host-copy, and retained-frame composition capabilities.
- [`eligible`](../../app/festerm/src/direct2d.rs) — Rejects unsupported device, backend, and framebuffer format combinations.

Evidence:
- [`integrated_direct2d_matches_terminal_pixels_and_translucent_fallback`](../../app/festerm/src/direct2d.rs) — Native output matches terminal pixels and transparent fallback behavior.

Caveats:
- Native eligibility requires Windows x64 plus the implementation's CPU, Dx12, and Bgra/Rgba format checks.
- Unsupported frames or initialization failure must retain ordinary egui-wgpu composition.
- Document retention and host copy must remain transparent to terminal state and input routing.

## Software background fallback

Use for: Large opaque panel frames need a cheaper GPU-backed software paint path.

- [`RootPanelBackground`](../../app/festerm/src/software_background.rs) — Plugin that replaces eligible root background fills in the egui paint list.
- [`opaque_window_frame`](../../app/festerm/src/software_background.rs) — Recognizes window-frame shapes eligible for frame replacement.
- [`PanelRenderer`](../../app/festerm/src/software_background.rs) — Owns software GPU rendering and panel shape conversion.

Evidence:
- [`root_panel_conversion_leaves_small_cells_ordinary_and_bounds_callbacks`](../../app/festerm/src/software_background.rs) — Small cells stay ordinary and callback bounds remain correct.

Caveats:
- Conversion is limited by paint support, viewport, callback, size, and format checks.
- Replacement paint must not alter selection, focus, or input ownership.
- Opaque substitutions must preserve the original clipped area and fallback behavior.

## Resize cursor ownership

Use for: Window-edge hover or resize gestures interact with native decoration and real controls.

- [`resize_border_regions`](../../crates/festerm-ui-egui/src/chrome.rs) — Defines edge hit zones mapping to OS resize directions.
- [`handle_resize_border`](../../crates/festerm-ui-egui/src/chrome.rs) — Starts native or undecorated resize drags in owned border regions.
- [`set_resize_border_cursor`](../../crates/festerm-ui-egui/src/chrome.rs) — Applies cursor feedback after layout without taking control ownership.

Evidence:
- [`window_resize_cursor_preserves_overlapping_real_close_control_ownership`](../../crates/festerm-ui-egui/src/chrome.rs) — Real controls retain cursor and click ownership over resize feedback.

Caveats:
- Hover feedback must yield to overlapping controls.
