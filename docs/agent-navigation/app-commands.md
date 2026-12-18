<!-- agent-navigation: {"domain": "app-commands", "generator": "2", "model": "mai-code-2-flash", "sources": "883a696b9471c4e7d61404f66d56bea5ddd7e87227b38ea160fd03b77b64727a"} -->
# Application commands, tabs, and input routing

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

This domain owns centralized application commands, tab and pane lifecycle, and key-scope routing across widgets, terminals, and editor surfaces.

Canonical docs: [docs/application-command-model.md](../../docs/application-command-model.md), [docs/gui-action-graph.md](../../docs/gui-action-graph.md), [docs/keyboard-shortcuts.md](../../docs/keyboard-shortcuts.md)

## Application Command Route

Use for: Tracing a launcher, shortcut, menu, or widget intent into canonical state mutation.

- [`AppCommand`](../../app/festerm/src/tabs.rs) — Canonical typed intent from every invocation surface.
- [`AppState`](../../app/festerm/src/tabs.rs) — Window-owned tabs, active selection, history, and session state.
- [`dispatch`](../../app/festerm/src/tabs.rs) — Single mutation handoff; widgets must not duplicate tab policy.
- [`set_active`](../../app/festerm/src/tabs.rs) — Activation updates pane focus, output state, and history.
- [`close`](../../app/festerm/src/tabs.rs) — Removes a tab and resolves pane, history, or neighbor fallback.

Evidence:
- [`closing_a_tab_returns_to_the_one_it_was_opened_from`](../../app/festerm/src/tabs.rs) — Close restores the opener rather than a physical neighbor.
- [`without_a_history_a_close_falls_back_to_the_tab_on_the_left`](../../app/festerm/src/tabs.rs) — Empty history has a deterministic left-neighbor fallback.
- [`a_singleton_tab_is_never_where_a_close_returns_to`](../../app/festerm/src/tabs.rs) — Launcher, Settings, and Profiles are pass-through surfaces, not return targets.
- [`a_closed_tab_is_not_returned_to_later`](../../app/festerm/src/tabs.rs) — Closing inactive tabs does not alter active selection or revive stale history.

Caveats:
- Activation history is window-local and excludes Launcher, Settings, and Profiles.
- Pane-member fallback precedes history; history then precedes left-neighbor fallback.
- Closed tabs are purged from history and never become later close destinations.

## Input Gating

Use for: Determining whether a key or paste action belongs to the app, widget, or terminal.

- [`ShortcutContext`](../../app/festerm/src/keyboard.rs) — Gate combining blockers, palette, terminal, Markdown, document, and tab scope.
- [`allows`](../../app/festerm/src/keyboard.rs) — Shared eligibility check for dispatch and capture barriers.
- [`blocks_terminal_input`](../../app/festerm/src/overlay_state.rs) — Canonical blocker for confirmation and notice overlays.

Evidence:
- [`keyboard_cancellation_and_consumption_share_contextual_eligibility`](../../app/festerm/src/keyboard.rs) — Cancellation and shortcut consumption use aligned scope rules.
- [`blocks_terminal_input_ignores_password_store_and_transient_notice`](../../app/festerm/src/overlay_state.rs) — Password-store and passive transient notices do not blanket-block input.

Caveats:
- Exact modifier matching consumes repeats and releases; unbound actions do not invent bytes.
- Terminal and Markdown scopes are distinct; global actions may cross contexts.
- Blocking overlays supersede terminal capture and widget paste authorization.

## Vi Editor Commands

Use for: Mapping typed Ex or normal-mode editor commands to save, close, refresh, or substitution.

- [`ViCommand`](../../app/festerm/src/vi_command.rs) — Supported typed editor action vocabulary.
- [`parse`](../../app/festerm/src/vi_command.rs) — One-line parser that refuses unsupported commands before side effects.
- [`normal_mode_command`](../../app/festerm/src/vi_command.rs) — Maps ZZ and ZQ to save-close and quit-discard actions.

Evidence:
- [`write_without_a_destination_is_the_ordinary_save`](../../app/festerm/src/vi_command.rs) — Plain Ex write uses the ordinary save path.
- [`the_wider_ex_environment_is_refused_by_name`](../../app/festerm/src/vi_command.rs) — Unsupported Vim configuration commands are rejected safely.

Caveats:
- Unsupported commands have no side effects.
- Substitution parsing shares the Find-bar engine.
- Normal-mode ZZ and ZQ map exactly to save-and-close and quit-discard.
