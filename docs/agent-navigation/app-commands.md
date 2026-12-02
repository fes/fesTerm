<!-- agent-navigation: {"domain": "app-commands", "generator": "2", "model": "mai-code-1.1-flash", "sources": "9410613e0705934dbbd84819caab0f8822ab36a47e003f4de19e07c25b9d2024"} -->
# Application commands, tabs, and input routing

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Application command routing, tab lifecycle, and keyboard/editor gating for fesTerm terminal and document surfaces.

Canonical docs: [docs/application-command-model.md](../../docs/application-command-model.md), [docs/gui-action-graph.md](../../docs/gui-action-graph.md), [docs/keyboard-shortcuts.md](../../docs/keyboard-shortcuts.md)

## Command route

Use for: Which app intent is the canonical mutation path for widgets, menus, and shortcuts?

- [`AppCommand`](../../app/festerm/src/tabs.rs) — canonical app intent emitted by menus, chips, and shortcuts
- [`dispatch`](../../app/festerm/src/tabs.rs) — single mutation handoff from commands into tab and session state

Evidence:
- [`closing_a_tab_returns_to_the_one_it_was_opened_from`](../../app/festerm/src/tabs.rs) — close path prefers opener history over neighbor fallback
- [`without_a_history_a_close_falls_back_to_the_tab_on_the_left`](../../app/festerm/src/tabs.rs) — fallback picks the left neighbor when activations are empty

Caveats:
- Widgets do not own tab policy.
- dispatch is the single mutation path.
- Launcher and Settings singleton tabs never become close targets.

## Close fallback

Use for: When a tab closes, which tab should become active without violating opener history or singleton rules?

- [`AppState`](../../app/festerm/src/tabs.rs) — window-owned tab stack, active tab, and activation history
- [`close`](../../app/festerm/src/tabs.rs) — removes the tab, resolves the next active target, and reopens launcher if empty

Evidence:
- [`a_singleton_tab_is_never_where_a_close_returns_to`](../../app/festerm/src/tabs.rs) — singleton surfaces are excluded from close fallback
- [`closing_the_leftmost_tab_without_a_history_falls_back_to_the_rightmost`](../../app/festerm/src/tabs.rs) — wrap-around fallback keeps a non-empty window valid

Caveats:
- Only remembered content tabs enter activation_history.
- The closed tab is removed before fallback selection.
- Root state reopens the launcher instead of going empty.

## Input gating

Use for: Before terminal or app shortcuts run, which overlay and key scope should block them?

- [`ShortcutContext`](../../app/festerm/src/keyboard.rs) — scope gate for terminal, markdown, document, and global actions
- [`OverlayState`](../../app/festerm/src/overlay_state.rs) — single blocker for confirmation and notice overlays that intercept input

Evidence:
- [`keyboard_cancellation_and_consumption_share_contextual_eligibility`](../../app/festerm/src/keyboard.rs) — scope gating and capture stay aligned for keyboard cancellation
- [`blocks_terminal_input_ignores_password_store_and_transient_notice`](../../app/festerm/src/overlay_state.rs) — passive notices do not block terminal input

Caveats:
- Exact modifier and key matching is enforced.
- Unbound actions fall through and never invent terminal bytes.
- Password-store lookups and transient notices are not blocking.

## Editor commands

Use for: How should a typed Vim-style editor command resolve to a safe action?

- [`ViCommand`](../../app/festerm/src/vi_command.rs) — typed Ex command mapped to safe save, close, refresh, and substitution actions
- [`parse`](../../app/festerm/src/vi_command.rs) — parses one command line into a supported action or refusal

Evidence:
- [`write_without_a_destination_is_the_ordinary_save`](../../app/festerm/src/vi_command.rs) — plain save resolves through ordinary save logic
- [`the_wider_ex_environment_is_refused_by_name`](../../app/festerm/src/vi_command.rs) — unsupported Vim config commands are rejected before they can run

Caveats:
- Unsupported commands are refused with no side effects.
- Substitution parsing reuses the shared Find bar engine.
- Normal-mode ZZ and ZQ resolve to save-and-close and quit-discarding exactly.
