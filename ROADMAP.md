# fesTerm Capability Roadmap

**Status:** Milestones 0 through 5, M7, and M8 are implemented. Milestone 6 is
the open compatibility acceptance gate; M9 and M10 have substantial
implemented slices but retain explicit completion/validation work. See
[`docs/milestone-progress.md`](docs/milestone-progress.md).

fesTerm uses capability-based milestones rather than calendar-based commitments. A milestone is complete when its documented behavior and validation criteria pass; elapsed time is not part of the definition.

The roadmap is foundation-first. Early milestones may produce little visible UI progress because they establish the terminal model, fixtures, diagnostics, and CI needed to build later features without guesswork.

The owner has separately authorized desktop native PowerShell and enterprise
development on `feat/powershell` for #256/#255. The current work establishes
experimental desktop profiles/structured sessions, public-client identity,
current-user daemon discovery and generation-pinned remote SSH attachment
boundaries under [ADR 0082](docs/adr/0082-native-powershell-enterprise-and-sessiond-boundaries.md).
It does not mark any existing milestone complete or imply that PowerShell
tabs, Dev Box Windows logon, embedded RDP or enrolled-phone access are accepted.
See [the implementation and prerequisite guide](docs/powershell-enterprise.md).

## Milestone Issue Review

Owner-authorized [#998](https://github.com/fes/fesTerm/issues/998) follows the
completed item27 investigation with a bounded mobile shell-grace prototype
([ADR0092](docs/adr/0092-bounded-mobile-shell-background-grace.md)). A separate
finite iOS grant may retain an already-adopted HOST transport for at most30seconds;
foreground input/admission still stops. Implementation, fresh CI and physical
MOB-15 channel/runtime/resource qualification remain separate gates. No Android
background-service scope or transfer entitlement is added.

Owner-authorized backlog item 26 is tracked by [#991](https://github.com/fes/fesTerm/issues/991)
and [ADR 0090](docs/adr/0090-mobile-background-transfer-jobs.md). Mobile background
file jobs, durable recovery and automatic Files view reconnect are implemented
in the active candidate; Android and physical iOS runtime qualification remain
open under MOB-14. This does not qualify background shell continuity (item 27).

The [signed Mac038 component](validation/dev-tunnels/host-upgrade-0.17.38-components.json)
qualifies zero-repair On upgrade, original-profile On/Off/On, reviewed same-Mac
takeover and ordinary reconnect to the retained original shell. It retains the
first 037 Busy refusal and honest original-helper remainder; wider upgrade,
client matrix and allocation-safe wide recovery (#1013) remain separate gates.

Issue #681 is staged owner-authorized ADR 0084 work, not whole-host acceptance.
The contracts, local durable session control, protected enrollment and bounded
framed/native-control adapters have focused evidence, including actual signed
SSH owner proof and adopted terminal routing/detach. The default headless build
now composes explicit signed setup, foreground account consent, separate
owner-key/permission approval, run and authenticated stopped-version update.
The update transaction has a coupled old-cache daemon regression preserving
identity/grants, PID/generation/endpoint, adopted frontend/control and exact
cached helper path/bytes, with helper-loss/replacement and daemon-end controls.
The helper is current source in a synthetic old-version package, with test
signatures/qualifier and a fake manager; real older-release compatibility,
publisher qualification and native signed switching remain unqualified.
The GUI-free official schema-2 acquisition seam returns verified owned bytes
for the trusted current build/native target. Desktop primary Setup now composes
it explicitly with existing native publisher/staging/controller admission on a
bounded cancellation-fenced worker; manual paths are Advanced only. Controlled
six-target synthetic and desktop mock fixtures do not qualify genuine published
assets; 404 blocks without latest/older/legacy fallback. Native/first-verifier
delivery, actual vault/cloud/manager readiness and usability remain gates; no
new release pipeline exists.
Configuration defaults disabled; no
listener starts from compilation/import. Combined-source review, real release/
cloud/vault/service/device qualification and native foreground client trust/session
chooser evidence remain open. Experimental desktop and opt-in shared mobile
HOST clients execute inventory/attach/Create/Ensure with focused host fixtures,
not native GUI/vault acceptance. This source is not a native Ready/acceptance claim.
Mobile also captures/reopens protected original actions before wire effects;
synthetic process/framed evidence is not native cold-start acceptance.
Owned migration now has protected explicit inventory/preview, identity/claim
reservation, authenticated current-daemon bind/switch, retained-root routing,
resume/deferral and exact release/rollback. The
[binding boundary](docs/owned-installation-migration.md#authenticated-binding-and-retained-root-boundary)
retains separate owner approval and disabled lifecycle gating. Installed/native,
old-release, cloud/vault and GUI migration acceptance remain open; no migration
command takes a frontend, restarts or stops a legacy shell.

Issue #65 is owner-authorized desktop split-pane work (ADR 0078).
The presentation slice adds live composition, bounded layouts, focused input,
group chrome, transient handles/explicit rearrangement, atomic live-view swaps
and preflighted close. Complete recovery/named recipes and native
PN-01/PN-02 qualification remain explicit gates; mobile composition and new
MCP/JavaScript layout authority are excluded.
The owner-approved presentation follow-up defaults hover handles off and groups
existing commands in a larger responsive palette without expanding authority.

The owner also requested Android functional/visual parity with the implemented
iOS app. ADR 0073 adds a thin Android host around that shared application,
native services and development APK packaging. This is active port work, not
acceptance of mobile product support or a change to desktop release gates.
Android-specific qualification is recorded in `docs/manual-validation.md`.

The owner requested the iOS port on 2026-09-26. Its active scope is the
isolated Phase 1 rendering/lifecycle experiment in ADR 0042, an architectural
enabler. Native `MOB-01`–`04` evidence and an explicit go/no-go decision are
required before broader mobile work. The owner-requested persistent-keyboard
slice for both iPhone and iPad, arrow navigation, and pinch/arrow arbitration
probes are included now. These remain experimental input feasibility work;
this does not change desktop acceptance gates.

At the start and before release of every milestone, review open GitHub issues
and classify each one:

- Fix it in the current milestone when it breaks a documented completion
  criterion, regresses implemented behavior, or is a release-blocking defect.
- Turn a compatible report into a deterministic regression fixture or isolated
  test, then schedule it in the milestone that owns the capability.
- Associate planned product requests with their owning future milestone without
  pulling implementation forward.
- Record cross-cutting or unresolved design questions for explicit design/ADR
  review rather than silently expanding scope.

The review informs scope and release decisions; it does not make every open
request a current-milestone commitment.

## Milestone 0 — Workspace and Quality Foundation

**Status:** Implemented

### Outcome

The repository is ready for sustained multi-crate development with automated validation.

### Deliverables

- Convert the repository to the proposed Cargo workspace structure.
- Create initial crates for the terminal core, test support, and application shell.
- Add formatting and lint configuration.
- Add CI for Windows, macOS, and Linux with a deliberately small initial matrix.
- Add a repository-owned fixture directory and golden-test harness skeleton.
- Add structured logging and opt-in diagnostic controls.
- Establish benchmark scaffolding for interactive paths.

### Completion criteria

- A clean checkout passes formatting, linting, unit tests, and golden-test discovery in CI.
- A deliberately failing fixture causes a readable test failure showing the expected and actual terminal state.
- The application scaffold still builds and runs.

## Milestone 1 — Terminal Core Skeleton

**Status:** Implemented

### Outcome

A GUI-independent terminal instance can consume basic input and expose deterministic state.

### Deliverables

- Define core cell, color, attribute, cursor, screen, mode, and dimension types.
- Define the parser-to-operation-to-state flow.
- Implement primary screen storage.
- Implement printable text, carriage return, line feed, backspace, and tab basics.
- Expose test inspection helpers and dirty-state information.
- Define reply and input-encoding output queues.

### Completion criteria

- Golden fixtures can initialize dimensions, feed bytes, and assert grid, cursor, and emitted replies.
- No GUI, PTY, or SSH dependency is required to run the core tests.
- Core behavior is deterministic across supported platforms.

M1 established printable ASCII and C0 controls. M2 subsequently added bounded
ESC/CSI parsing, colors and attributes application, and alternate screens.
Unicode cell semantics, PTY, and SSH remain later milestones.

## Milestone 2 — Essential ANSI/VT State Behavior

**Status:** Implemented

### Outcome

The terminal core supports the screen manipulation needed for an initial full-screen application pass.

### Deliverables

- CSI parsing and parameter handling.
- Cursor addressing and movement.
- Erase, insert, delete, and scroll operations.
- Scrolling regions, margins, origin mode, and autowrap semantics.
- Save and restore behavior.
- Primary and alternate screen switching.
- Standard attributes, indexed color, 256 color, and true color.
- Resize behavior without final reflow guarantees.

### Completion criteria

- Tier 1 core scenarios in `COMPATIBILITY.md` have passing fixtures for implemented behavior.
- Alternate-screen entry and exit restore the expected primary contents and cursor state.
- Right-margin and scrolling-region edge cases have explicit regression tests.

## Milestone 3 — Interactive Input Protocols

**Status:** Implemented

### Outcome

The core can encode the interactive modes required by modern TUIs.

### Deliverables

- Application cursor-key and keypad modes.
- Bracketed paste.
- Focus reporting.
- Mouse button, release, motion, wheel, modifier, and SGR coordinate reporting.
- Selection-versus-application-mouse policy at the UI boundary.
- Initial Unicode cell-width and combining-character behavior.

### Completion criteria

- Input tests verify exact bytes emitted for each supported mode.
- Coordinates beyond legacy mouse limits are correctly represented with SGR mouse encoding.
- Common wide and combining-character fixtures maintain cell alignment.

M3 supplies the typed core input boundary, bounded atomic input queue results,
and focused exact-byte input tests. It also adds repository fixtures for
wide-cell continuations, combining text, and conservative wide-cell repair on
editing and resize.

## Milestone 4 — First Graphical Terminal View

**Status:** Implemented

### Outcome

The `egui` application renders the tested terminal core and accepts input without owning terminal semantics.

### Deliverables

- Cell-space renderer contract.
- Font selection, glyph caching, cursor rendering, colors, and basic text attributes.
- Dirty-row or dirty-region redraw path.
- Keyboard, paste, focus, mouse, selection, and clipboard routing.
- Resize conversion from pixels to rows and columns.
- Frame timing and input-to-paint-submission diagnostics (not presentation
  timing).

The implementation lives in `festerm-ui-egui`. It consumes borrowed
`TerminalSnapshot` views, refreshes a row cache from core dirty rows, and uses
the core's typed input boundary for keyboard, paste, focus, mouse, and wheel
events. Before M5, `festerm` recorded content-free input metadata in an observable
no-session demo sink rather than presenting a shell. M5 replaces that demo
sink with the local-session pump described below.

The renderer supports selectable JetBrains Mono 2.304, Iosevka Term 34.8.1,
JuliaMono 0.63.2, and Maple Mono 7.9 regular/bold/italic/bold-italic faces.
JetBrains Mono remains embedded and is the default; ADR 0049 supplies the
other three as verified matching-release downloads. Cached one-cell layouts
preserve the default no-ligature behavior; an explicit default-off preference
enables bounded ASCII cell-run shaping without changing width-two, cursor,
selection, mouse, or resize geometry.

### Completion criteria

- Recorded terminal streams render consistently with their golden state.
- Input events are encoded by the core according to active modes.
- Sustained output does not make typing, scrolling, or resizing unusable under representative workloads.

UI unit tests link the Unicode recorded fixture to cached structural cells,
verify core-mode input routing and selection policy, and exercise sustained
terminal scrolling plus input and resize through the dirty-row cache. These
tests do not open a native window. The core has no scrollback yet, so local
history scrolling remains a later core capability; M4 routes wheel input to a
mouse-reporting application and keeps output-driven terminal scrolling
responsive.

## Milestone 5 — Local PTY Sessions

**Status:** Implemented

### Outcome

Users can run a native local shell in a fesTerm tab.

### Deliverables

- Common session abstraction and lifecycle types.
- Unix PTY implementation.
- Windows pseudoconsole implementation.
- Default shell discovery and configurable local profiles.
- PTY resize, process exit, shutdown, and error handling.
- Bounded flow control between session I/O and terminal mutation.

### Implementation

`festerm-session` supplies runtime-independent session IDs, cell/pixel sizes,
lifecycle and exit/error events, bounded transport error types, metrics, and
the synchronous `Session` contract. `festerm-pty` implements that contract
with `portable-pty` 0.9: `native_pty_system` selects Unix PTYs on Unix and
ConPTY on Windows.

The app owns the only mutable `Terminal`. It drains bounded backend events,
ingests only `Output` bytes into the core, forwards core input and replies to
the session, and forwards accepted UI resize dimensions to the PTY. Input,
resize, and shutdown commands use a bounded queue; output pauses when the
bounded event queue is full and reports queue pressure. Every successfully
queued backend event invokes an application-provided notifier; the egui app
uses its thread-safe repaint request, so an idle window wakes to drain output
without busy polling. Core-drained input and replies enter one ordered,
4 MiB bounded pending-write buffer before session forwarding; a full session
queue is retried in order, while a pending-buffer or permanent transport
failure is visible in the status/error diagnostics.

Shutdown first wakes the workers and terminates the owned process tree, then
waits only for a finite caller timeout; a failure is surfaced rather than
hidden. On Unix, `portable-pty` creates the session and `festerm-pty` sends
`SIGTERM` to its captured PTY process group. On Windows, the spawned ConPTY
process is assigned to a kill-on-close Job Object and shutdown terminates that
job. `Drop` requests that same wake-up but does not block.

Unix shell selection accepts `$SHELL` only when it is an absolute existing
file, then falls back to `/bin/sh`. Windows selection accepts an absolute,
existing `%COMSPEC%`, then an existing `%SystemRoot%` PowerShell path. Commands
and arguments are always passed directly, never interpolated into a shell.
M5 currently launches one in-memory default local profile; tabs, persisted
profiles, and TOML configuration remain M8.

### Completion criteria

- A local shell runs on Windows, macOS, and Linux.
- Resize reaches the child process and full-screen applications receive the new dimensions.
- Session shutdown does not leak processes or hang the application.
- Basic reference applications can be exercised locally.

The workspace includes deterministic notifier and command-backpressure tests,
plus a Unix controlled PTY integration test that observes startup output,
input, resize through `stty size`, exit, bounded shutdown, and termination of
a shell descendant. A Windows-gated ConPTY integration test covers spawn,
output, input, resize, exit, and shutdown; it runs in the existing Windows CI
matrix.

## Milestone 6 — Full-Screen TUI Compatibility Pass

**Status:** In progress

P0 through P2 and P6 are implemented. P3/P4/P5 evidence remains the M6
acceptance gate; see the [acceptance record](docs/milestone-acceptance-record.md)
and issues [#8](https://github.com/fes/fesTerm/issues/8),
[#21](https://github.com/fes/fesTerm/issues/21),
[#26](https://github.com/fes/fesTerm/issues/26), and
[#50](https://github.com/fes/fesTerm/issues/50). (P3's original snapshot-layer
issue, [#7](https://github.com/fes/fesTerm/issues/7), is closed; #50 tracks
refreshing that acceptance candidate after subsequent terminal reflow changes.
Packaging/terminfo work is deferred to M10 under
[#27](https://github.com/fes/fesTerm/issues/27) and is not part of the M6
gate. M6 requires deterministic cross-platform evidence, one qualifying
native desktop path per supported OS, and the reference-application semantics
below. It does not wait for an exhaustive GPU, CPU architecture, physical
multi-monitor, peripheral, performance, or subjective-usability matrix; those
remain rolling platform/release qualification.)

### Outcome

The terminal is functionally useful with the motivating advanced applications.

### Deliverables

- Compatibility fixes discovered through GitHub Copilot CLI, Neovim, Helix, Lazygit, `less`, `tmux`, `htop`, and shell line editors.
- Regression fixtures for every corrected defect.
- Refined title, cursor-style, tab-stop, hyperlink, and terminal-identification behavior as required.
- Defined `TERM` and terminfo strategy.
- Initial ligature-capable shaping architecture, with ligatures enabled only after cell mapping is correct.
- Reference-application scenarios maintained in
  [`docs/m6-compatibility-checklist.md`](docs/m6-compatibility-checklist.md).

### Completion criteria

- The agreed reference-application scenarios pass a documented manual or automated checklist.
- Alternate screens, mouse interaction, bracketed paste, focus, colors, resize, and keyboard modes work together.
- Ligatures do not break cursor placement, selection, or terminal cell alignment.

## Milestone 7 — Native SSH Sessions

**Status:** Implemented ([#28](https://github.com/fes/fesTerm/issues/28)).

`russh` with the portable `ring` backend is selected, and the
`festerm-ssh` trust/reconnect foundation plus application host-key prompt
bridge are implemented. Live password and in-memory OpenSSH public-key
authentication for unencrypted and encrypted Ed25519 keys, remote PTY/resize,
and controlled OpenSSH container evidence are implemented. Encrypted-key
passphrases are transient parse inputs and are never persisted. The container
evidence exercises both key forms, password authentication, and opt-in live
reconnect after a fixture restart, including fresh host-key verification and a
usable new shell, without claiming remote shell-state restoration. It also uses
an ECDSA P-256-only server host-key profile and verifies the SHA-256 trust
prompt before a shell exchange. The safe OpenSSH metadata importer and
deterministic reconnect planner are implemented. Live reconnect is opt-in,
bounded, re-verifies host trust for every fresh transport, and never claims
remote process restoration. A typed application command can now place an SSH tab from supplied
secret-free metadata and transient authentication, reusing the application
host-key prompt boundary. The Launcher exposes a compact, one-off
password-or-private-key authentication form that validates its host, optional
port, and username before creating that typed command. Passwords, key text,
and parse passphrases are transient UI memory and are cleared on submit. Its
transient, unchecked reconnect control uses at most three fresh attempts with
500 ms to 2 s delays; each attempt re-verifies host trust and starts a new
shell rather than restoring remote process state.

Persistent profiles, trust storage, key-file references, and OpenSSH-config
import UI are M8 configuration/secure-storage work. Cross-platform SSH-agent
adapters and their consent/fixture policy are deferred to
[#40](https://github.com/fes/fesTerm/issues/40); local/remote port forwarding
and SFTP now have ADRs (ADR 0027 / ADR 0028) and are in active development,
while X11 forwarding, SSH-agent forwarding, and SSH certificates remain
separate future capabilities.

### Outcome

Users can create an SSH tab without invoking an external SSH executable.

### Deliverables

- Select and integrate a Rust SSH library.
- Host-key verification UX.
- Password and in-memory OpenSSH private-key authentication.
- Remote PTY allocation and resize.
- Safe OpenSSH configuration parsing as a future profile-import boundary.
- Automatic reconnect state machine with bounded backoff and user controls.
- In-process tests where available and containerized OpenSSH interoperability tests.

### Completion criteria

- CI can create a controlled OpenSSH server, authenticate, allocate a PTY, run an interactive shell, resize it, disconnect, and exercise reconnect behavior.
- Tests do not depend on a developer's SSH configuration or system credentials.
- Unsupported OpenSSH directives are reported rather than silently misapplied.

## Milestone 8 — Tabs, Profiles, and Workspace Restoration

**Status:** Implemented ([#41](https://github.com/fes/fesTerm/issues/41))

**Note:** By explicit decision, GUI chrome (session chips/tabs, the
Launcher/Settings surfaces, and session inspector described in
[`docs/gui-design.md`](docs/gui-design.md)) was built as a parallel track
alongside the M6 compatibility pass rather than waiting for M6 acceptance.
This did not change either milestone's completion criteria.
[ADR 0014](docs/adr/0014-window-workspace-tab-session-ownership.md) defines
the ownership model followed by SSH reconnect and workspace persistence.

The configuration vertical slice is implemented in `festerm-config` and the
application. It strictly parses and serializes
schema-versioned TOML local and SSH profile metadata, rejects unknown and
secret-bearing fields or values, validates complete replacements before
atomically accepting them, and reports content-free persistence failures. It
does not watch files; external edits apply after restart. Profiles, workspace
metadata, host trust, credential references, and interface settings autosave.
Restored workspace SSH surfaces still require explicit user action.

The GUI-independent `festerm-secret-store` foundation is implemented with
opaque UUID-v4 references and native macOS Keychain, Windows Credential
Manager, and Linux Secret Service backends. It has no insecure fallback.
Issue [#42](https://github.com/fes/fesTerm/issues/42) now covers the remaining
native secure-store usability/platform evidence; password and private-key
reference persistence and just-in-time worker resolution are implemented.

**Post-M8 follow-up:** Private-key and passphrase persistence
([ADR 0024](docs/adr/0024-native-secret-store-stored-private-keys.md)),
persistent host-key trust
([ADR 0020](docs/adr/0020-persistent-host-key-trust.md)), and a full
Profiles editor UI (create/update/delete/reorder) have since been
implemented. Named local/SSH `tmux` and Screen strategies are also exposed,
with separate opt-in automatic SSH recovery. SSH-agent authentication
(tracked separately as [#40](https://github.com/fes/fesTerm/issues/40)),
literal key-file path references, OpenSSH-config import UI, and richer
restoration presentation remain deferred.

### Outcome

fesTerm operates as a practical multi-session terminal application.

### Deliverables

- Tabbed local and SSH sessions.
- Connection and reconnect state indicators.
- Versioned TOML profiles and application configuration.
- Full-document startup validation and atomic autosave; external edits apply
  only after restart and there is no file watching.
- Workspace persistence for open tabs, order, focused tab, and window size.
- OS secure-storage references for secrets.

### Completion criteria

- Restarting the application recreates the configured workspace when restoration is enabled.
- Invalid startup configuration uses safe defaults, and failed runtime saves
  retain the active in-memory state while producing actionable diagnostics.
- Profile and workspace documents contain no secret values.

## Milestone 9 — Scrollback, Viewport Navigation, and Reflow

**Status:** In progress — ADR 0017, bounded logical primary history, borrowed
viewport projection, per-session follow/anchor state, local wheel navigation,
Shift+Page Up/Down, Ctrl+End, conditional `Jump to latest`, the thin
application-reserved overlay scrollbar, primary-screen resize reflow, a
one-shot eviction notice, and read-only history after a session exits or
disconnects, a persisted scrollback-limit setting, and selection/viewport
remapping through stable logical positions across primary reflow are
implemented.

### Outcome

Users can review bounded in-memory primary-screen history, select it, and
resize ordinary terminal output without losing its logical-line structure.

### Deliverables

- A bounded, configurable in-memory primary-screen scrollback store with a
  documented default, clear operation, and explicit memory accounting.
- Logical-line metadata that distinguishes hard line breaks from soft wraps
  while retaining cell attributes, hyperlinks, and width-two continuations.
- A viewport model that follows output when live, remains anchored when the
  user reviews history, and returns to live output predictably.
- Primary-screen resize reflow that maps the cursor, selection, and viewport
  anchor through the new physical rows.
- Explicit alternate-screen policy: no retained scrollback and rectangular
  resize semantics, so full-screen applications remain responsible for their
  own redraw after receiving the PTY resize.
- Core inspection helpers, fixture syntax, UI integration, and content-free
  diagnostics for history size, viewport state, reflow work, and limit
  eviction. No terminal text is logged.

### Design gate

Before implementation, record an ADR that fixes the logical-line model,
memory-limit units and defaults, cursor/selection/viewport mapping rules,
alternate-screen invariants, clear behavior, and response when an operation
cannot preserve an anchor. Persistent or disk-backed history is explicitly
out of scope.

Satisfied by [ADR 0017](docs/adr/0017-bounded-logical-scrollback-and-anchored-viewports.md):
logical primary history uses a strict 64 MiB-on-demand default payload budget,
stable logical anchors, whole-line eviction, primary-only reflow, and explicit
clear and fallback behavior.

### Completion criteria

- Deterministic fixtures cover hard and soft wraps, wide and combining cells,
  attributes, hyperlinks, scrolling-region output, limit eviction, clear,
  primary/alternate-screen transitions, and repeated grow/shrink reflow.
- Property or model tests establish that reflow preserves logical text and
  valid cell invariants without exceeding configured memory bounds.
- UI integration tests prove wheel/keyboard history navigation, selection,
  copy, live-output following, and resume-to-live behavior without routing
  application mouse mode events to local history.
- Controlled PTY tests prove resize reaches the child while the primary
  viewport reflows locally; reference applications include `less`, `nvim`,
  `tmux`, and a sustained-output workload.
- Benchmarks establish agreed responsiveness and memory budgets near the
  configured limit on Windows, macOS, and Linux.

## Milestone 10 — Refinement and Distribution

The persistent [keyboard editor and routing audit](docs/keyboard-shortcuts.md)
(#154) add configurable application bindings, clipboard provenance regressions,
and opt-in redacted session input diagnostics. Synthesized routing and Settings
render tests cover the implementation; native layout/menu and selected-auth-URL
qualification remain explicitly tracked rather than inferred from those tests.

The **readable context-target previews** refinement slice
([#277](https://github.com/fes/fesTerm/issues/277)) fixes stretched spacing and
wrapping in terminal path/URL menus. Acceptance requires bounded
single-line labels with useful host/root and filename context, safe display
escaping with a full tooltip/accessibility label, and unchanged Open/Copy
targets. It also excludes core-tracked wide-character wrap padding from
detected paths without trimming real filename spaces. Deterministic layout,
menu-action and live/history path regressions cover the implementation;
cross-platform native placement and readability remain in
`docs/manual-validation.md` TI-10/TI-14 and [#43](https://github.com/fes/fesTerm/issues/43).
This is a presentation/correctness milestone slice, not a change to the
selection or right-click ownership work in
[#94](https://github.com/fes/fesTerm/issues/94).

**Status:** In progress — ADR 0021, native package manifests, package/update
validation, protected platform-signing configuration, the tag-driven
draft-first GitHub release workflow, and the explicit signed-update state
machine are implemented. Signed production releases (most recently v0.1.7)
are published; end-to-end install/upgrade/uninstall and failure-path evidence
remain under [#62](https://github.com/fes/fesTerm/issues/62), now scoped to
that remaining evidence rather than to producing the first release itself.
fesTerm-owned terminfo remains under
[#27](https://github.com/fes/fesTerm/issues/27).

### Outcome

The application is installable, configurable, observable, and suitable for broader testing.

### Deliverables

- Platform packaging and updates strategy.
- Themes, keybindings, font fallback, and refined ligature controls.
- Accessibility and input-method review.
- Performance budgets based on benchmark history.
- Privacy-aware diagnostics bundle.

The deterministic terminal fallback slice is implemented: ADR 0026 pins
extended-grapheme width behavior plus owned monochrome and color emoji assets.
P0 hardening vendors the complete Unicode 15.1 emoji corpus, verifies every
fully-qualified sequence, carries reviewed Windows/Linux snapshots, and runs a
native-window emoji smoke that verifies core geometry and renderer-owned color
texture submission on every scheduled platform. Arbitrary fallback ordering,
custom font paths, and native pixel-level typography judgment remain in M10.
Emoji P1 adds a persisted Settings control for deterministic color or
monochrome presentation. It deliberately does not accept arbitrary font paths:
both modes remain repository-owned, bounded, and geometry-independent.
Emoji P2 adds deterministic cache-work budgets plus Criterion cold/warm
rendering workloads. While the visible working set fits the documented
512-key and approximately 32 MiB cache bounds, repeated visible emoji must
rasterize at most once per text-and-size key, and a fully warm frame must
perform zero rasterizations. Failed bounded rasterizations are negative-cached
instead of retried per frame; platform timing thresholds remain evidence on
representative hardware rather than noisy cross-runner correctness gates.
- Documentation for configuration, profiles, SSH, troubleshooting, and compatibility.

### Completion criteria

- Installable artifacts are produced for the target platforms.
- Interactive benchmarks remain within agreed budgets on representative hardware.
- A new user can configure local and SSH sessions without editing source code.

## Future Capability Tracks

Desktop Store distribution is planned in
[`docs/app-store-distribution-plan.md`](docs/app-store-distribution-plan.md):
Microsoft Store MSIX implementation
([#142](https://github.com/fes/fesTerm/issues/142)) and a separate Mac App Store
sandbox feasibility gate ([#143](https://github.com/fes/fesTerm/issues/143)).
Both are deferred tracks, not additional M6/M10 acceptance conditions. The direct signed
packages remain the baseline, including Developer ID/notarized macOS.

The following tracks remain intentionally outside the initial critical path. Architecture should avoid precluding them, but milestone work should not depend on them.

- Scripting and automation: the owner selected JavaScript; the joint
  [MCP/automation design](docs/automation-design.md) and
  [ADR 0065](docs/adr/0065-mcp-and-javascript-automation.md) are Proposed.
  The owner authorized staged P1-P3 implementation in
  [#501](https://github.com/fes/fesTerm/issues/501): a distinct observation-only
  MCP PR checkpoint, then confined JavaScript and explicit control. Both settings
  default off; qualification and independent reviews gate each stage.
  P4 and unsupported platform execution remain deferred. This campaign does not
  change M6/M10 acceptance criteria.
- A stable plugin or extension API.
- Detachable sessions and built-in multiplexing, especially where useful on Windows.
- Further serial refinement. The first-class UI, profile, lifecycle, worker
  backend, validation, and Linux loopback coverage are implemented; native
  Windows/macOS adapter and permission evidence remains in the manual registry.
- Native Markdown viewing has an approved post-transport, readability-first
  product design in `docs/markdown-viewer-design.md`. Implementation remains a
  future capability: it is a bounded read-only application surface with
  explicit syntax, resource, security, accessibility, local/remote ownership,
  and freshness rules—not an editor, browser, preview server, IDE, or current
  milestone dependency.
- Password-encrypted profile export/import.
- Advanced graphics protocols.
- Persistent, explicitly enabled terminal history.
- A mobile (iOS/Android) port has an exploratory, non-binding design in
  ADR 0031 (Proposed) and its companions `docs/mobile-port-plan.md`,
  `docs/mobile-layout-design.md`, and `docs/mobile-signing-and-release.md`.
  It reuses `festerm-core`/`festerm-ui-egui`, excludes local shell/PTY
  sessions and mandatory cloud sync, and requires store-mediated
  distribution instead of ADR 0021's desktop updater. The iOS Phase 1 host is
  now implemented for review under ADR 0042, with native feasibility pending.
  The owner-requested Android shared host is implemented under ADR 0073;
  native product acceptance and later phases remain gated. Phase 1 is a go/no-go gate before
  further phases, and each concrete crate/dependency change still requires
  its own ADR under the 0.1 Architecture-Stability Period.

Each future track requires the remaining design/security review appropriate to
its risk and an ADR for material architectural decisions. Serial does not need
to reopen its already-approved product and GUI contract.
