<!-- agent-navigation: {"domain": "app-commands", "generator": "2", "model": "mai-code-1.1-flash", "sources": "0e88af7c1404e69042972eefa2b7e35e98d8f05aee738574d506c44c6d2c02b8"} -->
# Application commands, tabs, and input routing

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns the app-level action protocol, tab lifecycle policy, and keyboard/overlay gates that turn gestures into terminal-safe state changes.

Canonical docs: [docs/application-command-model.md](../../docs/application-command-model.md), [docs/gui-action-graph.md](../../docs/gui-action-graph.md), [docs/keyboard-shortcuts.md](../../docs/keyboard-shortcuts.md)

## Command route

Use for: A widget or launcher needs a gesture turned into a state-changing app intent.

- [`AppCommand`](../../app/festerm/src/tabs.rs) — product action enum every invocation surface dispatches
- [`AppState`](../../app/festerm/src/tabs.rs) — window state that owns the tab list and active tab cursor
- [`dispatch`](../../app/festerm/src/tabs.rs) — single mutation path from command to tab and session state

Evidence:
- [`closing_a_tab_returns_to_the_one_it_was_opened_from`](../../app/festerm/src/tabs.rs) — open-from fallback beats adjacent-tab fallback
- [`a_singleton_tab_is_never_where_a_close_returns_to`](../../app/festerm/src/tabs.rs) — launcher/settings/profile surfaces are excluded from close return logic

Caveats:
- Widgets emit commands; they do not own tab or session policy.
- dispatch is the single state mutation path.
- Launcher, Settings, and Profiles are singleton surfaces and not valid close targets.

## Close flow

Use for: A tab is closing and the fallback focus target must be chosen.

- [`close`](../../app/festerm/src/tabs.rs) — removes a tab and selects the next active tab
- [`AppState`](../../app/festerm/src/tabs.rs) — tracks activation history and fallback order for close decisions

Evidence:
- [`without_a_history_a_close_falls_back_to_the_tab_on_the_left`](../../app/festerm/src/tabs.rs) — neighbor fallback when activation history is empty
- [`closing_the_leftmost_tab_without_a_history_falls_back_to_the_rightmost`](../../app/festerm/src/tabs.rs) — wrap-around fallback preserves a non-empty root state

Caveats:
- Only remembered tabs are recorded; singleton surfaces are skipped.
- A closed tab is evicted from activation history before fallback selection.
- The root window never goes empty; it reopens the launcher.

## Keyboard route

Use for: A raw key event is checked for eligibility, capture, and exact-match dispatch.

- [`ShortcutContext`](../../app/festerm/src/keyboard.rs) — scope gate for terminal, markdown, document, and global actions
- [`consume_exact`](../../app/festerm/src/keyboard.rs) — exact-match key capture clears repeated and released events
- [`prepare_terminal_events`](../../app/festerm/src/keyboard.rs) — filters input events derived from clipboard key pairing

Evidence:
- [`keyboard_cancellation_and_consumption_share_contextual_eligibility`](../../app/festerm/src/keyboard.rs) — scope gating and capture stay aligned
- [`keyboard_clipboard_pairing_preserves_unrelated_explicit_paste`](../../app/festerm/src/keyboard.rs) — clipboard-derived events do not spoof terminal input

Caveats:
- Exact modifier and key matching is enforced.
- Repeats and releases are stripped before shortcut dispatch.
- Unbound actions fall through and never invent terminal bytes.

## Overlay gate

Use for: A modal or confirmation blocks terminal input while app state remains authoritative.

- [`OverlayState`](../../app/festerm/src/overlay_state.rs) — single state holder for confirmation and modal blockers
- [`blocks_terminal_input`](../../app/festerm/src/overlay_state.rs) — returns true for destructive or modal overlays that intercept input

Evidence:
- [`blocks_terminal_input_is_false_with_no_pending_overlays`](../../app/festerm/src/overlay_state.rs) — default is open and non-blocking
- [`blocks_terminal_input_ignores_password_store_and_transient_notice`](../../app/festerm/src/overlay_state.rs) — background lookup and notices do not block input

Caveats:
- Password-store lookups and transient notices are excluded from blocking.
- Only destructive or modal overlays intercept terminal input.
- File pickers and the About modal count as blockers.

## Editor commands

Use for: A user types a Vim-style command in the command area and needs it mapped to app behavior.

- [`ViCommand`](../../app/festerm/src/vi_command.rs) — typed Ex command semantics mapped to save, close, and refresh
- [`parse`](../../app/festerm/src/vi_command.rs) — turns a command line into the supported action or a refusal

Evidence:
- [`write_without_a_destination_is_the_ordinary_save`](../../app/festerm/src/vi_command.rs) — plain save resolves through normal save logic
- [`the_wider_ex_environment_is_refused_by_name`](../../app/festerm/src/vi_command.rs) — unsupported Vim configuration commands are rejected

Caveats:
- Unsupported commands are refused with no side effects.
- Substitution parsing reuses the shared find-bar engine.
- Completion offers only commands that are actually valid.
