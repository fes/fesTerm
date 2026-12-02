<!-- agent-navigation: {"domain": "app-commands", "generator": "2", "model": "mai-code-1.1-flash", "sources": "bb65ede241a62ae06292cfe1d4a0f54eac25df882777adc0ff246c9839e54b59"} -->
# Application commands, tabs, and input routing

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Routes application actions, tab focus fallback, keyboard scope gating, and editor command parsing through canonical state mutations and safety tests.

Canonical docs: [docs/application-command-model.md](../../docs/application-command-model.md), [docs/gui-action-graph.md](../../docs/gui-action-graph.md), [docs/keyboard-shortcuts.md](../../docs/keyboard-shortcuts.md)

## Command route

Use for: A widget or menu emits an app action and it must reach the canonical state mutation path.

- [`AppCommand`](../../app/festerm/src/tabs.rs) — Canonical app intent emitted from UI surfaces.
- [`dispatch`](../../app/festerm/src/tabs.rs) — Single state mutation handoff from commands to tab state.
- [`AppState`](../../app/festerm/src/tabs.rs) — Window tab stack and active history behind actions.

Evidence:
- [`closing_a_tab_returns_to_the_one_it_was_opened_from`](../../app/festerm/src/tabs.rs) — Close returns to the opener instead of the next neighbor.
- [`a_singleton_tab_is_never_where_a_close_returns_to`](../../app/festerm/src/tabs.rs) — Singleton surfaces are skipped in fallback routing.

Caveats:
- Widgets do not own tab policy.
- dispatch is the single mutation path.
- Singleton surfaces are not valid close targets.

## Close fallback

Use for: A tab closes and the next focus target must preserve history and singleton rules.

- [`close`](../../app/festerm/src/tabs.rs) — Removes a tab and resolves fallback activation.
- [`remember_departing_tab`](../../app/festerm/src/tabs.rs) — Records the last content tab left, deduplicated and ordered by recency.
- [`AppState`](../../app/festerm/src/tabs.rs) — Stores activation history and fallback selection rules.

Evidence:
- [`without_a_history_a_close_falls_back_to_the_tab_on_the_left`](../../app/festerm/src/tabs.rs) — Left-neighbor fallback when history is empty.
- [`closing_the_leftmost_tab_without_a_history_falls_back_to_the_rightmost`](../../app/festerm/src/tabs.rs) — Wrap-around fallback preserves a non-empty window.
- [`a_revisited_tab_is_remembered_once_and_most_recently`](../../app/festerm/src/tabs.rs) — History is deduplicated and ordered by recency.

Caveats:
- Only remembered content tabs enter activation history.
- A closed tab is removed before fallback selection.
- Root state reopens the launcher instead of going empty.

## Input gating

Use for: A raw key event or modal overlay must be checked for terminal or input blocking.

- [`ShortcutContext`](../../app/festerm/src/keyboard.rs) — Scope gate for terminal, markdown, document, and global actions.
- [`OverlayState`](../../app/festerm/src/overlay_state.rs) — Single holder for blocking confirmations and notices.
- [`consume`](../../app/festerm/src/keyboard.rs) — Exact modifier matching and key capture.

Evidence:
- [`keyboard_cancellation_and_consumption_share_contextual_eligibility`](../../app/festerm/src/keyboard.rs) — Scope gating and capture remain aligned.
- [`blocks_terminal_input_ignores_password_store_and_transient_notice`](../../app/festerm/src/overlay_state.rs) — Passive notices do not block terminal input.

Caveats:
- Exact modifier and key matching is enforced.
- Unbound actions fall through and never invent terminal bytes.
- Password-store lookups and transient notices are not blocking.

## Editor commands

Use for: A user types a Vim-style command and it must map to existing safe app operations.

- [`ViCommand`](../../app/festerm/src/vi_command.rs) — Typed Ex command mapped to Save, Close, and Refresh actions.
- [`parse`](../../app/festerm/src/vi_command.rs) — Parses a single command line into a supported action or refusal.
- [`normal_mode_command`](../../app/festerm/src/vi_command.rs) — Resolves ZZ and ZQ to the same command semantics as :x and :q!.

Evidence:
- [`write_without_a_destination_is_the_ordinary_save`](../../app/festerm/src/vi_command.rs) — Plain save resolves through ordinary save logic.
- [`the_wider_ex_environment_is_refused_by_name`](../../app/festerm/src/vi_command.rs) — Unsupported Vim config commands are rejected.

Caveats:
- Unsupported commands are refused with no side effects.
- Substitution parsing reuses the shared Find bar engine.
- Completion offers only commands that actually parse.
