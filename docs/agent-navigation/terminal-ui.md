<!-- agent-navigation: {"domain": "terminal-ui", "generator": "2", "model": "mai-code-1.1-flash", "sources": "9ee59a0a4fb06934b640dfa50b6373503a22858df7efa1c289cbc89cd5779ffe"} -->
# Terminal presentation and rendering

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Terminal presentation owns viewport state, app-owned input flow, and native or software redraw paths without session I/O.

Canonical docs: [docs/ui-test-plan.md](../../docs/ui-test-plan.md), [docs/gui-design.md](../../docs/gui-design.md)

## Input routing

Use for: When key, paste, focus, or mouse events must reach the terminal core without UI session I/O.

- [`EncodedInputSink`](../../crates/festerm-ui-egui/src/input.rs) — App-owned sink for encoded terminal bytes; UI never opens PTYs or session transports.
- [`route_input`](../../crates/festerm-ui-egui/src/input.rs) — Mode-aware routing that drains encoded bytes into the app sink without backend I/O.

Evidence:
- [`warmed_character_routing_does_not_allocate_in_core_or_view`](../../crates/festerm-ui-egui/tests/routed_input_allocations.rs) — Hot-path input routing emits bytes to the sink without core or view reallocations.

Caveats:
- UI never performs session I/O; bytes must only reach the app sink.
- Resize stays app-owned unless the backend explicitly owns terminal sizing.
- Selection and focus decisions stay local unless the core accepts the event.

## Render cache

Use for: When terminal output changes or viewport geometry shifts and visible rows must repaint without stale artifacts.

- [`TerminalRenderCache`](../../crates/festerm-ui-egui/src/cache.rs) — Caches visible row snapshots and invalidates stale rows on resize or redraw.
- [`TerminalView`](../../crates/festerm-ui-egui/src/view.rs) — Viewport state, repaint policy, and selection and scroll ownership for terminal content.

Evidence:
- [`full_redraw_rebuilds_unchanged_rows_and_preserves_terminal_and_view_state`](../../crates/festerm-ui-egui/src/view.rs) — Full redraws rebuild stale rows without altering terminal or view state.

Caveats:
- A full refresh is required on dimension changes and viewport reflow.
- Row correctness depends on matching the live row and screen generation.
- A stale revision or skipped dirty row can leave artifacts after resize or clear.

## Native painting

Use for: When the app chooses the Windows Direct2D path instead of ordinary egui painting for terminal frames.

- [`install_from_environment`](../../app/festerm/src/direct2d.rs) — Chooses the native Direct2D path only for eligible adapters and frame formats.
- [`Renderer`](../../crates/festerm-windows-direct2d/src/renderer.rs) — Native Windows painter used when the framebuffer qualifies for Direct2D.

Evidence:
- [`integrated_direct2d_matches_terminal_pixels_and_translucent_fallback`](../../app/festerm/src/direct2d.rs) — Native output matches ordinary renderer pixels and fallback behavior.

Caveats:
- Unsupported frames and device failures must fall back to ordinary egui painting.
- Native Direct2D is gated by Windows x64 Dx12 and eligible framebuffer formats.
- Surface updates stay transparent to terminal state and app-owned input flow.

## Software fallback

Use for: When panel and viewport backgrounds need a software paint path without native composition.

- [`RootPanelBackground`](../../app/festerm/src/software_background.rs) — Rewrites eligible root background fills into a cheaper software paint path at pass end.

Evidence:
- [`root_panel_conversion_leaves_small_cells_ordinary_and_bounds_callbacks`](../../app/festerm/src/software_background.rs) — Only eligible large opaque fills are converted and callback bounds remain correct.

Caveats:
- A frame only uses the optimized software path when callback and format checks pass.
- Software painting must stay transparent to terminal state and app ownership.
- Opaque replacements must not disturb local focus, selection, or input routing.

## Resize cursors

Use for: When window-edge cursor feedback and resize gestures must respect native decoration and click ownership.

- [`handle_resize_border`](../../crates/festerm-ui-egui/src/chrome.rs) — Starts native or undecorated resize drags only on owned edge regions.
- [`set_resize_border_cursor`](../../crates/festerm-ui-egui/src/chrome.rs) — Applies hover feedback without stealing cursor ownership from real controls.

Evidence:
- [`window_resize_cursor_preserves_overlapping_real_close_control_ownership`](../../crates/festerm-ui-egui/src/chrome.rs) — A real control keeps its cursor and click ownership while resize feedback remains correct.

Caveats:
- Headless output does not qualify actual OS cursor rectangles.
- Native dragging and DPI are still owned by the platform window manager.
- Hover feedback must never steal cursor ownership from a real control click.
