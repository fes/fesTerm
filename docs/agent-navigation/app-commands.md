<!-- agent-navigation: {"domain": "app-commands", "generator": "2", "model": "mai-code-1.1-flash", "sources": "a3a30cdf6fd3a2b8f57e465f86c1e1a821d2a938207e1fd59cb98bc782dee186"} -->
# Application commands, tabs, and input routing

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns the canonical app command pipeline, tab lifecycle decisions, and input gates that decide which mutations and shortcuts are allowed.

Canonical docs: [docs/application-command-model.md](../../docs/application-command-model.md), [docs/gui-action-graph.md](../../docs/gui-action-graph.md), [docs/keyboard-shortcuts.md](../../docs/keyboard-shortcuts.md)

## Command route

Use for: Which app intent is the canonical mutation path for widgets and shortcuts?

- [`AppCommand`](../../app/festerm/src/tabs.rs) — Canonical actions emitted by launcher, chips, and shortcuts.
- [`AppState`](../../app/festerm/src/tabs.rs) — Window-owned tab stack and activation history for open tabs.
- [`dispatch`](../../app/festerm/src/tabs.rs) — Single mutation handoff from command to tab and session state.

Evidence:
- [`closing_a_tab_returns_to_the_one_it_was_opened_from`](../../app/festerm/src/tabs.rs) — Return-to-opener overrides neighbor fallback.
- [`without_a_history_a_close_falls_back_to_the_tab_on_the_left`](../../app/festerm/src/tabs.rs) — Fallback chooses the left neighbor when history is empty.

Caveats:
- Widgets do not own tab policy.
- dispatch is the single mutation path.
- Launcher and Settings are singleton tabs, not close targets.

## Close fallback

Use for: When a tab closes, which tab should become active without violating opener history or singleton rules?

- [`AppState`](../../app/festerm/src/tabs.rs) — Owns active tab, tab list, and opener history across window state.
- [`close`](../../app/festerm/src/tabs.rs) — Removes the tab, resolves the next target, and reopens launcher if empty.
- [`dispatch`](../../app/festerm/src/tabs.rs) — Route that invokes the close and fallback logic from commands.

Evidence:
- [`a_singleton_tab_is_never_where_a_close_returns_to`](../../app/festerm/src/tabs.rs) — Singleton surfaces are excluded from return-to-opener fallback.
- [`closing_the_leftmost_tab_without_a_history_falls_back_to_the_rightmost`](../../app/festerm/src/tabs.rs) — Wrap-around fallback keeps a non-empty window valid.

Caveats:
- Only remembered content tabs enter opener history.
- The closed tab is removed before fallback selection.
- Root state reopens the launcher instead of going empty.

## Input gating

Use for: Before terminal or app shortcuts run, which overlay and key scope should block them?

- [`ShortcutContext`](../../app/festerm/src/keyboard.rs) — Scope gate for terminal, markdown, document, and global actions.
- [`OverlayState`](../../app/festerm/src/overlay_state.rs) — Single blocker for destructive overlays and modal input interception.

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
- [`normal_mode_command`](../../app/festerm/src/vi_command.rs) — Maps ZZ and ZQ to the same rules as the Ex equivalents.

Evidence:
- [`write_without_a_destination_is_the_ordinary_save`](../../app/festerm/src/vi_command.rs) — Plain save resolves through the ordinary save path.
- [`the_wider_ex_environment_is_refused_by_name`](../../app/festerm/src/vi_command.rs) — Unsupported Vim config commands are rejected before they can run.

Caveats:
- Unsupported commands are refused with no side effects.
- Substitution parsing reuses the shared Find bar engine.
- Normal-mode ZZ and ZQ resolve to save-and-close and quit-discarding exactly.
