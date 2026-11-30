<!-- agent-navigation: {"domain": "app-commands", "generator": "2", "model": "mai-code-1.1-flash", "sources": "253106785fb9a323974ad4c7e6f232605ea1ada956236a3d8306782037e50d76"} -->
# Application commands, tabs, and input routing

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Application commands, tab lifecycle, and input routing for window state, terminal actions, and editor command execution.

Canonical docs: [docs/application-command-model.md](../../docs/application-command-model.md), [docs/gui-action-graph.md](../../docs/gui-action-graph.md), [docs/keyboard-shortcuts.md](../../docs/keyboard-shortcuts.md)

## Command route

Use for: When a widget or menu emits a user action, route it through the canonical app intent path.

- [`AppCommand`](../../app/festerm/src/tabs.rs) — Canonical action emitted by menus and widgets.
- [`dispatch`](../../app/festerm/src/tabs.rs) — Single mutation path from command to tab state.
- [`AppState`](../../app/festerm/src/tabs.rs) — Window state and activation history behind commands.

Evidence:
- [`closing_a_tab_returns_to_the_one_it_was_opened_from`](../../app/festerm/src/tabs.rs) — Close fallback prefers open-from history over adjacency.
- [`a_singleton_tab_is_never_where_a_close_returns_to`](../../app/festerm/src/tabs.rs) — Launcher, settings, and profiles are excluded from close targets.

Caveats:
- Widgets emit AppCommand; they do not own tab policy.
- dispatch is the single state mutation path.
- Singleton surfaces are not valid close targets.

## Close fallback

Use for: When a tab closes and the next focus target must preserve history and singleton rules.

- [`AppState`](../../app/festerm/src/tabs.rs) — Stores activation history and fallback ordering.
- [`close`](../../app/festerm/src/tabs.rs) — Removes a tab and resolves the next active tab.

Evidence:
- [`without_a_history_a_close_falls_back_to_the_tab_on_the_left`](../../app/festerm/src/tabs.rs) — Neighbor fallback is used when activation history is empty.
- [`closing_the_leftmost_tab_without_a_history_falls_back_to_the_rightmost`](../../app/festerm/src/tabs.rs) — Wrap-around fallback preserves a non-empty window state.

Caveats:
- Only remembered content tabs are recorded in activation history.
- A closed tab is removed before fallback selection.
- The root window never goes empty; it reopens the launcher.

## Input gates

Use for: When a raw key event or modal overlay must be checked for eligibility and input blocking.

- [`ShortcutContext`](../../app/festerm/src/keyboard.rs) — Scope gate for terminal, markdown, document, and global actions.
- [`OverlayState`](../../app/festerm/src/overlay_state.rs) — Single holder for input-blocking confirmations and notices.

Evidence:
- [`keyboard_cancellation_and_consumption_share_contextual_eligibility`](../../app/festerm/src/keyboard.rs) — Scope gating and capture stay aligned.
- [`blocks_terminal_input_ignores_password_store_and_transient_notice`](../../app/festerm/src/overlay_state.rs) — Passive notices do not block terminal input.

Caveats:
- Exact modifier and key matching is enforced for shortcut activation.
- Unbound actions fall through and never invent terminal bytes.
- Password-store lookups and transient notices are excluded from terminal blocking.

## Editor commands

Use for: When a user types a Vim-style command and it must map to existing safe app operations.

- [`ViCommand`](../../app/festerm/src/vi_command.rs) — Typed Ex-command semantics mapped to save, close, and refresh.
- [`parse`](../../app/festerm/src/vi_command.rs) — Turns one command line into a supported action or refusal.

Evidence:
- [`write_without_a_destination_is_the_ordinary_save`](../../app/festerm/src/vi_command.rs) — Plain save resolves through ordinary save logic.
- [`the_wider_ex_environment_is_refused_by_name`](../../app/festerm/src/vi_command.rs) — Unsupported Vim configuration commands are rejected.

Caveats:
- Unsupported commands are refused with no side effects.
- Substitution parsing reuses the shared find-bar engine.
- Completion offers only commands that actually parse.
