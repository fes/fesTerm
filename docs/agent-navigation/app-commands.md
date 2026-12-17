<!-- agent-navigation: {"domain": "app-commands", "generator": "2", "model": "mai-code-1.1-flash", "sources": "826ac1d0cb45f052967d0cf77662106fae2f1813fbdb46fb17586a6d15a9ac1b"} -->
# Application commands, tabs, and input routing

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns the canonical app action pipeline, tab lifecycle and activation rules, keyboard gating, and Vim-style editor command parsing that keep widgets from owning product policy.

Canonical docs: [docs/application-command-model.md](../../docs/application-command-model.md), [docs/gui-action-graph.md](../../docs/gui-action-graph.md), [docs/keyboard-shortcuts.md](../../docs/keyboard-shortcuts.md)

## App command route

Use for: Which app intent is the canonical mutation path for widgets and shortcuts?

- [`AppCommand`](../../app/festerm/src/tabs.rs) — Canonical product action emitted by widgets, launcher, and shortcuts
- [`dispatch`](../../app/festerm/src/tabs.rs) — Single state mutation handoff from commands into tabs and sessions
- [`AppState`](../../app/festerm/src/tabs.rs) — Window-owned tab stack and active selection for command results

Evidence:
- [`closing_a_tab_returns_to_the_one_it_was_opened_from`](../../app/festerm/src/tabs.rs) — Close path prefers opener history over neighbour fallback
- [`without_a_history_a_close_falls_back_to_the_tab_on_the_left`](../../app/festerm/src/tabs.rs) — Fallback chooses the left neighbour when history is empty

Caveats:
- Widgets do not own tab policy.
- dispatch is the single mutation path.
- Launcher and Settings are singleton tabs rather than close targets.

## Input gating

Use for: Before terminal or app shortcuts run, which overlay and key scope should block them?

- [`ShortcutContext`](../../app/festerm/src/keyboard.rs) — Scope gate for terminal, markdown, document, and global actions
- [`allows`](../../app/festerm/src/keyboard.rs) — Shared eligibility check used before action dispatch or terminal capture
- [`blocks_terminal_input`](../../app/festerm/src/overlay_state.rs) — Single blocker for confirmation and notice overlays intercepting input

Evidence:
- [`keyboard_cancellation_and_consumption_share_contextual_eligibility`](../../app/festerm/src/keyboard.rs) — Scope gating and capture stay aligned for keyboard cancellation
- [`blocks_terminal_input_ignores_password_store_and_transient_notice`](../../app/festerm/src/overlay_state.rs) — Passive notices do not block terminal input

Caveats:
- Exact modifier and key matching is enforced.
- Unbound actions fall through and never invent terminal bytes.
- Password-store lookups and transient notices are not blocking.

## Editor commands

Use for: How should a typed Vim-style editor command resolve to a safe action?

- [`ViCommand`](../../app/festerm/src/vi_command.rs) — Typed Ex command mapped to safe save, close, refresh, and substitution actions
- [`parse`](../../app/festerm/src/vi_command.rs) — Parses one command line into a supported action or refusal
- [`normal_mode_command`](../../app/festerm/src/vi_command.rs) — Maps ZZ and ZQ to the same safe editor actions as their Ex forms

Evidence:
- [`write_without_a_destination_is_the_ordinary_save`](../../app/festerm/src/vi_command.rs) — Plain save resolves through the ordinary save path
- [`the_wider_ex_environment_is_refused_by_name`](../../app/festerm/src/vi_command.rs) — Unsupported Vim config commands are rejected before they run

Caveats:
- Unsupported commands are refused with no side effects.
- Substitution parsing reuses the same Find bar engine.
- Normal-mode ZZ and ZQ resolve to save-and-close and quit-discarding exactly.
