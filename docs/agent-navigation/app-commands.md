<!-- agent-navigation: {"domain": "app-commands", "generator": "2", "model": "mai-code-1.1-flash", "sources": "0319df9625cf198d3631eb25e013ace96cbbd192c15732451a89ed922650f374"} -->
# Application commands, tabs, and input routing

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns the app command pipeline, tab lifecycle rules, keyboard gating, and editor command parsing that route actions through app state rather than widgets.

Canonical docs: [docs/application-command-model.md](../../docs/application-command-model.md), [docs/gui-action-graph.md](../../docs/gui-action-graph.md), [docs/keyboard-shortcuts.md](../../docs/keyboard-shortcuts.md)

## App command route

Use for: Which app intent is the canonical mutation path for widgets and shortcuts?

- [`AppCommand`](../../app/festerm/src/tabs.rs) — Canonical product action emitted by widgets, launcher, and shortcuts.
- [`dispatch`](../../app/festerm/src/tabs.rs) — Single state mutation handoff for commands into tabs and sessions.
- [`AppState`](../../app/festerm/src/tabs.rs) — Window-owned tab stack and active selection for command results.

Evidence:
- [`closing_a_tab_returns_to_the_one_it_was_opened_from`](../../app/festerm/src/tabs.rs) — Close path prefers opener history over neighbor fallback.
- [`without_a_history_a_close_falls_back_to_the_tab_on_the_left`](../../app/festerm/src/tabs.rs) — Fallback chooses the left neighbor when history is empty.

Caveats:
- Widgets do not own tab policy.
- dispatch is the single mutation path.
- Launcher and Settings are singleton tabs rather than close targets.

## Tab close fallback

Use for: When a tab closes, which tab should become active without violating opener history or singleton rules?

- [`AppState`](../../app/festerm/src/tabs.rs) — Tracks activation history and active tab selection across the window.
- [`close`](../../app/festerm/src/tabs.rs) — Removes the tab, resolves the next target, and reopens launcher if empty.

Evidence:
- [`a_singleton_tab_is_never_where_a_close_returns_to`](../../app/festerm/src/tabs.rs) — Singleton surfaces are excluded from close fallback.
- [`closing_the_leftmost_tab_without_a_history_falls_back_to_the_rightmost`](../../app/festerm/src/tabs.rs) — Wrap-around fallback keeps a non-empty window valid.

Caveats:
- Only remembered content tabs enter activation_history.
- The closed tab is removed before fallback selection.
- Root state reopens the launcher instead of leaving the window empty.

## Input gating

Use for: Before terminal or app shortcuts run, which overlay and key scope should block them?

- [`ShortcutContext`](../../app/festerm/src/keyboard.rs) — Scope gate for terminal, markdown, document, and global actions.
- [`blocks_terminal_input`](../../app/festerm/src/overlay_state.rs) — Single blocker for confirmation and notice overlays intercepting input.

Evidence:
- [`keyboard_cancellation_and_consumption_share_contextual_eligibility`](../../app/festerm/src/keyboard.rs) — Scope gating and capture stay aligned for keyboard cancellation.
- [`blocks_terminal_input_ignores_password_store_and_transient_notice`](../../app/festerm/src/overlay_state.rs) — Passive notices do not block terminal input.

Caveats:
- Exact modifier and key matching is enforced.
- Unbound actions fall through and never invent terminal bytes.
- Password-store lookups and transient notices are not blocking.

## Editor commands

Use for: How should a typed Vim-style editor command resolve to a safe action?

- [`ViCommand`](../../app/festerm/src/vi_command.rs) — Typed Ex command mapped to safe save, close, refresh, and substitution actions.
- [`parse`](../../app/festerm/src/vi_command.rs) — Parses one command line into a supported action or refusal.

Evidence:
- [`write_without_a_destination_is_the_ordinary_save`](../../app/festerm/src/vi_command.rs) — Plain save resolves through the ordinary save path.
- [`the_wider_ex_environment_is_refused_by_name`](../../app/festerm/src/vi_command.rs) — Unsupported Vim config commands are rejected before they run.

Caveats:
- Unsupported commands are refused with no side effects.
- Substitution parsing reuses the same Find bar engine.
- Normal-mode ZZ and ZQ resolve to save-and-close and quit-discarding exactly.
