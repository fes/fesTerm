<!-- agent-navigation: {"domain": "app-commands", "generator": "2", "model": "mai-code-1.1-flash", "sources": "40e891fca415df5a5cde4d9b7ac83a3637e84c6d84e2d7791c831d24908ea271"} -->
# Application commands, tabs, and input routing

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Application command pipeline, tab lifecycle fallback rules, overlay/input gating, and vi-style editor command parsing that route user actions into safe state changes.

Canonical docs: [docs/application-command-model.md](../../docs/application-command-model.md), [docs/gui-action-graph.md](../../docs/gui-action-graph.md), [docs/keyboard-shortcuts.md](../../docs/keyboard-shortcuts.md)

## Command route

Use for: A widget or launcher needs a gesture turned into a state-changing app intent.

- [`AppCommand`](../../app/festerm/src/tabs.rs) — Canonical app action emitted by menus and widgets.
- [`dispatch`](../../app/festerm/src/tabs.rs) — Single mutation path from command to tab and session state.
- [`AppState`](../../app/festerm/src/tabs.rs) — Window state and tab activation history behind commands.

Evidence:
- [`closing_a_tab_returns_to_the_one_it_was_opened_from`](../../app/festerm/src/tabs.rs) — Close fallback prefers open-from history over adjacency.
- [`a_singleton_tab_is_never_where_a_close_returns_to`](../../app/festerm/src/tabs.rs) — Launcher, settings, and profiles are excluded from close targets.

Caveats:
- Widgets emit commands; they do not own tab/session policy.
- dispatch is the single state mutation path.
- Singleton surfaces are not valid close targets.

## Close fallback

Use for: A tab is closing and the next focus target must be chosen without violating singleton rules.

- [`AppState`](../../app/festerm/src/tabs.rs) — Stores activation history and fallback ordering for close decisions.
- [`close`](../../app/festerm/src/tabs.rs) — Removes a tab and resolves the next active tab.

Evidence:
- [`without_a_history_a_close_falls_back_to_the_tab_on_the_left`](../../app/festerm/src/tabs.rs) — Neighbor fallback is used when activation history is empty.
- [`closing_the_leftmost_tab_without_a_history_falls_back_to_the_rightmost`](../../app/festerm/src/tabs.rs) — Wrap-around fallback preserves a non-empty root state.

Caveats:
- Only remembered tabs are recorded; singleton surfaces are skipped.
- A closed tab is removed from activation history before fallback selection.
- The root window never goes empty; it reopens the launcher.

## Input gates

Use for: A raw key event or modal overlay must be checked for eligibility, capture, and input blocking.

- [`ShortcutContext`](../../app/festerm/src/keyboard.rs) — Scope gate for terminal, markdown, document, and global actions.
- [`OverlayState`](../../app/festerm/src/overlay_state.rs) — Single holder for confirmations and notices that block user input.

Evidence:
- [`keyboard_cancellation_and_consumption_share_contextual_eligibility`](../../app/festerm/src/keyboard.rs) — Scope gating and capture stay aligned.
- [`blocks_terminal_input_ignores_password_store_and_transient_notice`](../../app/festerm/src/overlay_state.rs) — Passive notices do not block terminal input.

Caveats:
- Exact modifier and key matching is enforced for shortcut activation.
- Unbound actions fall through and never invent terminal bytes.
- Password-store lookups and transient notices are excluded from terminal blocking.

## Editor commands

Use for: A user types a Vim-style command in the command area and needs it mapped to app behavior.

- [`ViCommand`](../../app/festerm/src/vi_command.rs) — Typed Ex-command semantics mapped to save, close, and refresh.
- [`parse`](../../app/festerm/src/vi_command.rs) — Turns one command line into a supported action or a refusal.

Evidence:
- [`write_without_a_destination_is_the_ordinary_save`](../../app/festerm/src/vi_command.rs) — Plain save resolves through ordinary save logic.
- [`the_wider_ex_environment_is_refused_by_name`](../../app/festerm/src/vi_command.rs) — Unsupported Vim configuration commands are rejected.

Caveats:
- Unsupported commands are refused with no side effects.
- Substitution parsing reuses the shared find-bar engine.
- Completion offers only commands that are actually valid.
