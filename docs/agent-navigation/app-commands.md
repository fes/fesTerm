<!-- agent-navigation: {"domain": "app-commands", "generator": "2", "model": "mai-code-1.1-flash", "sources": "ca71e4de3ed1d0864e582ecc781e674255dd20a6f67e2e06b31e4f3dea3f4208"} -->
# Application commands, tabs, and input routing

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Application commands, tab lifecycle, and input routing are owned by app-level state and validated through centralized dispatch, close fallback rules, and parsing safety checks.

Canonical docs: [docs/application-command-model.md](../../docs/application-command-model.md), [docs/gui-action-graph.md](../../docs/gui-action-graph.md), [docs/keyboard-shortcuts.md](../../docs/keyboard-shortcuts.md)

## Command route

Use for: A widget emits an app action and it must reach canonical state mutation

- [`AppCommand`](../../app/festerm/src/tabs.rs) — Canonical app intent emitted from UI surfaces and menus
- [`dispatch`](../../app/festerm/src/tabs.rs) — Single mutation handoff from command to tab state
- [`AppState`](../../app/festerm/src/tabs.rs) — Window tab stack, active tab, and app-owned history

Evidence:
- [`closing_a_tab_returns_to_the_one_it_was_opened_from`](../../app/festerm/src/tabs.rs) — Close path restores opener instead of neighbor
- [`a_singleton_tab_is_never_where_a_close_returns_to`](../../app/festerm/src/tabs.rs) — Singleton surfaces are excluded from fallback

Caveats:
- Widgets do not own tab policy.
- dispatch is the single mutation path.
- Singleton surfaces are never valid close targets.

## Close fallback

Use for: A tab closes and the next focus target must preserve history and singleton rules

- [`AppState`](../../app/festerm/src/tabs.rs) — Owns activation history and fallback selection rules
- [`remember_departing_tab`](../../app/festerm/src/tabs.rs) — Records the most recent content tab left
- [`close`](../../app/festerm/src/tabs.rs) — Removes the tab and resolves next active target

Evidence:
- [`without_a_history_a_close_falls_back_to_the_tab_on_the_left`](../../app/festerm/src/tabs.rs) — Left-neighbor fallback when history is empty
- [`closing_the_leftmost_tab_without_a_history_falls_back_to_the_rightmost`](../../app/festerm/src/tabs.rs) — Wrap-around fallback preserves a non-empty window
- [`a_revisited_tab_is_remembered_once_and_most_recently`](../../app/festerm/src/tabs.rs) — History is deduplicated and ordered by recency

Caveats:
- Only remembered content tabs enter activation history.
- A closed tab is removed before fallback selection.
- Root state reopens the launcher instead of going empty.

## Input gating

Use for: A raw key event or modal overlay must be checked for terminal or input blocking

- [`ShortcutContext`](../../app/festerm/src/keyboard.rs) — Scope gate for terminal, markdown, document, and global actions
- [`consume`](../../app/festerm/src/keyboard.rs) — Exact modifier and key capture, with no logical subset matches
- [`OverlayState`](../../app/festerm/src/overlay_state.rs) — Single holder for blocking confirmations and notices

Evidence:
- [`keyboard_cancellation_and_consumption_share_contextual_eligibility`](../../app/festerm/src/keyboard.rs) — Scope gating and capture remain aligned
- [`blocks_terminal_input_ignores_password_store_and_transient_notice`](../../app/festerm/src/overlay_state.rs) — Passive notices do not block terminal input

Caveats:
- Exact modifier and key matching is enforced.
- Unbound actions fall through and never invent terminal bytes.
- Password-store lookups and transient notices are not blocking.

## Editor commands

Use for: A user types a Vim-style command and it must map to existing safe app operations

- [`ViCommand`](../../app/festerm/src/vi_command.rs) — Typed Ex command mapped to save, close, refresh, and substitution actions
- [`parse`](../../app/festerm/src/vi_command.rs) — Parses a single command line into a supported action or refusal
- [`normal_mode_command`](../../app/festerm/src/vi_command.rs) — Resolves ZZ and ZQ as the same semantics as :x and :q!

Evidence:
- [`write_without_a_destination_is_the_ordinary_save`](../../app/festerm/src/vi_command.rs) — Plain save resolves through ordinary save logic
- [`the_wider_ex_environment_is_refused_by_name`](../../app/festerm/src/vi_command.rs) — Unsupported Vim config commands are rejected

Caveats:
- Unsupported commands are refused with no side effects.
- Substitution parsing reuses the shared Find bar engine.
- Completion offers only commands that actually parse.
