<!-- agent-navigation: {"domain": "app-commands", "generator": "2", "model": "mai-code-1.1-flash", "sources": "b1bd7de5a261d483771eaff1afc4b81b7088cd0ad71aa6fa6879baf34173f844"} -->
# Application commands, tabs, and input routing

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns app-level command routing, tab lifecycle, and input gating for terminal and editor actions.

Canonical docs: [docs/application-command-model.md](../../docs/application-command-model.md), [docs/gui-action-graph.md](../../docs/gui-action-graph.md), [docs/keyboard-shortcuts.md](../../docs/keyboard-shortcuts.md)

## Command route

Use for: A widget or menu action must turn into the canonical app mutation path

- [`AppCommand`](../../app/festerm/src/tabs.rs) — canonical app intent from UI surfaces and menus
- [`dispatch`](../../app/festerm/src/tabs.rs) — single mutation handoff from command to tab state
- [`AppState`](../../app/festerm/src/tabs.rs) — window tab stack, active tab, and app-owned history

Evidence:
- [`closing_a_tab_returns_to_the_one_it_was_opened_from`](../../app/festerm/src/tabs.rs) — close path restores opener instead of neighbor
- [`a_singleton_tab_is_never_where_a_close_returns_to`](../../app/festerm/src/tabs.rs) — singleton surfaces are excluded from fallback
- [`without_a_history_a_close_falls_back_to_the_tab_on_the_left`](../../app/festerm/src/tabs.rs) — left-neighbor fallback when history is empty

Caveats:
- Widgets do not own tab policy.
- dispatch is the single mutation path.
- Singleton surfaces are never valid close targets.

## Close fallback

Use for: A tab closes and the next focus target must preserve history and singleton rules

- [`AppState`](../../app/festerm/src/tabs.rs) — owns activation history and fallback selection rules
- [`remember_departing_tab`](../../app/festerm/src/tabs.rs) — records the most recent content tab left
- [`close`](../../app/festerm/src/tabs.rs) — removes the tab and resolves the next active target

Evidence:
- [`without_a_history_a_close_falls_back_to_the_tab_on_the_left`](../../app/festerm/src/tabs.rs) — left-neighbor fallback when history is empty
- [`closing_the_leftmost_tab_without_a_history_falls_back_to_the_rightmost`](../../app/festerm/src/tabs.rs) — wrap-around fallback preserves a non-empty window
- [`a_revisited_tab_is_remembered_once_and_most_recently`](../../app/festerm/src/tabs.rs) — history is deduplicated and ordered by recency

Caveats:
- Only remembered content tabs enter activation history.
- A closed tab is removed before fallback selection.
- Root state reopens the launcher instead of going empty.

## Input gating

Use for: A raw key event or modal overlay must be checked before terminal or app shortcuts are allowed

- [`ShortcutContext`](../../app/festerm/src/keyboard.rs) — scope gate for terminal, markdown, document, and global actions
- [`consume`](../../app/festerm/src/keyboard.rs) — exact modifier and key capture with no logical subset matches
- [`OverlayState`](../../app/festerm/src/overlay_state.rs) — single holder for blocking confirmations and notices

Evidence:
- [`keyboard_cancellation_and_consumption_share_contextual_eligibility`](../../app/festerm/src/keyboard.rs) — scope gating and capture remain aligned
- [`blocks_terminal_input_ignores_password_store_and_transient_notice`](../../app/festerm/src/overlay_state.rs) — passive notices do not block terminal input

Caveats:
- Exact modifier and key matching is enforced.
- Unbound actions fall through and never invent terminal bytes.
- Password-store lookups and transient notices are not blocking.

## Editor commands

Use for: A typed Vim-style command should resolve only to safe editor actions

- [`ViCommand`](../../app/festerm/src/vi_command.rs) — typed Ex command mapped to safe save, close, refresh, and substitution actions
- [`parse`](../../app/festerm/src/vi_command.rs) — parses a single command line into a supported action or refusal
- [`normal_mode_command`](../../app/festerm/src/vi_command.rs) — resolves ZZ and ZQ as the same semantics as :x and :q!

Evidence:
- [`write_without_a_destination_is_the_ordinary_save`](../../app/festerm/src/vi_command.rs) — plain save resolves through ordinary save logic
- [`the_wider_ex_environment_is_refused_by_name`](../../app/festerm/src/vi_command.rs) — unsupported Vim config commands are rejected

Caveats:
- Unsupported commands are refused with no side effects.
- Substitution parsing reuses the shared Find bar engine.
- Completion offers only commands that actually parse.
