# GUI Exploration and Test Action Graph

HOST-02/03 owned framed-control fixtures exercise Lookup under the exact
generation lease: typed Busy preserves both protected checkpoints, and the same
Lookup operation ID must observe the original Running target after release
within the existing eight-second Busy-only deadline. Other refusals fail
immediately with the actual response. Lookup carries no creation issuance epoch.
The `114015f9` Ubuntu Running-assertion failure did not print its response;
controlled contention does not establish that failure's cause.

HOST-02/03 consented HOST transport recovery stays inside the same runtime
lease/run ID and original snapshot, watching revocation during acquisition,
serving and the fixed 15-second retry delay. Retire/drain the old listener
before replacement and recheck signed bundle/current native owner/account/
receipt with a fresh scoped token. Unknown or refused authority never retries;
failed per-client cleanup stays isolated while serving, but its sticky drain
uncertainty refuses listener replacement, including after repeated close.
Refusal of the optional server port notification must not disconnect an
authenticated production client: log it and keep awaiting the owned session
with its permit. Actual encrypted isolation and beyond-budget bidirectional
liveness regressions use unmodified production `VerifiedHost`; the accepting
peer/vendor extension is removed. Earlier accepting-peer passes did not cover
production-client availability. No new HOST authority or native acceptance is
implied; affected source still requires delta review.
No terminal input replay or daemon operation is introduced. See
`native-host-services.md#in-process-host-relay-recovery`. Legacy #729 is rejected
unmerged, not as fully replaced. New HOST-scoped process-crash recovery is
separately approved under [#730](https://github.com/fes/fesTerm/issues/730),
not implemented or qualified by the #692 evidence candidate `114015f9` alone;
the separately reviewed #730 source slice is composed below.
Existing native manager/older-helper, sign-in/status/recovery/uninstall,
cloud/vault and DT-05 session/lease/daemon-survival acceptance remains open under #681.

HOST-02/03/04/05 additionally have the separately approved #730 native
**single-HOST process** recovery source slice. Fresh policy4 and retained-policy
replacement5 configure native restart; Windows running-process crash/nonzero
applicability remains natively UNQUALIFIED pending genuine bounded launch/crash/explicit-Stop/
exhaustion tests, not inferred from ambiguous Microsoft descriptions (see the
linked policy contract). No Windows crash-recovery claim precedes the actual
native case. Existing2/3 keep exact policy, never automatic
migration. Managed-only typed protected failure remains product failure before
native restart-suppression exit translation. Same identity, fresh authorization,
no daemon/input operation, revoke-before-stop and Manual versus sign-in remain
mandatory. Manual launchd definitions stay outside login discovery because
KeepAlive implies RunAtLoad. Deterministic models/CLI refusal are not native
crash/login/daemon-survival acceptance; #730 qualification remains open.
Linux Manual's start limit counts explicit Starts; macOS/sign-in throttles
are not finite attempt limits. Only process-terminating panic bypasses managed
failure translation; a spawned-task panic may become Failed/native0. See
`native-host-services.md#native-host-process-recovery` and the origin-specific
history commands, neither of which grants liveness or Ready.

For the same HOST-02/03/04/05 paths, managed CLI store opening and registration
preflight share a fixed two-second typed-Busy bootstrap wait budget with
cancellation and full captured-snapshot checks. Each phase attempts its first
read even after expiry; only actual Busy permits waiting, and its original
error is retained when the wait budget ends. The later service-lease initial
admission budget is separate. Native Start, runtime reservation, first
persistence and final history writes are not retried by bootstrap. Real
lifecycle-lease source regressions do not establish the cause or resolution of
the preserved signed Linux second-Start failure; native qualification stays open.

ADR0084 Windows stopped-update design: GUI:HOST-02/GUI:HOST-03 keep Disabled
epochs and exact old/new reservations through replacement/recovery. The shared
backend must retain publisher authentication, journal-before-Create and
canonical task XML/ACL ownership; pending stop proves both tasks quiescent under
one protected-revocation deadline. Source/model evidence is not Windows PKI,
ordinary-user native service or persistent-daemon acceptance.
Publisher authentication gates update/run/commit, not local removal. Cleanup
requires the exact CleanupPending epoch and journal-owned quiescent tasks;
untrusted/missing/tampered payloads cannot prevent removal, while XML/ACL
substitution and submitted-unobserved absence cannot authorize it. Interrupted
Remove retries the same operation/resources, never creates a replacement.
The co-located `services::replacement::windows_tests` model keeps separate task
resources, verifies durable submission before Create and unchanged old active
receipt, and exercises exact retry, interrupted commit/retirement, missing
receipts, XML/ACL substitution, epoch/publisher refusal and run-lease contention.
No native endpoint or Windows acceptance is implied by these automated edges.

## Synchronized terminal recording (ADR 0077)

| Edge | From | Action | To / recovery |
| --- | --- | --- | --- |
| `REC-01` | Settings → Recording | Explicitly enable session recording (off by default), configure export folder, naming, pacing, recording-wide appearance or desktop retention, then save or discard and reload; disable during preparation or capture | Disabling cancels preparation and stops capture before persistence without deleting sources or cancelling unrelated exports; the library remains accessible. An unsaved opt-out stays off for this run, warns about restart and offers retry. Device-local settings use validated names, shared pacing and one appearance for all streams; desktop deletion defaults on, while mobile sources are retained for explicit deletion. An invalid or unavailable store is reported, not silently reset. Native picker and authorization paths remain to be qualified. |
| `REC-02` | Record terminal sessions | Review the privacy warning, choose running sessions and optionally include future user-created sessions, then start or cancel | Preparation revalidates the selected session identities, destination and live view; cancellation or failure does not start capture. History views, mismatched palettes, ambiguous colors and potentially invisible Unicode refuse admission. The current terminal screen is included, not prior scrollback, local selection overlays or input events. |
| `REC-03` | Active synchronized recording | Observe included sessions, add an eligible session or stop | Included streams share one timeline and have recording indicators. A late session begins with its visible checkpoint; closing one session does not stop the others. |
| `REC-04` | Active recording | Lock, background, suspend or encounter a capture integrity/resource failure | Capture admission closes for all streams; the source is finalized when possible or marked incomplete, without automatically resuming. Replay mismatches involving omitted pre-consent content, or a terminal/painted palette mismatch, stop before the affected event is stored. |
| `REC-05` | Completed or retained source | Preview shared duration, choose appearance, confirm export or keep the source; retry or delete from the recording library | Silent per-session MP4s share one schedule, one appearance and one new destination folder with verified `recording-appearance.json`. Unavailable selected faces fail without substitution. A recoverable incomplete source offers a clearly marked, validated-prefix export and keeps the original. Mobile recording sheets block terminal input; a new post-stop sheet starts at its heading. Changing pacing or appearance invalidates the preview, and CPU-only pacing work observes cancellation. Mobile always retains sources; desktop deletion occurs only after the complete set is published and verified, and an already-committed deletion may finish after interruption. In-flight native I/O may finish after a lifecycle interruption. Android providers may expose an incomplete folder during sequential publication. |

## Desktop pane composition (ADR 0078, issue #65)

| Edge | From | Action | To / recovery |
| --- | --- | --- | --- |
| `PANE-01` | Two live views | Combine left/right/above/below | Same live views in one bounded group; stale/capacity/minimum refusal changes neither source |
| `PANE-02` | Group | Focus a member by keyboard or primary, secondary, or middle press | One input owner; prior text/paste stays with its original owner; the targeted pane handles the gesture and its context menu, even over a sibling; unread acknowledged for that member only |
| `PANE-03` | Group | Resize/equalize/zoom | One physical-pixel dividers; terminal padding and minimum content cells preserved; underlying tree survives constrained windows |
| `PANE-04` | Group | Separate member/all | Same live views in independent chips; the remaining group and unrelated chips keep their relative positions; grouped cross-window transfer refuses |
| `PANE-05` | Pane/group | Close focused view or preflight Close group | Existing guarded single-view close; group plan binds all view/session/document identities before any teardown; cancellation preserves every member |
| `PANE-06` | Saved workspace | Capture/restore all windows | Metadata-only groups over ordinary fresh launches; no session/grant replay |
| `PANE-07` | Group chip | Details/rename | Short independent group label; member focus/unread remains explicit |
| `PANE-08` | Group / Settings | Hover handle or enter/finish Rearrange panes; toggle hover/high-contrast focus | Handles overlay unchanged padded viewports; hover defaults off for new/missing legacy settings and preserves saved choices; explicit mode works with hover disabled; no surface input while manipulating; Escape/focus loss retires transient ownership |
| `PANE-09` | Moving exact live view | Choose target then Above/Left/Swap/Right/Below or Detach | Revision-checked atomic move/exchange/detach; cross-group/standalone exchange preserves identities and four-member capacity; stale/outside drops do not mutate sources |
| `PANE-10` | Moving exact live view | Drop/click Close | Gesture retires before shared guarded close; trailing release/drag-end cannot dismiss confirmation; cancellation preserves layout and exact live source |

Local background save completion is enqueued while write admission is held,
then admission is released before the app is notified. The regression
`background_completed_save_wakes_after_releasing_write_admission` proves that
a completed save's wake does not itself cause a busy-write refusal (ADR 0047).

**Status:** Normative test-navigation companion to
[`gui-design.md`](gui-design.md)

**Scope:** Every user-observable workflow and state described by the GUI design,
including implemented, partially implemented, deferred, failure, cancellation,
undo, and return-to-known-state paths.

This document turns the GUI design into a traversable action graph. It does not
replace the product rules in `gui-design.md`, the evidence inventory in
`manual-validation.md`, or the test tiers in `ui-test-plan.md`. When wording or
behavior conflicts, `gui-design.md` is authoritative. This graph supplies the
route through those requirements and the recovery path after each probe.

For `LAUNCH-12` and `LAUNCH-20`, periodic discovery must not schedule a GUI
frame when inventory and provider errors are unchanged. Explicit refresh,
generation invalidation, and disabled-work cancellation still apply. Visible
relative-age labels refresh independently at minute scale.
Discovery test synchronization observes retirement of the specific requested
worker, including completion between inspection and update; it must not wait
for the replacement periodic worker in the same generation.

The machine-readable sessiond helper in ADR-0082 shares the registry/liveness
contracts covered alongside `LAUNCH-12`; CP-24 adds read-only capability and
metadata oracles. Remote discovery and PowerShell/enterprise application
commands are separately covered below; these paths do not change local resume
policy or implement remote PSRP attachment.

For `SET-07`, unread background output always shows a static ring-and-dot
marker with no animation repaint scheduling. There is no setting, and older
saved pulse booleans are accepted but ignored. Activation clears the marker.
Native CPU and visual evidence is
tracked by `CP-16`.

For Launcher, connection forms, Settings cards, Profiles panels, the chrome
band, status-bar frame, Inspector overlay (`INSP-01..04`), and SFTP pane/table
frames (`SFTPG-01`, `SFTPG-04`, `SFTPG-06`), Windows
DX12 CPU adapters may use the textureless fill pipeline while retaining egui's
layout, rounded geometry, borders and clipping. Hardware and unsupported
surfaces retain standard painting.
Pixel-equivalence and adapter-policy tests accompany CP-16's native evidence;
no discovery, unread-state or command-routing semantics change.
Inspector's transparent outside-click catcher remains ordinary and consumes
the first uncovered click. Small SFTP controls remain ordinary. The Port Forward
Manager (`SSH-06..08`) and SFTP collision decision (`SFTPG-03..04`) now share
the same guarded modal backdrop/frame painter. Their widgets, focus, allowed
choices, batch scope, command admission and Cancel/Escape remain live and
unchanged; a frame extending beyond the viewport keeps ordinary frame painting.
Exact full-widget framebuffer comparisons and
balanced same-executable Windows WARP draw/readback measurements justify these
routes; UI construction has a small measured absolute overhead. This is not
shipping before/after or native presentation-latency evidence, and eligibility
alone does not justify further sites. See `validation/windows-warp/README.md`.

The shared root-layer route additionally admits only large opaque untextured
rectangles with clipped coverage of at least one eighth of the root viewport,
up to sixteen per pass; small widgets/cells, other layers and unsupported
painters remain ordinary. It includes the real multiline editor background.
About (`WIN-05`), Open File (`LAUNCH-11`) and Save As (`EDIT-09`) keep the ordinary
Modal/input contract while unique owned black full-root dimming and complete
opaque shadow/frame geometry may use the same guarded painter. Pixel and
response-equivalence tests preserve fidelity; CP-16 native usability evidence
is still required, and these routes do not imply latency acceptance.

For `PROF-01` and `PROF-06`, the default local persistence provider is detected
once when the composition root creates a window, not by scanning `PATH` on
each Profiles repaint. Existing profiles and explicit provider choices are
unaffected; a new window captures a new default.

For `LAUNCH-01`, `SET-12` and `PROF-06`, Windows shell launches use ordinary
drive-directory spelling where equivalent, rather than passing canonical
`\\?\` spelling into ConPTY. Protected canonical profiles/fingerprints do not
change; paths requiring verbatim semantics remain verbatim. Actual mapped-drive
performance is separate from controlled child-cwd coverage (#733).

The same spawn-only representation applies to `HOST-02`/`HOST-03` Windows
persistent daemons. The required WMI/ConPTY fixture runs actual `cmd.exe` in a
space- and Unicode-bearing directory, checks expanded `%CD%` after caller-Job
exit, and retains canonical cwd/fingerprint/generation evidence. Verbatim-only
paths and existing authorization rules are unchanged; this is not a claim that
`cmd.exe` supports arbitrary UNC directories.

The native CPU oracle for these edges and `TERM-01` must identify the real
PID-owned application window, not winit's visible event-target tool window.
Warmup or sample input invalidates a controlled measurement; loss of window
identity, foreground activation or responsiveness fails qualification. Keep
failed samples rather than retrying until green. These are validation guards,
not changes to production scheduling or rendering.

For `TERM-01`, software-rendered terminal backgrounds may use the native
solid-color path, but text, colors, clipping, opacity and input behavior must
remain identical. `CP-17` pairs a native CPU ceiling with a minimum GUI
frame-building rate under controlled output; neither is a production frame
limit or a claim about OS presentation latency.

The Direct2D experiment also affects `TERM-01`: on supported Windows x64 WARP
targets it is the automatic eligible root-terminal path without a setting.
Unsupported-adapter cases stay on ordinary painting without a selection
warning. Input ownership, geometry, clipping, colors and
output consumption remain unchanged. A rejected native frame keeps ordinary
painting in the same frame. CP-18 tracks the remaining
native qualification; ADR-0039 accepts the bounded policy and issue #244 remains open.

For `TERM-01`, ADR 0043 introduces a non-consuming font-image identity and one
immutable per-context snapshot retained only within a 64 MiB ceiling. Capture
after tessellation includes same-frame glyphs; font deltas remain renderer-owned.
Painter teardown/replacement clears the cache and retired batches cannot refill
it. Native texture identity/equal replacement preserves pixels and upload
behavior without changing input, cadence, fallback or backend defaults. CI
explicitly runs the excluded vendored atlas mutation/clone tests as well as the
integrated snapshot/lifetime tests. This accepts neither sustained process CPU
improvement nor native-window/resource/latency qualification; #298 and CP-18
retain those evidence gates.
ADR 0043's accepted disposition covers the source-reviewed snapshot ownership
and vendoring contract only, not acceptance of the broader native renderer.
Vendor mutation tests run on all three desktop platforms; portable repository
hygiene tests reject tracked Cargo build output and protect nested vendor ignores.

`TERM-01` also has a controlled TUI performance corpus: quiet populated content,
localized status updates, streaming primary-screen output, full alternate-screen
redraws, and recorded Copilot/Vim/htop/tmux screens. The optional completed-render
replay checks pixels; the separately opt-in Windows Terminal comparison checks
matched workload delivery, font, grid, native-window identity and CPU. Neither
GUI frame counts nor offscreen timings establish physical presentation latency.
See `validation/terminal-performance/README.md` and CP-18.

Proposed ADR 0044 adds a bounded ordinary monochrome row-paint cache for issue #327.
Exact-mesh tests compare unchanged reuse, dirty content, fonts/DPI, selection
and monochrome Unicode against the cache-disabled renderer. Budget, teardown,
history/resize, clip, opacity, transforms, cursor and native fallback are covered.
Color-emoji and foreign textures are never retained. Redraw clears reuse;
font-image changes also clear glyph layouts before replay, preventing stale
galleys from being stamped with a replacement atlas identity. Atlas-content and
GPU-pixel regressions cover reset without manual invalidation.
Unshaped blank-background groups preserve exact instruction order; full-row
mutation bypasses retention with shaping both on and off, then returns to
caching when content stabilizes. Native painting, transforms, opacity and emoji retain ordinary paths. This
changes neither event-driven scheduling nor the terminal/session writer.
Issue #334's bounded cleanup shares one revision token per rebuilt presentation
update, comparing identities only at the same row position. Capture bookmarks
are created only for eligible retained rows. Batch/clone/independent-cache
identity, swapped-row exact meshes and zero full-mutation bookmarks are covered;
52 isolated unlocked native runs at `86e4274` complete CPU requalification.
The opt-in `profile_retained_grid_row_stages` measures CPU-stage cost, not GPU
presentation. Cleanup controls against the original baseline retain 13-23%
localized/Unicode savings, approximately neutral unshaped full foreground and
0.133% quiet CPU in both shaping modes. Longer shaped full foreground remains
+2.56%, adverse in all four pairs; the owner explicitly accepts this bounded
tradeoff for #328 while #334 remains open. Historical matrices and low-first-run
outliers remain preserved, with no established cause or causal before/after
speedup claim. External PR review remains required; CP-18, native input,
mixed-DPI and physical latency are not advanced by these CPU measurements.

For `TERM-01`, an all-dirty live grid may retain same-position revisions only
after a full cell-and-hyperlink equality check, with cheap rejection and
bounded long-link comparisons. Changed grids and unsupported comparison cases
keep the existing rebuild path, dirty-row notifications remain intact, and
selection and cursor invalidation remain independent. Exact-mesh tests cover
scrolling and moving regular and smart selections; this is not movable
content-row identity or native-presentation qualification.

The optional residual-CPU probe separates frozen full-application composition
from terminal preparation/drawing using completed GPU work and process-wide CPU
time. Its diagnostic mesh omissions are not valid production optimizations.
The chrome fill optimization must preserve every pixel, including fractional
DPI, clipping and translucent fallback, without changing update cadence.
`PAL-01`/`PAL-03`/`PAL-04` additionally retain exact palette frame/shadow and
opaque untextured search/selection-rectangle pixels
when eligible WARP uses the same geometry through the textureless panel shader.
Sixteen theme/height/query/DPI combinations and five fallback cases are
automated and assert real frame/fill conversion; textured/translucent candidates,
renderer reinstallation and missing-renderer fallback are covered.
Unsupported roots, transforms/viewports/adapters/formats keep ordinary painting.
This changes neither widget geometry/focus nor final-terminal copy eligibility;
native appearance, resource and presentation evidence remains under CP-18.

The owner-approved automatic host-copy and retained window-prefix policies
under ADRs 0040/0041 select both only
on Windows x64 DX12 CPU/BGRA gamma and compatible opaque-root targets.
All three production renderer/composition switches are retired and ignored.
Only exact, bounded, immutable paint signatures may reuse preceding UI pixels;
the current terminal image is still copied every frame. Texture changes,
unknown/stateful callbacks, external texture ownership, overlays and host
lifecycle changes must invalidate or decline retention without skipping
preparation or output. CP-18 compares host-copy alone against this additional
path and the shipping shader baseline, requiring actual reuse/copy counters,
current pixels and unchanged cadence. Rollout accepts the repeatable practical
CPU benefit despite shared-host noise, not precise benchmark percentages,
physical presentation latency or multi-day CPU-cause attribution.
The repository-owned balanced offscreen runner checks cross-run evidence without
making CPU percentages CI assertions. Off/on controls exist only in test probes;
native A/B/C campaigns require their historical driver/binary. Remaining
native/resource/latency follow-ups are explicit in
[#282](https://github.com/fes/fesTerm/issues/282).

The supported native path now retains immutable pixels for unchanged
presentation regions. Small updates redraw only changed regions before normal
egui-wgpu composition. Session pumping does not request an extra repaint for
output already displayed by the current frame; bounded-drain continuation and
background unread state remain independent. Pending resize deadlines re-arm
an early repaint until the debounced resize can be sent, without an idle poll.
Session availability uses egui's single-pass wake API rather than its zero-delay
two-pass widget-settling policy. Every event still requests a wake, including
events arriving during a frame. Terminal ingestion now shares a 4 ms budget
across each desktop window's sessions per update, with bounded round-robin
slices and continuation wakes when work remains. This bounds synchronous update
work per window; it is not a frame-rate cap or a physical presentation-latency
claim. The active session is no longer pumped again after painting.

For `TERM-01` and session close/stop, a backpressured local PTY reader wakes
when event space becomes available or cancellation is requested. It still
reports pressure before resumed output, and cancellation still drains the PTY
without publishing. The command queue, reservations and output byte bound
remain unchanged.

For `KEY-01` and `TERM-01`, exact Shift+Tab remains a typed modified key and
emits Backtab (`ESC[Z`) through the ordinary bounded terminal queue. Presses
and repeats encode; releases do not. Plain Tab, Ctrl+Tab session switching,
keyboard lock, foreground/read-only/IME and frozen-rectangle suppression
retain their existing ownership. Native program interpretation stays TI-02.

For `KEY-01/02`, `CHIP-01` and `SET-05`, frame-time binding reads borrow live
application preferences instead of reconstructing persistable interface settings
for every chip or input/menu check. Local edits and `WINDOW-02` committed
broadcasts take effect immediately; settings persistence, input ordering,
session pumping and unread-state semantics are unchanged. Counted one/six-session
synthetic tests prove the avoided snapshots, not native CPU improvement or
attribution of #297.

`TERM-01` now also has an opt-in, owned six-session aging discriminator.
Fresh, bounded tab/DPI/zoom churn and rebuilt GUI states use the same normalized
pixels, workload, physical size and measurement DPI. Paced non-idle phases
measure completed offscreen work; only the idle phase follows actual egui demand.
Native updated/surface pixels, repaint callbacks, completed process CPU,
retained-prefix/atlas counters and sampled process resources are kept distinct.
Public wgpu registry checkpoints and separate renderer/context teardown
observations distinguish retained handles from process residency; vacant slots
are not in-flight allocations and these counters are not total GPU bytes.
Additive short whole-owner rounds drop even the reporting instance before
held resource windows. OS-maintained lifetime commitment peaks and a final
supervisor sample preserve transient commitment missed by 500ms observations;
they are not per-phase peaks. Device-free regressions guard six-session backlog
retirement and stale clipboard completion/cancellation across generations.
Current cache sizes, temporary CPU oracle arrays and completed host submissions
stay distinct from unmeasured driver-private/queued/in-flight bytes.
`FrameDiagnostics.dirty_rows` is UI-cache work, not GPU damage. No notifier,
production cadence, terminal ownership or queue policy changes are involved.
This is not a multi-day reproducer, real persistent-shell reconnect, native
presentation measurement or attribution of WARP worker threads; #297 and
CP-18 remain open. See the performance validation guide.

For `TERM-01`, presentation cell copies keep common text inline and reuse
dirty-row/same-dimension viewport backing. Dimension changes retire old row
capacity; long-to-short replacements release heap text. Unicode, style,
hyperlinks, width-two continuations, selection, shaping runs and dirty-row
revision semantics remain unchanged. A CPU-only system-allocator oracle
measures this copy stage separately from painted-row reuse, native GPU work,
process residency and frame time.

For `TERM-01`, ADR 0081's ASCII-run overwrite preserves the existing
single-width proof, releases replaced text and hyperlinks, and applies the
current rendition. Runs touching wide cells retain the per-cell repair path.
The storage change does not alter output or selection behavior.

For `TYPE-01` and `TERM-01`, the glyph-layout cache retains its 4,096-entry
bound but retires only the least-recently-used entry on a capacity-crossing
miss. Indexed recency touches do not scan arrays or copy keys; font/atlas and
manual resets still invalidate every affected layout. Collision-safe recorded
hash/slot identity and bounded slot reuse are automated cache-work checks.
The extra bounded metadata and fuller warm-cache retention are intentional;
these tests do not assert lower total memory, native CPU or CP-18 acceptance.

For `TERM-01`, accepted ADR 0045 moves backend-owned atlas admission before
pixel capture, after tessellation includes same-frame glyph growth. Refusal
preserves ordinary shapes, retires only the current painter's snapshot and
retains observable unsupported-frame recovery. Hook revalidation prevents a
retired admission callback from acquiring or clearing replacement state.
Native texture limits and eligible zero-retention controls are unchanged;
CP-18 native resource/presentation/latency qualification remains open.

## How to use the graph

### Isolated iOS feasibility host

These edges belong only to `app/festerm-mobile` (ADR 0042), not the desktop
application or a supported mobile SSH workflow. Checkpoint: newly launched
preview with repository-owned fixtures; Reset restores terminal content.
The iOS workflow's nightly/manual isolated Simulator smoke automates install,
launch survival, first UI callback, terminate/relaunch and PNG capture for
`MOB-01`/`MOB-03`.
A successful launch observes the first-UI marker once per second during the
existing three-second startup grace and records the actual grace plus whether
the marker appeared at poll 1, 2 or 3. The prior exact-process check,
screenshot/PNG validation, second liveness check and final marker evaluation
then run unchanged; a marker first observed post-capture remains accepted.
No application/process deadline or pass/fail guard changes. A process without
the callback or one that dies still yields failed evidence. App stderr is
retained. Screenshots still require visual review; this does not qualify
gestures or background/resume.
Pre-capture liveness failure records readiness and `not-attempted`, then blocks
the screenshot exactly as before.
An in-memory readiness record is created before capture and persisted after a
controlled screenshot timeout or invalid PNG unwinds; hard job termination can
still preempt the final manifest write.
Read-only cold-service preparation (#303) runs before compilation under a
pinned toolchain. Its `prepared` receipt is not a passed `MOB-01`/`MOB-03`
application run; no failed attempt is retried, and inventory, command
deadlines for CoreSimulator application operations, ownership, capture and
cleanup guards remain unchanged.
Affected PRs retain mobile unit/dependency checks, device compilation and
Simulator app builds, including vendor-only epaint edits; they skip
CoreSimulator preparation and runtime smoke while iOS is experimental.
Nightly/manual failures retain their failed status and artifacts (#303), not
desktop merge vetoes; their `experimental-simulator-smoke` check is distinct
from the PR's `simulator-build` context. Workflow-policy and preparation/non-app-evidence
regressions are named in ADR 0042. Native feasibility gates remain open;
review an explicit runtime merge gate when mobile product support is accepted.
The mobile device descriptor requests downlevel GPU limits to accommodate the
observed Simulator Metal limit; issue #261 remains the native startup gate.

The Android host applies these same `MOB-01` through `MOB-10` actions under
ADR 0073, using Android-native input, device security and on-device speech.
For `MOB-08`, picker selection explicitly imports a private editable copy;
Save cannot overwrite the provider original. Native evidence is tracked
separately from iOS in `docs/manual-validation.md`; shared code is not platform
qualification.

`MOB-08` also covers current-revision Markdown Edit/Preview and Contents.

**November 5 workflow amendment (supersedes terminal-only dictation, review-sheet,
short-height toolbar and close-only long-press descriptions in the baseline
rows below):** `MOB-02` uses the existing preference for terminal, source and
draft fields, sharing the main custom layout and routing only local shortcuts
to local buffers. `MOB-07` is a compact same-panel composer above that keyboard,
with real PCM level, partial/final text, Resume and bounded review. Terminal
acceptance checks exact transport identity; `MOB-08` acceptance checks full
document authority/revision/selection and is one undoable edit, never save.
Draft input owns its entire frame even after Insert/Cancel. Lock cancels speech
and clears local IME. `MOB-06` Profiles contains only saved configurations;
Sessions owns Browse and all work. A common long press opens a menu, never
immediate close. Explicit terminal close explains plain disconnect versus
durable detach, not process termination. Dirty-document close offers
Save/Discard/Cancel and waits for the matching successful save receipt.
`MOB-08` has one 44-point icon toolbar, no Split, flowing soft breaks, and
independently scrollable tables/code. Native clipboard/selection handles,
audio quality, touch scrolling and accessibility remain unqualified.
Preview long press exposes Copy/Select All for the selected plain rendering
without requesting an editing keyboard; projection replacement clears selection.
Mic waits for the current local edit batch before binding/resuming. Document
Insert quarantines draft events and publishes source IME in the handoff frame.
Review text uses a 12-point horizontal / 8-point vertical inset inside its
rounded field, checked against actual painted geometry at narrow, phone and
landscape sizes with both native and custom keyboard preferences.
Switch modes after editing and confirm the same history and source selection;
open Contents and navigate a heading without changing source or terminal bytes.
Switching document views or changing the captured revision dismisses the sheet.
Check the wide Contents rail and short-height scrollable More controls, with no
Edit/Preview split at any size. One worker includes cancelled work until actual
completion; old/closed-document results cannot become current. Parser errors
offer explicit retry, and links/images/HTML grant no loading/execution authority.
Source syntax/line numbers, Find/Replace and local-copy/Save As tools remain
pending; native provider/keyboard/accessibility qualification is unchanged.
Returning to Edit restores the source focus after handling the toolbar click.
The actual wide reading viewport suppresses the compact Contents button/sheet.

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `MOB-01` | Cold → fixture | Launch, rotate/resize, select and scroll | Shared ANSI/Unicode grid paints within available area; bounded history remains readable | Reset fixture or relaunch | H, V, N, U |
| `MOB-09` | Locked → authenticating → unlocked or retry | Appropriate foreground requests owner authentication once; cancel/fail, tap Try Face ID Again or Use device passcode, interrupt with background/device lock/Lock now and deliver late replies | Opaque content/input gate; full-screen barrier never intercepts controls; explicit retries stay usable if completion is missing; fresh request-owned native context and exact callback ID; actual background retires unlock/disable, late callbacks cannot authorize replacement; cancelled system dialogs do not prompt-loop or consume grace; two distinct egui frames, not layout passes, advance the waking native-cover countdown; settings-write failure stays visible and protected; no transport ownership change | Explicit retry/passcode; genuine foreground interval; no force-quit recovery requirement | P, H, N, U; physical iPhone qualification pending |
| `MOB-10` | Any mobile screen → assistive client → same screen | Enable VoiceOver/TalkBack or run the Maestro flows; navigate tabs, open forms and menus, activate controls and type into fields and the terminal | Controls are named and operable through the platform tree; captions never shadow fields; menu items stay reachable; secret fields expose names only; terminal rows are readable unless app protection hides content | Disable the assistive client | H, N, U |
| `MOB-07` | Terminal keyboard → dictation → review → terminal | Tap the microphone icon (accessible name Mic), immediately after Left/Up/Down/Right and before Extended keys on Hold symbols or Shell row; grant permissions; Stop and review; edit and explicitly Insert, or Cancel | On-device capability and permissions precede capture; each request requires on-device recognition, without a cloud fallback. Only the latest bounded revision appears in a volatile preview. A native 45-second deadline or Stop ends audio, then waits up to 1.5 s for the final result before review. A permission alert's resign-active does not suspend live sessions or cancel dictation; a real background still does. No terminal typing while the sheet owns input. Insert revalidates the source tab and ready transport, rejects line breaks/control characters and clears modifiers before the ordinary core paste path; no Return is synthesized. Review freezes text; stale callbacks cannot replace review or cancelled drafts. Native lock/background/resignation/interruption and navigation/session changes cancel without replay. Unsupported recognition is explicit; Edit text manually is separately labelled and not speech evidence. No audio/transcript persistence or application content logging A long draft scrolls above an independent action row within the visible keyboard bounds. | Cancel; retry explicitly; unsupported platforms may test manual preview | P, H, N, U; partial |
| `MOB-08` | Authorized source → shared document views → edit/preview → save/conflict/close | Open the same source twice; edit, undo/redo across views; replace a captured selection; observe an external change; resolve explicitly and close | One canonical document and history, independent selection; remote/read-only and revoked sources refuse mutations beneath UI. Stale revision/selection/source/access/closed-view targets refuse without clamping, including captured conflict decisions. Stale refreshes requeue without restoring obsolete authority. Encoded byte/line/view/document limits refuse rather than truncate; native caret geometry is linear and cached. Dirty external changes never silently overwrite; Keep edits never writes or enables automatic overwrite. Conflict decisions stay pinned above keyboard occlusion while external review scrolls. Saves mark the point actually written; revocation gates edits during pending save. App-owned transfer/rename/delete admission excludes saves through actual publication, not UI lifetime. Last dirty view prompts from either surface and gates background input; last view cannot disappear during publication. Short-height actions remain reachable in More. Edit and Preview share content; no iOS Edit/Preview Split The dirty-close sheet reserves its action footer above keyboard occlusion. | Compare; Reload; Keep edits then explicit Save; Save local copy/Save As; reopen through Files; cancel close | P, H, N, U; partial: local source/editor/picker and conflict decisions wired; provider/keyboard qualification, Markdown/local-copy/composer tools pending |
| `MOB-02` | Fixture → input probe | Choose startup keyboard, split mode and custom-keyboard haptics in the merged Settings → Keyboard section; globe key flips built-in ↔ last terminal keyboard and More lists Built-in / Hold symbols / Shell row inline (no hover submenu); plain keyboard icon hides/shows; use modifiers, terminal-key grid, hold/drag arrows, native IME/hardware/dictation; More → Force redraw | Live picks (globe, More list) persist as the startup preference; hiding does not change it. Custom keyboard haptics default off, persist independently, and produce system-aware feedback only for app-owned keyboard presses when enabled. Terminal keyboards put the globe bottom-left beside #+= and ⊞ in the utility row; ⊞ opens Extended keys and ABC returns. The globe glyph is centered on its key. Header, accessory row, Extended keys and terminal keyboards share one bluer key palette and light-blue latched state. No underlined ABC switch key; symbols-layer ABC only returns to letters. Space stays centered and occupies over half the usable bottom-row key width; Settings → Split keyboard (Auto/Split/Full, saved) splits both terminal keyboards into edge-anchored halves of at most 420 pt when Auto sees a ≥900 pt landscape window or an Android vertical hinge, keeps each half 8 pt clear of a hinge, falls back to the full board below 240 pt halves, and places every key in exactly one half with one shared character-key width, Space in both and `'` (symbols `^`) ending the right middle row; Hide lives in the pinned utility row without an arrow. Every app-owned key (terminal keyboards, modifiers, arrows, globe/hide, accessory row, Extended keys) shows an enlarged callout while pressed, updates to emitted hold alternates and disappears on release/cancel. Both layouts retain digits, QWERTY, one-shot Ctrl/Alt/Shift and symbols; a latched modifier a key cannot carry (e.g. Shift+Return, Ctrl+Backspace) sends the plain key instead of dropping it; Hold symbols uses Gboard number-row hints plus comma→` and period→?, and #+= with the shifted number row reaches every ASCII symbol including quotes. Hold alternates fire once after 400 ms, without base on release; Input keys (characters without alternates, Space, Backspace, Return, Esc, Tab, arrows, Extended keys) emit on press and repeat at 500/80 ms, at most once/frame; only Insert acts once on release. Leaving/cancelling, multitouch, geometry/focus/lifecycle/lock changes and switching cancel holds without replay. More retains Paste/Extended keys. With an active owned Android editor epoch, unmodified printable/edit keys are claimed before IME dispatch and share the guarded Java/JNI FIFO with commits; Shift-modified printables, command chords, system keys and dead-key composition retain native dispatch. Redundant connection candidates do not retire a served editor; each closed wrapper is refused, and context changes retire the epoch. Terminal input publishes no local document or cursor snapshot; eligible terminal edits do not require retained widget focus, while form, modal, lock and privacy owners keep priority. Matching consumed releases emit no text, and focus/mode/privacy transitions retire input ownership. Forms keep native input; custom/native keyboards must be exclusive, with persistent native requests when selected, measured geometry and forwarded hardware text/deletion. Built-in microphone provides local dictation sent as text, not remote audio; clicks use the OS sound preference. Local Ctrl+Shift+C/P remain local clipboard operations. Navigation rows remain Home/Up/End/PgUp, Left/Down/Right/PgDn, Insert/Delete/Shift+Tab/Return. Force redraw changes only the view; arrow helper retains neutral/three-speed feedback, bounded placement and release-to-stop without mouse leakage; bytes are not duplicated or retained | Reset fixture; switch keyboard | P, H, N, U |
| `MOB-03` | Active → suspended → active | Background/foreground, memory warning, terminate/relaunch | No suspended redraw; iOS activation schedules a native redraw after backgrounding or a brief interruption; memory warning preserves grid and text size; process death restarts fixture honestly; active and parked Dev Tunnel attachments remain retained, input gated until one asynchronous authenticated-host ping succeeds within 8 seconds; healthy return preserves attachment/tab/client/terminal/view without negotiation; failure/timeout/unsupported checks permit one existing bounded same-generation recovery when **Reconnect automatically** is on (default), reclaiming only its own attachment; repeated notifications coalesce and cancelled/stale checks cannot affect replacements; displaced/exited/explicitly disconnected tabs stay ended; Face ID/privacy remains independent. Settings About opens Diagnostics explicitly; lifecycle counters use rows and exact observations remain behind Technical details, with Back to Settings and no runtime-policy changes. | Relaunch | P, N |
| `MOB-04` | Fixture → pinching → fixture | Pinch two terminal contacts; take over an arrow hold; reverse at limits; lift/cancel/rotate | Terminal-only zoom uses shared bounds; one coalesced scale per frame; keyboard/chrome unchanged; no arrow or mouse-report leakage; remaining contacts stay captured; an existing ordinary drag retains ownership | Lift all fingers; Reset fixture | P, H, N, U |
| `MOB-05` | Terminal ↔ Files ↔ README | Use More to switch preview categories; select both Files panes, transfer/collide; toggle Markdown Preview/Source/Contents and activate a heading; resize across tiers | Only Terminal requests persistent keyboard/gesture ownership; state survives switching; Files uses Wide horizontal, Compact Remote-top/Local-bottom and Minimal focused-pane layouts with upload moving up, download moving down and bounded synthetic transfer state; Markdown wraps and exposes navigable contents; Files/README remain prominently offline and synthetic; live SSH is labeled separately under `MOB-06` | Select Terminal or relaunch | P, H, V, U |
| `MOB-06` | Offline fixture → transient live SSH → retained disconnected history | With `live-ssh` (device packager: `--live-ssh` for preflight/build), open Connect, enter host/port/user, review host fingerprint, authenticate, type/use accessory keys, resize, disconnect or suspend; long-press a session chip or swipe a Sessions row left to close a surface; touch and hold a saved profile and drag it to reorder | Device packaging checks the selected feature graph and labels private receipts/output with mode; signing does not establish native validation. Owner-provided iOS boards guide navy/blue mobile styling, a two-line actual-host identity, labelled Host/Port/Username fields and Esc/Tab/Ctrl/Alt order; native visual/accessibility acceptance remains pending. A compact header keeps mode/Connect/More; secondary previews, reset and diagnostics are under More. Forms grow to content within 45% of measured safe space, with 44-point targets and short-view scrolling. A 0.5 s still press on a form field focuses it and pins the caret under the finger: sliding moves the caret (never a selection, even off the row), while lifting without moving opens an in-app Cut/Copy/Paste/Select All menu (Paste/Select All only for passwords) whose edits apply to that field without dropping its keyboard; a tap, drag or press elsewhere does not open or dismisses it. On iOS a focused form field's text, selection and caret geometry are published to a native `UITextInput` responder, so the system keyboard's space-bar trackpad, hardware arrows and marked text move/edit that field; its edits queue in order and replay as egui events, with secure fields reporting masked text only. Menu interaction cannot become terminal input/gestures. Explicit trust precedes password; changed keys are rejected; password input is bounded and sensitive with no undo/persistence. Shared core encodes input/replies; one app-owned terminal consumes one bounded event batch per frame even while Files/README is selected or layout retries. On iOS, transient deactivation pauses rendering and input through system alerts such as paste permission. Actual background clears unfinished SSH prompts without a UI frame; established direct SSH can resume on the same socket if it survives OS suspension. Android retains the existing teardown policy. The password sheet claims native field focus. A server that offers only keyboard-interactive can receive the password for a single hidden password prompt after host trust. Established Dev Tunnels instead follow the bounded retained-host check under MOB-03; transport retention cannot bypass app lock or input gating. One synchronous input pump coalesces bytes within the existing transport bound and original attachment/privacy epoch, flushes preceding bytes before resize, and discards pending bytes on refusal or owner change. Transport refusal retires the session without replay; resize is coalesced, but pending viewport resize is forced before input and persistent refusal reports input not sent and disconnects. DT-02 also requires fresh native Copilot initial-screen/server-local visual parity for every iOS/Android campaign case at matched grid dimensions with pixel geometry and actual query replies recorded; controller tests do not qualify that native evidence. Stale-session output cannot mutate a replacement. Connected terminal is labeled live, Files/README stay synthetic. A 0.5 s still long press on a header chip opens a Close/Cancel confirmation and never also selects the chip; swiping a Sessions row left reveals Close, which closes only that surface, while a vertical drag still scrolls. A 0.5 s still press on a saved profile lifts it to follow the finger (the list stops drag-scrolling and auto-scrolls near its edges); an insertion line marks the drop slot, and release persists the new order without opening the profile. A press that moves first scrolls instead, and reordering is unavailable while a search filters the list. Terminal keyboard/gestures yield to connection/auth controls, then retain the existing persistent input policy. Disconnected history permits local scroll/selection/Copy with transport typing/mouse/focus disabled, no terminal IME/helper or disabled key strip. A bounded bottom recovery card opens the existing fresh-shell form without replay; Cancel/validation failure retain history, and explicit Connect replaces history when its worker starts before authentication. Foreground controls still black out history interaction. Owned loopback tests cover the actual form/SSH trust/auth retry/input/reply/resize/disconnect composition on the host; synthetic host-review/auth gallery states support visual review only. Native SSH/TUI/device usability remains pending | Disconnect; More → Use offline demo; explicit new connection starts a fresh shell | P, H, N, U; partial |
| `MOB-11` | Authenticated ordinary host inventory → mobile Files → closed/reconnected | Open Files, browse/stat, download or preview a regular file, cancel/close or explicitly Reconnect | Separate Files authority; no terminal Create/Attach/End or fallback. The Files body does not scroll vertically: each entry list scrolls independently while pane toolbars, Upload/Download and the complete Transfers control remain in the visible body. Short bodies use a focused Remote/Local pane chosen from the heading and one Upload/Download/Transfers row; tight-height navigation, selected counts and Markdown Open remain in the pane menu. A read-only grant disables Upload and all remote mutations. Downloads ≤16 MiB use the shared queue, actual byte progress, retained local identity and conditional cleanup. Existing destinations offer Skip/Keep Both/fresh reviewed Replace; create and Keep Both publish without replacement, explicit Replace validates the held target and atomically publishes without preliminary unlink. Local choices require no remote write grant; preview retains its 4 MiB bound. Unknown selected sizes omit the total. An advertised initial directory changes only first navigation within the allowed location; absent metadata keeps the historical root start. An advertised, bounded and Debug-redacted physical root is view-only; old servers show Shared folder. Newly reviewed allowlists use an explicit chooser. An allowlist Start must successfully list its first folder before Files is ready. Physical labels conceal opaque selectors while immutable jobs retain their chosen location. Up stays fenced at the selected root and unsupported entries are unavailable. Lock/suspend/account/host changes fence pending disclosure and publication. A failed listing clears that pane’s stale rows and selection, keeps its error and recovery navigation, and leaves the other pane available. Inert target metadata may survive closure; ordinary reconnect requests fresh authority and never replays the foreground queue. With MOB-14 enabled, one automatic foreground Files view attempt restores exact folders using saved credentials and original trust/scope/prepared-root proof; refusal or pending unsafe operations retains explicit Reconnect. Native suspension cancels an in-progress automatic opening without waiting for a frame. HOST restoration makes at most three existing-only opens within eight seconds for typed pre-READY EOF or remote Busy; it does not retry authorization, scope or established-channel errors. A failed automatic attempt retains the original folders and transfer queue for explicit Reconnect. An eligible idle HOST Files view, opened from discovery or a saved profile, may park its socket for at most eight seconds, capped by AppLock grace, with no commands or keepalive requests while inactive. Passive focus-loss redraw preserves settled eligibility. Both renderer focus and native foreground/unlock confirmation are required before UI actions or reopen, even if the retained token retired; the original deadline is unchanged. A focused unlocked return revalidates its original target/account/local root and existing channel before reuse; expiry, lock or changed authority uses the reconnect fallback. Durable byte jobs remain independently owned by MOB-14. Opening errors retain their channel stage and safe typed cause. A refused recovery attempt stays in Files with its error and uncertain deletion result; ordinary pane notices must not hide the connection failure. Negotiated alias folders and previews stay inside the allowed union. Same-open directory access and per-row facts keep aliases and descendants read-only; unknown reparse entries remain unavailable. Strict current-parent ineligibility also marks the opened directory read-only while preserving its qualified read route; request-budget failures still abort. Runtime Start keeps its original budget and queued paths retain alias spelling. | Close or explicitly reconnect the unchanged target; Choose location… opens a fresh authenticated local chooser for the original host after failed HOST Files opening. Select the host again if its identity is missing or changed | H,P; native iOS/Android allowlist, Start and recovery pending. MOB-12 tracks mobile write qualification |
| `MOB-12` | Current writable mobile Files → upload/conflict or New folder → settled result | Select a regular Documents file, Upload, review Skip/Keep Both/Replace; create one local or remote folder; cancel or retire authority | Fresh write capability and same-scope transfer stream; existing neutral queue owns planning, progress, replacement and uncertainty. Retained no-follow local source and per-read account/path checks, no raw-path fallback. Typed retained-source refusal shows concise file-changed/unavailable guidance on mobile Upload rows; full diagnostics remain available and cleanup/unknown-publication failures retain their distinct outcome. 44-point per-pane New folder icon and compact Upload/Download row retain list height; keyboard-safe visible folder input/Create/Cancel and captured pre-pane modal bounds. A failed native keyboard-mode request shows guidance only for the matching focused folder field, separately from folder-operation errors; success or field/context loss clears the warning without retry or Create. Bounded safe folder name, exclusive local creation and current remote mkdir authority. Preserve source/other actors; no transfer replay, new Delete, profiles or durable recovery claim. A current successful opened-directory snapshot must permit mutation; alias directories disable upload and mkdir while download paths retain their original alias spelling. | Cancel, inspect uncertain results or explicitly reconnect with fresh authority | H,P; native iOS/Android write qualification pending |
| `MOB-13` | Mobile Files destination → saved profile or side-bound reviewed Delete → settled result | Save/edit/remove public Files metadata; open with fresh original-account authority; select up to eight files/folders, review and separately confirm or cancel | Legible narrow Files selector and Save/Edit in the existing More menu with host/profile title. Distinct version-2 Files profile, stable host/key/installation/principal pin without epoch or credentials; account removal retains inert reference. Remote Delete requires its separate negotiated capability and shared retained-handle endpoint; Local Delete independently uses pinned Documents and sends no RPC. Current successful listing plus side/selection/location/generation/authority fences; both sides show fresh reviewed kind/size and require complete details before confirmation; local capture/conditional restore holds native Save exclusion through settlement. Confirmed prefix and explicit unknown result with no replay. Remote alias rows and descendants cannot prepare Delete, independently of the Write/Delete grant. Local Delete remains governed by its own local review. | Cancel review, refresh untouched entries or explicitly reconnect; preserve untouched entries and unrelated actors | H,P; scoped iOS Simulator Local Delete file/empty-folder Cancel and fresh Confirm accepted. Native remote-OFF independence, Android Local Delete and broader lifecycle remain pending. Earlier remote/profile results qualify only their recorded artifact |
| `MOB-14` | Explicit mobile file transfer → background job → settled result or retained recovery | Leave Background transfers on by default or explicitly opt out; upload/download; switch apps, cancel, lock, lose connectivity or restart; inspect Transfer queue and explicitly Resume when needed | Default-on, bounded journal-owned jobs outlive Files panes; saved opt-outs remain off. Vetted remote size supplies determinate byte progress even after a size-less listing; labels use rounded KiB/MiB values. Native batch fractions use completed-file credit and per-file byte fractions. iOS scheduler invocation is acknowledged within the foreground action without waiting for a grant; finite versus continued time termination remains visible and requires explicit Resume. Native runtime is acknowledged before I/O and never grants account/root/trust authority. iOS explicit transfers may request continued processing; cold authorized recovery gets finite time only. Android uses a dataSync foreground service with actual progress and attempt-fenced Cancel. Ordinary browse, previews, destructive actions and terminals retain foreground lifetimes. Fresh channels retain original account/host/key/installation/scope/prepared-root bindings, sources and local destination parents. Private stage custody is durable before bytes. Download checkpoints advance only after data sync; a fresh held source and exact native private stage must match the recorded prefix before adoption, excess-tail truncation and appending at the durable offset. Older native I/O must drain before adoption; late writes retain their own stage admission. Lock keeps the already-durable prefix; Cancel and uncertain publication never authorize adoption. Missing or changed proof pauses for review without an automatic zero reset. Jobs without a verified offset, including uploads and legacy jobs, say Restart transfer. Publication is armed durably before FINISH/rename; unknown publication never replays or clears as success. System stop and privacy/auth/trust changes pause; explicit Cancel stays canceled. No inherited Replace/Keep Both decisions or force-stop bypass.  Finished downloads automatically retire exact local partials while freshly focused/unlocked after prior native I/O drains; a frame captured before a native privacy cut cannot re-admit foreground authority; legacy cleanup flags require bounded original-folder absence proof. Unknown files, uploads and publication uncertainty remain untouched. Clear finished captures only its original finished rows and completes after durable cleanup; pending/blocked status comes from current owner state and does not linger after a mixed queue settles. | Keep uncertain results; background-only Files Transfers opens the durable queue directly with newest jobs first and paused Resume/Cancel; a rejected Resume stays visible in the same sheet. Mixed queues retain their background queue action. Review original source/destination; explicitly resume paused work or cancel safely. Shell continuity is separate. | P,H,N; physical iOS and Android background runtime qualification pending |
| `MOB-15` | Established mobile HOST shell → inactive finite grace → same live attachment or retired transport | Switch apps and return within the native grant; otherwise use existing exact-session reconnect | At most 30 seconds in one nonrenewing episode, earlier OS expiry permitted. Committed AppLock policy is observed before native activity; immediate-lock/unknown policy permits no grace, tightening retires the current episode, and failed/pending settings cannot relax it. Only already-adopted HOST shells may retain transport. Input/sync/resize and foreground admission stop immediately; recording, pending connections and Files retain their independent cuts. Lock, protected-data loss, account removal and Close retire exact owners. No transfer grant, replacement shell, input replay or background renderer. Original account and live attachment are checked before input resumes. Settings About shows two bounded content-free episode/admission/first-stop/elapsed/attachment-resume observations; these grant no authority or resource qualification. Unsupported platforms retire immediately. | Expiry/refusal keeps existing exact-session recovery; no Create/Ensure/End | P,H,N; physical iOS channel/runtime/resource qualification pending |


For `MOB-09`, recovery errors wrap at narrow widths without covering either
action. The focused ignored `ui_gallery::capture_unlock_ui_gallery` generates
actual-widget phone, 320-point phone, short-landscape and tablet review states;
its system authentication is synthetic, never native acceptance.

Each test run starts at a named checkpoint, follows one or more edges, asserts
the edge oracle, and returns through the named recovery edge. Never depend on
the state left by an unrelated test. A driver may skip an edge only when its
capability guard is false; it records **not run: capability unavailable**, not
pass.

`MOB-08` native failure recovery never calls revert/save on a closed
`UIDocument` or reopens a used instance. Reacquire through Files; preserve the
canonical unsaved document while replacing only its native authority.
Simulator fixture coverage includes failed-revert refusal, fresh-instance
recovery/save, superseded pending failures and deferred-close lease release;
picker/provider reacquisition remains native qualification.

Edge records use this shape:

| Field | Meaning |
| --- | --- |
| ID | Stable identifier for automation, evidence, and defect reports. |
| From → To | Source and expected destination nodes. |
| Action / guard | User action and required capability or state. |
| Oracle | User-visible, semantic, terminal-grid, transport, privacy, or persistence result. |
| Return | Explicit cancel, undo, close, reset, or checkpoint-rebuild edge. |
| Layer | `P` pure/state, `H` headless UI, `V` visual, `N` native desktop, `U` human usability. |

Run an edge through every applicable invocation route. For example, “Close
session” is one semantic edge exercised from the chip close control, chip
context menu, shortcut, command palette, native menu, and failure overlay. A
route must not grow its own policy.

## JavaScript terminal programs (ADR 0088)

ADR 0088 introduces a separate own-session execution mode; it is not an
automation workflow target and does not inherit local-shell filesystem or other
tab authority. The default-off `javascript-program-dev` feature currently
exposes only repository-owned echo and async host-service programs for
implementation qualification.
The central launch is bound to the reviewed developer digest, API/capability
set and fresh worker generation. One application-owned coordinator counts
pending/live/closing programs and accounts four 128 MiB program ceilings.
Its privacy/lock fence cuts worker and queued-output delivery and is separate
from automation grants.
Packaged confinement, transactional save integration, general launch review
and native lifecycle qualification remain acceptance prerequisites.

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `JSP-01` | No program → running own-session tab | Invoke centralized developer Start or Resume while OS privacy is available and aggregate admission remains below the explicit developer count/memory cap | Exactly one reviewed save-fixture tab opens; digest, capability set, immutable launch mode and generation are exact; aggregate refusal occurs before worker spawn with the count/assessed-memory error; no shell target, automation epoch, local-file origin or terminal reply ownership is present | Close; never enroll as automation | P, H; repository-owned launch, parallel quota and authority-refusal coverage |
| `JSP-02` | Running program → ordered terminal/host-service progress | Send ordinary encoded terminal bytes or resize; await an asset, clock or bounded transactional save operation | Exact ordered bytes/results remain on one generation stream. Slots are opaque; no path, handle, picker, filesystem or network authority crosses the worker; async `main` cannot complete with unsettled calls | Cancel/close | P, H; strict protocol, runtime and confined-process tests; native keyboard/IME qualification pending |
| `JSP-03` | Running program → bounded pressure/privacy loss → stopped | Drain a full output queue, move the exact tab/window, stop, revoke privacy or force a cooperative close cut | Moving/adopting preserves the same worker/generation/writer and source-window close cannot kill it; normal close settles one bounded checkpoint then stops/reaps; privacy/revocation skips checkpoint/output, stale queued bytes and commands are suppressed, and all permits/writers release only after cleanup. An unresolved lease/reap is an explicit failure. | Reopen by explicit review; no implicit respawn | P, H, N; portable multi-window/quota/model tests; real OS lock/suspend, packaged confinement and GUI/native usability pending |
| `JSP-04` | Stopped private universe → explicitly Start or Resume | In Settings, review the exact program digest and choose Allow save data plus a 4/8/12 KiB cap; then acquire the exclusive writer through immutable Start or Resume | Storage is denied by default and namespaced by digest. Start refuses a present save; Resume refuses missing; corrupt/future/unapproved/conflict/uncertain/quota results refuse. The reader sees only usage, a platform reveal action and digest-bound Delete; Delete cannot race a live writer. Explicit schema-1 migration backs up before publication and never migrates during restore. Supervisor exit wakes cleanup without input, runtime-owned storage drops before cleanup completion, and the portable reopen fixture retains only confirmed data. Packaged crash/power-loss behavior is not yet proved. | Close; retain or explicitly delete last confirmed checkpoint | P, N; transactional/runtime/app tests implemented; native packaged crash/filesystem and actual resource measurements pending |

## Staged MCP and JavaScript automation

[ADR 0065](adr/0065-mcp-and-javascript-automation.md) and the
[automation design](automation-design.md) define the staged authority contract.
The observation-only `AUT-07` path is partial. A desktop JavaScript beta
covers `AUT-01`/`AUT-02` for one local terminal: the Settings Run review is the
native approval of the exact snapshot, parameters, terminal and scopes, reads
are broker-admitted for at most 5 minutes, and every input waits for a separate
human approval. Persistent/remote targets, MCP-invoked workflows and native
qualification remain deferred. The stdio adapter can prove possession of a
client Ed25519 key with a fresh challenge and displays its fingerprint, but
authentication alone grants no authority; clients without a key remain
connection-scoped. The fixture checkpoint `A0` is an isolated app
instance with a controlled session and no grants; workflow fixtures remain
future work. Returning to A0 revokes all test
principals/leases, stops owned workers and closes only fixture-owned sessions.
Do not construct it with personal profiles, output or credentials.

A synthetic-only `AUT-08` input-review stage displays the complete escaped
action, exact sink and every current metadata source after an explicit review
request. Cancellation, stale actions, human/IME input, terminal mode changes
and source expiry or retirement reject the staged review. Synthetic confirmation
can publish one frozen action to the controlled backend and exposes disarm; its
response is admission, refusal or unknown, not command completion. A newly
received matching action can reuse its still-live handoff only with the original
target, sources, modes, fences, expiry and shared budgets. Changed actions need
review, cancellation/disarm precede reuse, and unknown outcomes disarm without
replay. Native consent, publication and usability remain deferred.
The controller and presentation capability reports expose input only to an
explicitly selected direct-input catalog with current backend and enrollment
qualification; this is not a grant, and production remains unavailable.

Prospective scoped-creation review has only non-authorizing profile/policy
snapshot tests. Capture does not retrieve secret-store contents, but full
profile fields may be sensitive; trusted code must not blindly log or disclose
them to a worker, and redacted snapshot Debug does not sanitize those fields.
`AUT-01` and `AUT-06` do not yet include a creation review,
fresh-target binding or session-open edge; native review and launch remain gated.
Explicit ordinary-slot, legacy metadata-slot and whole-principal broker
revocations share admission, but presentation revocation, other cuts and
physical delivery are not yet uniformly fenced.

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `AUT-01` | A0 no authority → explicitly scoped invocation | Native user starts a reviewed immutable workflow or enables a paired local MCP caller; broker/grant UI prerequisite | Exact caller, bundle/parameter digests, target generations, disclosure/control scopes and expiry are shown; refusal or cancellation releases no data and admits no effects; connection/import alone grants nothing | Cancel/revoke to A0 | P, H, N, U; intake/binding, source preview, desktop beta Run approval and start refusals automated; native usability deferred |
| `AUT-02` | Scoped invocation → running/waiting → terminal run state | Qualified confined JavaScript worker and bounded broker operations; explicit writer lease for control | Direct/child effects and results obey caller intersection, recipient checks and quotas; a successful input call means admission only; failures/cancellation show unknown admitted outcomes honestly | Cancel; reap owned worker; revoke; return A0 | P, N; worker, early process entry, terminal-request encoding, local PTY and SSH reservation and a real-worker read/approved-input end-to-end test automated; native containment qualification deferred |
| `AUT-03` | Paired MCP caller → scoped observation or named workflow run | Authenticated private IPC, protocol-qualified adapter and caller grants; no raw eval | Tool/resource/list/subscription/result paths disclose only authorized data; forged/cross-client handles, replay and privileged workflow laundering refuse; lost responses cannot duplicate a run | Disconnect/revoke caller; cleanup to A0 | P, N; deferred |
| `AUT-04` | Running/waiting → interrupted/revoked | Human input/take-control, slot revocation, lock/suspend, target replacement/disconnect, caller loss, expiry or worker fault | Affected admission closes and queued old-epoch effects/data reject; OS lock, suspend and client-exit cuts follow detection, which can be delayed without a documented upper bound. Ordinary and metadata cuts preserve independently live authority in the other slot, while privacy loss and disconnect cut both; stale pending decisions are reclaimed without refunding lifetime charges; no retarget/replay/takeover/shell recreation after recovery; effects admitted before the cut are not represented as rolled back | Explicit new invocation/grant or cleanup to A0 | P, H, N, U; kernel direct-input takeover, slot revocation, local input fence and SSH attachment components, integration deferred |
| `AUT-05` | Default configuration → independent automation opt-in | Strict ordinary configuration parsing/persistence, one app-owned pair shared by Settings windows, and qualified adapters | Legacy settings are both off; either opt-in remains independent and grants no session access. Stale sibling saves/broadcasts cannot restore a successfully saved disable. Failure/unknown stops both features for the process and visibly warns disk may remain enabled; explicit retry confirms the pair without resuming only while the save gate is healthy. Busy suppresses retry; an indeterminate attempted save or poisoned gate requires reconciliation and restart. Same-pass conflicting automation actions/overflow stop and suppress approval with feedback; a saved preference does not qualify a platform | Disable/reset; retry a proven pre-attempt failure only with a healthy gate, or reconcile and restart | P, U; deterministic application/Settings regressions added; native usability and durable indeterminate-save reconciliation pending |
| `AUT-06` | No kernel authority → native-scoped run → revoked/completed | Trusted application registers exact targets and constructs native approvals | Channel/target separation, shared and ancestor budgets, source-to-control closure, minted leases, completion cuts and idempotent admission refuse stale/expanded authority. A direct-input binding fixes the target and immutable input digest/length and permits one prepared action without workflow or observation scope. An unselected MCP catalog defines bounded requests and distinct refused, admitted and unknown outcomes; the app refuses them in its observation path. A separately approved metadata slot has independent epochs and delivery liveness, shares quotas, and composes with control only through explicitly reviewed cross-slot closure. Approval does not transfer a writer; explicit human takeover cuts old control grants/runs/leases. Admitted execution outcomes remain unknown | Revoke/disconnect/expire; release leases | P; metadata, control and worker integration pending |
| `AUT-07` | MCP off → local channel → exact-target observation → revoked | Enable MCP, match the channel's public code and explicitly approve selected live attachments; optional stdio identity uses a fresh signed Ed25519 challenge; a direct connection additionally requires complete independently read peer-fingerprint entry and explicit attestation on the originating Settings window's Automation activity › sub-page | Until qualified, activation refuses. A verified key fingerprint identifies only the key and grants no authority; missing keys remain connection-scoped, while malformed/replayed proofs fail before MCP traffic. Connection alone reveals no targets; reads/waits stay bounded and channel/target-specific; MCP loss revokes its principals without destroying independently owned broker state; privacy loss globally revokes; expiry or replacement prevents queued data delivery. The dormant direct comparison is generation-bound and invalidated on stop; the bridge retains the original frame and admission through each encrypted write. Guarded closure wakes an announced direct owner after releasing admission. UI-owner destruction wakes and retires a stalled or established direct peer, without fencing effects already in flight. Neither it nor the readiness-driven owner qualifies the final recipient. JavaScript and input stay unavailable | Reject comparison, revoke/disconnect or disable MCP | P, U; Settings and separate-process simulated SDK exchange automated; native/client evidence pending |
| `AUT-08` | Native opt-in → connection-local registration → explicit current-window choice and confirmation → invalidated | Qualified private bootstrap and privacy, then a native Settings opt-in for new connections; choose and confirm one exact live local PTY on the Settings window's Automation activity › sub-page | The desktop beta opens this path on macOS, Linux and Windows as owner-accepted risk; production qualification remains open. A combined catalog reports current enrollment availability alongside refusal-only presentation without granting authority. Registration never opens a prompt or selects a target; labels and tab positions are sanitized hints, not authority. Distinct principals and identical labels cannot retarget; tracked away-and-back tab changes, moves, stale decisions/references and competing cancellation refuse. An association grants no metadata, content, control, presentation or workflow authority. A separate dormant Settings review binds one metadata grant to the exact association and attachment, refuses active control and legacy observation, and immediately invalidates cancelled review snapshots while guarded cleanup is pending. A test-qualified metadata consumer admits only that separate grant and retains original grant, run, association and attachment liveness in queued replies. A later dormant direct-input review must explicitly include every active enrollment source and bind both sides of its metadata-to-control flow | Cancel/unregister, disconnect, global privacy revocation, close, replacement or broker restart | P, H; separate-process synthetic SDK/controller, metadata routing and Settings tests; authenticated client, qualified consent/delivery, platform and usability evidence deferred |
| `AUT-09` | Separately granted enrolled target → bounded pending presentation → confirmed or refused | Exact local target, native-only grant and qualified uninterrupted activation source with admission barrier; all production sources currently unavailable | A combined catalog preserves explicit presentation refusal while reporting live enrollment availability. A queued command is not success; exact selected tab/window and native foreground produce a fresh principal-bound revision only after a real barrier. Focus/selection ABA, event gaps, privacy/human takeover and attachment changes reject old evidence. Modeled control and separate metadata reviews freeze exact sources and cross-flow before native consent, retaining guards through lease and publication; source retirement cuts affected scopes, not unrelated principals. Publication followed by barrier failure is unknown | Cancel/expire/revoke; explicit new request and handoff, never automatic reacquisition | P, H; synthetic barrier and refusal-only MCP automated, native qualification deferred |
| `AUT-10` | More actions → workflow draft/source editor → validated buffer; explicit Register → managed immutable artifact → existing review/run/status; About/CLI → Safe Mode | Native **New JavaScript Workflow** / **Open JavaScript Workflow Source…** reuse the editor and application commands on top of the shipped Settings beta intake. **Register…** is available only for a saved local workflow and copies a validated canonical snapshot into a digest-addressed private registry. It opens Settings for the existing Run review but grants nothing; normal startup restores registry metadata only. About's confirmed **Restart in Safe Mode…** and `--safe-mode` suppress JS/MCP/registry/worker/listener activation for the process without changing persisted settings or files | Authoring and registration work while execution is disabled; atomic source open, draft, picker, Save/Save As/auto-save, workspace restore and close never capture, install, execute or grant. `*.workflow.json` shows `WORKFLOW`; Validate is exact-source/revision fenced. Registry import is explicit, bounded, immutable and digest verified; Review Run loads only that managed artifact. Safe Mode preserves files/settings, resists preference toggles and normality returns only after normal restart | Esc/close editor views; Remove registry entry; Cancel/confirm Safe Mode restart; later Stop/revoke | P, H, N, U; authoring, registry persistence/metadata, Safe Mode fence and existing review bridge covered by deterministic tests; native Safe Mode/restart visual and complete execution/status qualification remain manual/deferred |
| `AUT-11` | Disarmed binding → native arming → eligible event → scoped run or explicit refusal | Separately accepted P4 typed hook schemas, arming authority and lifecycle/queue policy; post-close metadata needs its own policy | Binding/import/edit never grants; events never prompt/rearm/retarget; target revocation disarms; delivery obeys recipient checks, cumulative budgets and causal provenance; storms report gaps without recursion/replay or blocking UI | Disable/revoke; discard pending events; cleanup to A0 | P, H, N, U; deferred |
| `AUT-12` | Reviewed frozen workflow → Debug → paused/inspecting → Continue/step or terminal state | Separate P4 engine/protocol/containment, inspector-recipient and native debugger qualification | Exact-source breakpoints and inert bounded stack/variables; pause gates new effects for this run, not admitted work/terminals/children; no eval, stale/cross-run handles, grant extension or Continue after revocation; Stop remains reachable after view closure | Stop/revoke; discard inspector state; cleanup to A0 | P, H, N, U; deferred |

Windows monitor cleanup status and callback delivery alone do not qualify
admission, privacy or physical-recipient fencing; the desktop MCP beta accepts
this as residual risk.

## Known-state checkpoints

Fixtures use repository-owned identities and content. They contain no personal
clipboard data, shell profile, credentials, host, path, or terminal history.

| Node | Known state and construction | Required cleanup |
| --- | --- | --- |
| `K0 Cold` | No fesTerm process; isolated empty configuration and workspace. | Remove disposable configuration and evidence directory. |
| `K1 LauncherOnly` | One focused Launcher chip, no session, empty footer content, default preferences. | Close extra surfaces; if necessary restart from `K0`. |
| `K2 LiveLocal` | One controlled local test-child session, running, focused, at live bottom, no selection/modal/overlay. | Bounded shutdown, then return to `K1`. |
| `K3 MultiSurface` | Live local A active, live local B inactive, singleton Launcher and Settings present, single-row chips. | Close Settings/Launcher immediately; confirm-close B then A; reach `K1`. |
| `K4 MouseTui` | Controlled live session with alternate screen and terminal mouse reporting active. | Send fixture exit sequence; verify primary buffer; return `K2`. |
| `K5 HistoryLive` | Controlled live session with bounded retained primary-screen history, viewport at bottom. | `Ctrl+End`, clear selection/search, then bounded close to `K1`. |
| `K6 HistoryReadOnly` | Exited/disconnected session with retained history and no accepted input. | Close immediately; return to `K1`. |
| `K7 SshUnknownHost` | Disposable SSH fixture waiting on an unknown host-key decision. | Reject/cancel; clear fixture trust state; return to destination or `K1`. |
| `K8 SshAuth` | Fixture host accepted for this attempt; password authentication surface focused and empty. | Clear password, cancel attempt, return to destination then `K1`. |
| `K9 LiveSsh` | Connected disposable SSH fixture with known non-secret inspector facts. | Disconnect preserving history, then close to `K1`. |
| `K10 RestoreMixed` | Workspace recipe with one successful local definition, one SSH auth-required definition, and one invalid/missing definition. | Close restored surfaces and remove disposable workspace; return `K1`. |
| `K11 Narrow` | Any applicable checkpoint at `360 × 516` logical px and recorded scale; dialog/palette geometry also exercises the supported `360 × 240` short root with complete disclosures and reachable actions. | Restore `752 × 516` baseline. |
| `K12 Modal` | A specified close/paste/trust/destructive dialog open with Cancel focused. | Take its safe Cancel/Escape edge, verify zero unintended bytes/effects. |
| `K13 Serial` | Serial fixture: Linux `crates/festerm-serial/tests/socat_loopback.rs` virtual loopback, or a representative hardware adapter on macOS/Windows per `docs/native-smoke-policy.md`. | Close/release port, remove loopback or disconnect the hardware fixture, return `K1`. |
| `K14 ChangedHostKey` | Disposable SSH fixture whose persisted trust record names a different fingerprint than the one currently presented. | Cancel; restore fixture trust store to its prior single-record state; return to destination or `K1`. |

Every unexpected state has a bounded recovery ladder:

```text
cancel transient field/menu/overlay
  -> close non-session surfaces
  -> stop/disconnect live transport while preserving history when supported
  -> confirm-close remaining sessions
  -> LauncherOnly
  -> bounded app shutdown
  -> Cold
```

If a step cannot complete within its watchdog, capture sanitized state and use
bounded backend/application shutdown. Do not continue the graph from an
uncertain state.

## Global state graph

```mermaid
stateDiagram-v2
    [*] --> Cold
    Cold --> Launcher: start / no workspace
    Cold --> Restoring: start / workspace configured
    Restoring --> Sessions: independent restore results
    Restoring --> Launcher: no restorable surface

    Launcher --> LocalStarting: choose Local
    Launcher --> SshDestination: choose SSH
    Launcher --> SerialForm: choose Serial
    Launcher --> Settings: open Settings
    SshDestination --> HostKey: Continue / unknown key
    SshDestination --> Authentication: Continue / trusted key
    HostKey --> SshDestination: Reject or Cancel
    HostKey --> Authentication: Accept Once
    Authentication --> SshDestination: Escape after clearing secret
    Authentication --> Sessions: authenticated
    SerialForm --> Launcher: Back or Escape
    SerialForm --> SerialOpening: Open
    LocalStarting --> Sessions: running or failed session
    SerialOpening --> Sessions: open or failed

    Sessions --> Palette: open command palette
    Sessions --> Inspector: open inspector
    Sessions --> PortForwardManager: open Port Forward Manager
    Sessions --> Search: find in terminal [future]
    Sessions --> PasteConfirm: risky paste
    Sessions --> CloseConfirm: close live session
    Sessions --> ReadOnlyHistory: exit, disconnect, or stop
    Sessions --> FocusMode: enter focus mode
    Sessions --> Settings: open singleton Settings
    Palette --> Sessions: select session/command or Escape
    Inspector --> Sessions: Close, Escape, or consumed outside click
    PortForwardManager --> Sessions: Close, Escape, or saved action
    Search --> Sessions: Escape clears query/highlights
    PasteConfirm --> Sessions: Cancel, invalidation, or confirmed Paste
    CloseConfirm --> Sessions: Cancel or target still exists
    CloseConfirm --> Launcher: confirm final live session close
    ReadOnlyHistory --> Launcher: close final history
    FocusMode --> Sessions: explicit Exit Focus Mode
    Settings --> Sessions: close / prior session exists
    Settings --> Launcher: close / no session exists
    Sessions --> Launcher: close final surface
```

## PowerShell and enterprise workflows

The following IDs track experimental backend and desktop contracts under
ADR-0082. Headless fixtures do not establish native GUI or endpoint acceptance;
real PSRP, sign-in and tenant access remain CP-25/CP-21/CP-23.

| ID | From -> To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `PSRP-01` | Configured native client -> structured command events or explicit failure | Connect to an approved HTTPS/NTLM endpoint, execute in one persistent runspace, consume events, cancel or close. | No external remoting client or VT decoding; bounded transport/expanded values/events; cancellation tightens the pending wait and invalidates unconfirmed state; CLI display escapes controls in every stream. | Cancel the command and explicitly close; never silently recreate or claim continuity. | P,N |
| `PSRP-02` | Launcher/Profiles -> PowerShell setup -> connecting/ready or failure | Create or select a secret-free profile, resolve source policy, supply a transient or native-stored password and connect explicitly. | Experimental HTTPS/NTLM scope is visible. Native credential/file/network work stays off the UI thread. Invalid source, trust or credentials fail without downgrade; cancelled/stale completion cannot attach elsewhere. | Cancel setup or close the connection. | P,H,N,U; partial |
| `PSRP-03` | Ready PowerShell tab -> running -> ready/invalidated/closed | Run one script, inspect typed/separate streams, stop a pipeline or close its tab/window. | Bounded input, queues and retained output; no VT interpretation or unbounded formatting. Stop waits for backend outcome. Close cancels and cleans up in background; no automatic replacement runspace or false continuity. | Explicit new connection after invalidation. | P,H,N,U; partial |
| `PSRP-04` | Saved PowerShell workspace -> disconnected setup | Save/reorder/close/restart a profile-backed PowerShell tab. | Only the profile reference is restored: no network, native secret read, command, returned value, runspace state or prompted source is restored. Ask requires a fresh explicit choice. | Cancel setup or connect explicitly. | P,H,N; partial |
| `PSRP-05` | Named PowerShell configuration -> exact endpoint or failure | Choose default Windows PowerShell, PowerShell 7 or an approved custom configuration. | The requested resource URI persists through open, pipeline, receive, stop and close. Missing/denied configurations never fall back. Selection does not claim JEA permissions or interactive-host support. | Correct the configured name/permissions and start a new connection explicitly. | P,N; partial |
| `PSRP-06` | Explicit PowerShell SSH transport -> structured runspace or failure | Connect to an approved named PowerShell SSH subsystem using pinned native SSH authentication and local source policy. | No PTY, shell/exec substitution, duplicate SSH client or implicit WSMan fallback; structured streams remain separate from VT; bounded framing, cancellation and close; old profiles retain HTTPS defaults. | Correct the endpoint/trust/authentication and explicitly reconnect; no continuity claim. | P,H,N,U; partial |
| `ENTRA-01` | Configured public client -> transient token or explicit denial | Begin system-browser PKCE with an approved tenant/application and loopback redirect. | Bind loopback before browser launch; validate callback/state; bound pending sockets and HTTP; cancellation/deadline releases the attempt; no client secret, token persistence, broker claim or weaker fallback. | Cancel/drop the authorization attempt; start a new independent attempt explicitly. | P,N |
| `ENTRA-02` | Authorized Dev Center client -> bounded owned-resource inventory | Query projects and permitted current-user Dev Boxes at the configured endpoint; fetch a connection URL only as a separate authorized operation. | Token scope/lifetime stays with its client; no cross-origin redirects/continuations; bounds/cycles/errors are explicit; listing does not require connection permission; sensitive handoff URLs are not logged or auto-launched. | Cancel the operation or drop the client/token; no resource mutation to undo. | P,N |
| `RSD-01` | Pinned SSH endpoint -> current-user session inventory | Run the trusted installed helper's bounded JSON discovery using native SSH exec without a PTY. | Host key, account and source policy stay fixed; no registry mutation, terminal execution, automatic trust or replacement session. | Drop the transport; retry discovery explicitly. | P,N; backend only |
| `RSD-02` | Selected remote generation -> adopted persistent terminal or failure | Explicitly authorize takeover of the exact name/PID/creation generation and protocol/schema. | Binary snapshot/framing is separate from stderr; revalidate owned endpoint and live generation; no input/resize before adoption; transport loss detaches without killing the daemon or automatically reconnecting. | Discover and attach explicitly; no fallback to a new shell. | P,N; backend only |
| `RSD-03` | Internal command -> remote-session picker -> ordinary terminal tab; GUI entry points hidden | Pending owner approval to expose this workflow. Internal tests enter a pinned SSH destination, discover in a cancellable worker, select a generation and explicitly confirm takeover. | Launcher/New Session and other GUI invocation surfaces do not expose discovery. Endpoint/source edits invalidate inventory; stale results cannot attach elsewhere; terminal adopts the authoritative snapshot; close detaches without killing the shell; no automatic workspace restoration or reconnect. | Cancel discovery, close the picker, or detach the terminal. | P,H,N,U; partial; GUI exposure withheld |
| `ENTRA-03` | Internal command -> enterprise sign-in/discovery tab -> owned Dev Box inventory; GUI entry points hidden | Pending owner approval to expose this workflow. Internal tests enter approved public-client configuration, sign in explicitly, inspect resources or sign out. | Launcher/New Session and other GUI invocation surfaces do not expose Enterprise. Token/listener/network ownership stays off the UI thread; bounded results; account/config changes invalidate old outcomes; no token persistence, automatic connection URL launch, Windows-logon or broker claims. | Cancel, sign out or close; cleanup ownership survives the tab. | P,H,N,U; partial; GUI exposure withheld |

## A. Root, Launcher, and surface lifecycle

For interactive macOS evidence, use the
[branded development launcher](development-handoff.md#macos-interactive-development).
Its optional `--check` proves native development identity/window readiness and
Launcher-only Quit, not the complete `ROOT-01` visual oracle, live-session
teardown, or signed-package acceptance (`NP-03`/`CP-09` remain broader).

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `ROOT-01` | `K0 → K1` | Start with no workspace. | Exactly one ordinary Launcher; no wizard, promotion, telemetry prompt, disabled future transport, or blank root. Local is initially highlighted; footer footprint is stable and empty. | `ROOT-02` or quit to `K0`. | H,V,N,U |
| `ROOT-02` | `K1 → K1` | Try to close the only Launcher. | Window remains defined as Launcher; no empty content and no accidental process exit. | Already `K1`. | P,H,N |
| `ROOT-03` | `K2 → K3` | New Session by chrome, shortcut, palette, and native menu where applicable. | One singleton Launcher is created/focused at row end; active terminal remains alive and unchanged. Repeating does not duplicate it. | `ROOT-04`. | P,H,N |
| `ROOT-04` | `K3 → K2` | Escape or close the Launcher opened beside a session. | Launcher closes immediately and focus returns to the prior terminal; no terminal Escape byte. | Reopen with `ROOT-03`. | H,N |
| `ROOT-05` | `K1 → K2` or `K1 → LocalForm → K2` | Choose Local Shell by click or keyboard. With **Customize local shell before launch** disabled, launch immediately; with it enabled, optionally edit the focused form and press Start or Enter in its final field. | The default path starts the configured platform shell in the user's home directory and converts the Launcher chip in place to Starting then Running. The opt-in form defaults to that shell, offers bounded executable/directory completion, starts from keyboard or button, and dispatches typed `StartLocalSessionWithProfile`; both paths preserve position/identity with no spent Launcher. | With customization enabled, Back/Escape before Start; otherwise `CLOSE-01` then `CLOSE-04`. | P,H,N |
| `ROOT-06` | `K2 → K3` | Start Local Shell directly from the palette or its platform shortcut while a terminal is active. | A new session chip is added; active session is not replaced. | Close new session through `CLOSE-01`. | P,H,N |
| `ROOT-07` | Any nonempty state → same root class | Close the final session while Settings remains. | Settings survives and is active; no forced Launcher duplicate. | Close Settings to reach `K1`. | P,H |
| `ROOT-08` | Any last surface → `K1` | Close final Settings, Launcher, failed, exited, or disconnected surface. | Window returns to Launcher rather than blank or quit. | Already `K1`. | P,H,N |
| `ROOT-09` | Two independent processes | Launch second fesTerm instance. | Separate windows own independent sessions; no detach, cross-window drag, migration, or shared live lifecycle. Fixed native title is `fesTerm`. | Close second instance, verify first unchanged. | N,U |

## B. Launcher choices and connection forms

`LAUNCH-12` native inventory includes the Desktop host's daemon registry when
local host settings are available, as well as ordinary and legacy hosted
runtimes. Detached host-managed entries retain their exact runtime/generation
for Reattach and `LAUNCH-22` termination even after saved-profile launch
settings change. Missing host storage is read-only absence; invalid registries
remain visible discovery errors. Packaged GUI recovery remains CP-12 follow-up.

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `LAUNCH-01` | `K1 → K1/LocalForm` | Traverse the top launch-card row by keyboard and resize it through wide and narrow widths. | One row of launch cards ordered Local Shell, SSH, Dev Tunnel (when enabled), Serial, SFTP, Dev Tunnels Files (when enabled), and Markdown wraps to fewer columns as needed; the highlighted entry follows logical order, Local starts highlighted, cards expose semantic icons, title, description in roomy mode, and proceed affordance. Activating Local opens its executable/arguments/working-directory form; activating Markdown dispatches `AppCommand::OpenMarkdownWorkspace`; activating SSH/SFTP/Serial opens their in-tab forms rather than an `AppCommand`. | Back/Escape from LocalForm, return highlight to Local with Up/Home, or rebuild `K1`. | H,V,N,U |
| `LAUNCH-02` | `K1 → SshDestination` | Activate the SSH launch card. | The remote terminal matches Local's optical size; its accent globe retains two parallels and a meridian with proportional strokes at card and profile-row sizes. The SSH launcher opens on the single `user@host[:port]` notation with initial focus on that field, and a heading toggle switches to the separate Username, Host, then Port fields and back, carrying the destination across and moving focus onto whichever field now leads; exactly one notation is visible at a time. The SSH launcher, SFTP launcher and Profiles SSH/SFTP editor render the same destination pane. Both surfaces share the same initially-off durable-session control. Advanced launch accepts at most 128 validated local/remote port forwards and attaches them to the initial session; excess mappings refuse before connection without truncating the draft. No dimensions, TERM, or unsupported auth controls. | `LAUNCH-03`. | H,V,N,U |
| `LAUNCH-03` | `SshDestination → K1` | Back or Escape before connect. | No session is created; non-secret draft fields are discarded only when Launcher lifetime ends. | `LAUNCH-02`. | H,N |
| `LAUNCH-04` | `SshDestination → same` | Continue with missing/invalid host, username, port, or an over-budget initial forward list. | Destination validation stays beside its field; the forwarding count error states the 128-mapping ceiling and preserves the draft. No network attempt or modal error. | Correct the field/list or `LAUNCH-03`. | P,H,N |
| `LAUNCH-05` | `SshDestination → K7/K8` | Continue with valid fixture destination. | Work is asynchronous; unknown key goes to Host Key before credentials, known key goes to Authentication. `AppCommand::StartSshSession` carries the validated destination, authentication, and session options. | Reject/cancel through `TRUST-02` or `AUTH-03`. | P,H,N |
| `LAUNCH-06` | `K1 → SerialForm` | Activate the Serial launch card. | Same Launcher chip shows device and supported line settings with 115200/8/N/1/no-flow defaults; exact identifier remains visible. A valid Open dispatches `AppCommand::StartSerialSession`. | `SERIAL-02`. | H,V,N,U |
| `LAUNCH-07` | `K1 → PopulatedLauncher` | Provide real saved profiles and inspect the Saved Profiles panel. | The Saved Profiles and Running Sessions headings share one line, and the search text sits on it. The panel has search and sort controls, left-aligned Name/Type/Host / Path/Last Used headers, one 41 px row per profile, and no duplicate SSH/SFTP rows for one saved profile. Single-clicking a row selects it without dispatch or Last Used/order changes. Double-click or Enter dispatches the selected profile's matching `AppCommand::StartConfiguredLocalProfile`, `StartConfiguredSshProfile`, `StartConfiguredSftpProfile`, or `StartConfiguredSerialProfile` using a validated snapshot. An SSH profile exceeding 128 forwards visibly refuses before connecting, including stored-credential and direct credential-free paths, without truncating or invalidating the saved configuration. Duplicate visible names receive no fabricated suffix. | Close or launch, then rebuild `K1`. | P,H,V,U; partial |
| `LAUNCH-08` | `SshDestination → K7/K8` | Enable a durable remote session in Quick Connect, Advanced Connect, or a saved SSH profile; select tmux/screen and enter a session name. | The shared control accepts only a 1-64 byte safe name; launch attaches or creates that provider session. When persisted host trust plus a non-interactive credential let fesTerm run a best-effort remote tmux probe before launch, a newly enabled untouched draft defaults to `tmux` if detected and GNU Screen otherwise, but never overwrites an explicit provider choice. Automatic recovery is offered only while persistence is enabled and remains an explicit per-launch opt-in. Disabling persistence returns to plain-shell semantics without erasing the draft name. | Disconnect, then Resume for durable state; disable and reconnect for a fresh plain shell. | P,H,N,U; partial |
| `LAUNCH-09` | `K1 → SshDestination/GuiSftpAuth` | Activate the SFTP launch card. | The SFTP destination form reuses SSH destination validation and defaults to the graphical file manager; clearing **Use graphical file manager** launches the terminal file-transfer session. Saved SFTP profiles preserve this choice and GUI mode now follows the same host-trust ordering as SSH/text SFTP instead of requiring a pre-seeded trust record. Terminal launches dispatch `AppCommand::StartSftpSession`; GUI launches dispatch `AppCommand::OpenSftpFileManager` or follow through the GUI SFTP authentication commands. | Back/Escape to `K1`, continue through `SSH-09`, or continue through `SFTPG-01`. | P,H,N,U; partial |
| `LAUNCH-10` | `K1/K9/Inspector → GuiSftpAuth` | Activate graphical SFTP from a saved SFTP/SSH profile, the command palette, or Session Inspector. | GUI SFTP opens as its own application surface with separate close lifecycle from any shell tab, preserving Local/Remote wording even when visual pane order later swaps. Current known-host trust is resolved from configuration when the surface opens; if the host is new or changed, the launch pauses on the same trust/changed-key prompt rules used by SSH before credentials continue. Saved profiles dispatch `AppCommand::OpenConfiguredSftpFileManagerProfile` before using their opaque native-store password/private-key reference or entering a fresh credential. | Cancel back to the prior surface or continue through `SFTPG-01`. | P,H,N,U; partial |
| `LAUNCH-11` | `AnySurface → LocalFileSelection/same` | Open **Open File…** from More actions or press `Ctrl+O`/`Cmd+O` from any surface *other than a focused terminal*, then either cancel/Escape the picker or choose a regular file. | The picker reuses the SFTP file manager's local-directory browsing widget (breadcrumbs, up/home/refresh navigation, sortable columns, item icons) instead of an OS-native file dialog; every regular file can be selected because extensionless and unfamiliar names may still be text, while folders navigate. Binary or bounded-load failures are reported by the document loader. Entering a folder starts at the top; Back, Up, and ancestor breadcrumbs restore scroll only while retracing the active stack, and popped folders start at the top if entered again. Its filter remains active across folders. It opens in the directory the previous picker was browsing, or the user's home directory the first time; Home resolves through `HOME` then `USERPROFILE`, so it is the real home folder on Windows as well as Unix. The picker's filter field, breadcrumbs, column headers and rows all span the same width, and the filter field's glyph and text are centred in its box. On Windows and Linux a focused terminal keeps plain `Ctrl+O` for the program running inside it, so the chord is delivered as `0x0F` and the picker does not open; **More actions ▸ Open File…** stays available there. macOS is unaffected because `Cmd+O` is not a terminal control chord. Cancel/Escape leaves the prior surface untouched. A successful Markdown pick opens or focuses the shared local text-editor document in Preview mode and continues through `MD-02`/`EDIT-18`; other text starts in Edit. An already-open document keeps its unsaved buffer and view identity. `AppCommand::OpenMarkdownWorkspace` is the legacy command name that opens the shared picker; the selected path dispatches the appropriate local editor command. No workspace/session/transcript state is created. Short available heights reserve a usable directory listing and keep sorting available. | Cancel the picker or close the editor to restore the prior surface/`K1`. | P,H,N,U |
| `LAUNCH-12` | `K1 → K1/session` | Enable "Resume unattached local sessions from New Session" (`SET-08`), inspect Running Sessions, Refresh, and Reattach during local provider churn. | Groups are **fesTerm Native (sessiond)**, **tmux**, and **screen**, with deterministic namespaced identities, disclosure headers and eligible-entry counts. Native attached sessions are excluded; tmux/screen attached sessions remain annotated because simultaneous clients are supported. Empty groups are omitted. `AppCommand::RefreshRunningSessions` requests bounded, coalesced background discovery, also refreshed periodically while enabled; disabled/superseded work cannot restore stale rows. Reattach commands carry selected generations and attach only, preserving process/state rather than saved profiles' attach-or-create policy. A vanished/replaced selection or startup failure remains on Launcher with actionable diagnostics and refreshes inventory, without a replacement shell/error-only tab. Missing providers/no server are ordinary absence; other provider failures/timeouts are explicit. Offscreen rows avoid widget/text layout. | Refresh, toggle `SET-08` off, or rebuild `K1`; successful attachment closes/detaches through the ordinary session lifecycle. | P,H,N,U; partial |
| `LAUNCH-13` | `PopulatedLauncher → PopulatedLauncher` | Type in **Search profiles…**. | The Saved Profiles table filters by profile name, type, or host/path without dispatching an `AppCommand`; empty search shows all rows, and no matches shows the panel's empty-search message. | Clear the field or rebuild `K1`. | H,U; deferred |
| `LAUNCH-14` | `PopulatedLauncher → PopulatedLauncher` | Activate the sort-order toggle. | The toggle switches `LauncherState` between **Sorted by last used** and **Sorted by name** without dispatching an `AppCommand`. Recently-used order is the default: launched profiles sort newest first, never-launched profiles sort afterward by name, and the Last Used column shows `Never` or a coarse relative age. Selection alone never updates that timestamp or reorders the row; only starting a connection attempt does. | Toggle back or rebuild `K1`. | P,H,U; deferred |
| `LAUNCH-15` | `PopulatedLauncher → launching profile` | Open a saved-profile row menu from the `⋮` overflow control or by right-clicking the row, then choose **Connect**. | Both gestures open the same menu. Connect starts a connection attempt and records Last Used, using the same command as double-click or Enter: `AppCommand::StartConfiguredLocalProfile`, `StartConfiguredSshProfile`, `StartConfiguredSftpProfile`, or `StartConfiguredSerialProfile` for the selected profile kind. | Close the launched surface or rebuild `K1`. | P,H,N |
| `LAUNCH-16` | `PopulatedLauncher → launching crossover profile` | Open an SSH or SFTP saved-profile row menu and choose the protocol crossover entry. | SSH-profile menus include **Connect SFTP** and dispatch `AppCommand::StartConfiguredSftpProfile`; SFTP-profile menus include **Connect SSH** and dispatch `AppCommand::StartConfiguredSshProfile`. Local and serial profiles omit the crossover entry rather than disabling it. | Close the launched surface or rebuild `K1`. | P,H,N |
| `LAUNCH-17` | `PopulatedLauncher → Profiles` | Open a saved-profile row menu and choose **Edit**. | The old per-card edit icon is absent. Edit dispatches `AppCommand::OpenProfileEditor` with the selected profile identifier and focuses the singleton Profiles surface in that editor. | Close Profiles or return through profile-editor recovery. | P,H,N |
| `LAUNCH-18` | `PopulatedLauncher → Profiles` | Activate **Manage Profiles…** or **New Profile** from the Saved Profiles footer. | Manage Profiles dispatches `AppCommand::OpenProfiles`. New Profile opens a kind menu; Local Shell, SSH, SFTP, and Serial entries dispatch `AppCommand::CreateProfile` with the chosen `NewProfileKind` rather than duplicating Manage Profiles. | Close Profiles or cancel the menu to return to `K1`. | P,H,N |
| `LAUNCH-19` | `RunningSessions → RunningSessions` | Activate a provider group's disclosure header. | The group toggles its expanded/collapsed `LauncherState` flag, changes between `SectionExpanded` and `SectionCollapsed`, and preserves the provider count without dispatching an `AppCommand`. | Toggle back or rebuild `K1`. | H,V,U; deferred |
| `LAUNCH-20` | `RunningSessions → RunningSessions` | Activate the Running Sessions **Refresh** control, including rapid repeated requests. | `AppCommand::RefreshRunningSessions` invalidates the old discovery generation and coalesces work into at most one active worker plus one pending request. Provider I/O never runs during rendering. Disabled/superseded results are discarded; saved profiles/session definitions remain unchanged. | Already on Launcher; provider failures offer actionable retry diagnostics. | P,H,N |
| `LAUNCH-21` | `PopulatedLauncher → PopulatedLauncher` | Open New Session at a width that keeps both panels side by side with more saved profiles or running sessions than fit their panel. | The launch card row and both panel footers keep their positions; the profile table and the session groups scroll inside their own panels rather than scrolling the whole surface. The surface stays inset from the window's content edge. The tighter layout keeps headings/search aligned and icon actions at least 24 px across; all five card titles fit without elision in a 1000 px window in both density modes. Below the stacking width the surface scrolls as one, because neither panel then has a bounded height to scroll inside. | Already on Launcher. | P,H,N |

| `LAUNCH-22` | `RunningSessions → termination confirmation → RunningSessions` | Open a native session row's overflow or right-click menu and choose **Terminate session...**. | Both gestures dispatch `AppCommand::TerminateUnattachedSession` with the exact discovered generation. Composition-owned confirmation defaults to Cancel; Cancel/Escape do nothing. Confirmation runs one bounded helper worker outside rendering, revalidating name/PID/creation time/endpoint and still-unattached state under the registry lock. Replaced or attached sessions are refused; failures remain visible and inventory refreshes. Saved profiles and tmux/Screen sessions are unchanged. | Cancel or refresh; a terminated shell cannot be restored. | P,H,N,U; native/usability qualification pending |

## C. Local session lifecycle

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `LOCAL-01` | `K1 → LocalStarting` | Launch controlled local fixture with delayed startup. | Chip/viewport exist immediately in Starting; after threshold a restrained cancelable message may appear; early output renders; switching chips does not cancel. | Cancel through `LOCAL-02` or allow `LOCAL-03`. | P,H,N |
| `LOCAL-02` | `LocalStarting → ReadOnly/Launcher` | Activate startup Cancel. | Bounded backend stop; no hang, stray process, or input acceptance. Result follows current retained-history capability. | Close result to `K1`. | P,N |
| `LOCAL-03` | `LocalStarting → K2` | Fixture reports Running. | Stable identity remains primary; status says Running; terminal immediately owns focus and input. | `CLOSE-01`. | P,H,N |
| `LOCAL-04` | `LocalStarting → Failed` | Use nonexistent/denied fixture. | Stable chip remains Failed; concise message excludes raw path; Details opens diagnostics; Close available; no false Exited. | Close immediately to `K1`; relaunch only if real definition exists. | P,H,V,N |
| `LOCAL-05` | `K2 → K6` | Controlled child exits with zero and nonzero codes. | State is Exited, known code may appear, no fesTerm Failure claim, no auto-close, history is read-only. | Close immediately to `K1`; future Relaunch creates fresh generation. | P,H,N |

## D. SSH trust, authentication, and connection lifecycle

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `TRUST-01` | `K7 → K7` | Inspect unknown-host prompt. | Canonical host:port, algorithm, full selectable SHA-256 fingerprint; safe Reject focused; no claim host is safe and no password retained. | `TRUST-02` or `TRUST-03`. | H,V,N,U |
| `TRUST-02` | `K7 → SshDestination` | Reject, Cancel, or close pending chip. | Attempt stops; destination retains only non-secret fields; no trust record. Closing removes chip under close rules. | Retry with `LAUNCH-05` or Back to `K1`. | P,H,N |
| `TRUST-03` | `K7 → K8` | Deliberately Accept Once, or Accept and remember. | Accept Once applies only to this attempt; Accept and remember (ADR 0020) additionally persists the fingerprint non-secretly so future connections to this host skip the prompt entirely. Either way authentication starts afterward. | `AUTH-03`. | P,H,N,U |
| `TRUST-04` | `K14 → K14/SshDestination` | Fixture presents a changed trusted key. | Both expected/presented fingerprints; high severity; typed literal `yes` plus Enter to replace the trusted key and continue, or Cancel/Escape to review — no ordinary Accept Once (ADR 0020). | Cancel to destination; reset fixture trust store. | P,H,V,N,U |
| `TRUST-05` | `K7 --TRUST-03(remember)--> K9` (later reconnect) | Reconnect to a host with a remembered trust record. | Presented key matches the persisted fingerprint exactly; no prompt is shown at all, mirroring `ssh`'s own already-in-`known_hosts` behavior. | Reconnect proceeds straight to `K9`/`K8` as appropriate. | P,H,N |
| `AUTH-01` | `K8 → K8` | Choose password, private-key, or certificate authentication; choose a key file into the existing hidden field or enter text; toggle explicit Remember only for eligible saved profile/store. | Password stays masked and transient; private-key/certificate material stays transient; key-file import reads a bounded regular file in the background and preserves current fields on cancel/error/stale completion, with no automatic Connect/Save; certificate entry requires both a matching OpenSSH private key and signed `-cert.pub` text; no diagnostics/config/workspace/log retention. | Escape once clears secret. | P,H,N,privacy |
| `AUTH-02` | `K8 → K9/K8` | Enter/Connect once. | Duplicate submits blocked; auth fields clear after success or failure; malformed private keys/certificates stay on this surface with concise correction. After trust, use the server's advertised password method, with keyboard-interactive support for a single hidden password prompt. Success creates Connected terminal. | Failure: retry/cancel. Success: `SSH-02`. | P,H,N |
| `AUTH-03` | `K8 → SshDestination` | Escape with empty field, or Cancel attempt. | First Escape clears nonempty secret only; subsequent Escape returns to destination; zero auth bytes after cancel. | Back to `K1` or retry. | H,N |
| `AUTH-04` | Stored-credential states (password or private key, ADR 0024) | Create or edit an SSH/SFTP profile, then exercise available, missing, locked, unsupported, and backend-failed native store. | New profile metadata persists before its initial secret is stored; existing-profile replacements preserve rollback behavior. Only an opaque reference plus its kind persists, GUI and terminal SFTP can consume it, and failures remain actionable and non-secret; one-off form never offers persistence. | Clear disposable store and return to `K1`. | P,H,N,U,privacy |
| `SSH-01` | `K9 → K9` | Inspect normal remote session. | Generic remote icon; Connected and Remote language; destination details absent from permanent chrome but sourced in Inspector. Rename never changes destination. | Close Inspector, restore terminal focus. | H,V,N |
| `SSH-02` | `K9 → K6` | Disconnect via Inspector. | Continuous incoming SSH output cannot reset the control deadline or defer shutdown until an idle gap; transport closes, chip/history survive read-only, no Paste/typing/mouse or focus reporting even with stale DEC reporting modes; local pointer selection/wheel remain available. | Reconnect if capability exists or close to `K1`. | P,H,N |
| `SSH-03` | Disconnected → Reconnecting | Activate Reconnect beside Open Diagnostics in the viewport overlay, or the Inspector's explicit Reconnect/Resume action (ADR 0018: plain SSH sessions never reconnect automatically). | Both surfaces dispatch the same application command. Same chip/identity; previous-connection pending input is discarded and keyboard focus returns to the terminal. Internal bounded retry/backoff (`festerm-ssh::ReconnectPolicy`) is not user-visible as a distinct attempt/delay and has no separate cancel action yet; Close Session remains the only way to abandon a reconnect in progress. | Allow success (`SSH-04`) or exhaustion (`SSH-05`). | P,H,V,N,U; partial |
| `SSH-04` | Reconnecting → K9 | Fixture reconnect succeeds. | New transport generation, modes reset, old history sealed with UI-owned noncopyable/nonsearchable boundary; current input targets only new generation; fesTerm never describes the new shell as restoring prior remote process state. | Disconnect/close; rebuild `K9`. | P,H,N; deferred boundary |
| `SSH-05` | Reconnecting → Disconnected | Bounded retries are exhausted. | No empty generation boundary; Details and Reconnect/Close actions only. | Reconnect again or close. | P,H |
| `SSH-06` | `K9 → PortForwardManager` | Open the live Port Forward Manager by shortcut or command palette. | The overlay is session-scoped, blocks terminal input while open, and lists both saved-profile and live-ephemeral forwards with direction, bind, destination, source, and current active/failed state. It states the shared 128-entry limit; pending additions also reserve slots. Unchanged queries do not republish the list, blocked delivery retains the latest snapshot, and removing an earlier row preserves another binding's widget identity. | Close or Escape to return to `K9`. | P,H,N,U; target |
| `SSH-07` | `PortForwardManager → PortForwardManager` | Add a validated local or remote forward with the loopback bind default left unchanged or deliberately widened. | The requested forward is applied only to the current live session; success makes it usable immediately, failure is surfaced per-mapping without claiming the whole SSH shell failed, and reconnect never silently reuses the mapping. Profile, pending, active and failed mappings share 128 slots. A full inventory visibly refuses the new request before bind/listener creation and preserves the draft; it never automatically evicts active or failed rows. Full/closed command refusal releases the reservation. | Remove an existing row with `SSH-08`, then retry; or disconnect/close the session. | P,H,N,U; target |
| `SSH-08` | `PortForwardManager → PortForwardManager` | Remove an active or failed live forward. | The live list updates, new connections stop using the removed bind, and the slot becomes reusable after its forwarding owner stops. Remaining rows preserve order/identity; saved-profile metadata remains unchanged. Stale queued removals cannot affect a replacement transport, and queued local/remote connections cannot use a removed-and-readded mapping's new destination, and reconnect still starts with no active forward state unless a fresh saved-profile launch reapplies it. | Re-add with `SSH-07`, or close the overlay with `SSH-06`. | P,H,N,U; target |
| `SSH-09` | `SshDestination/K7/K8 → K2/K6` | Complete SFTP trust/authentication, then run text-mode SFTP commands including `pwd`, `lcd`, `ls`, `get`, `put`, and `quit`; exercise long input refusal and recovery. | Host-key verification and credentials follow the same ordering as SSH. The connected tab reuses the ordinary terminal transcript surface, formats SFTP command results as sourced text, keeps current remote/local directories factual, and closes cleanly on `quit`/`exit`. An unfinished command is limited to 256 KiB of bytes: excess input refuses the whole line through newline/Ctrl+C without executing a prefix or fragment; a nonfatal, content-free notice survives frontend backpressure, and the next command starts fresh. Submit/cancel/refusal release line storage; UTF-8 backspace removes the complete or unfinished final scalar with bounded lookback. Owner shutdown interrupts stalled commands without consuming queued input; cleanup and channel close share a two-second grace, followed by runtime retirement that does not wait for outstanding blocking I/O. Current local/remote APIs cannot prove race-free deletion, so partial output is preserved and reported without following replaced ancestors or deleting replacement leaves. Saved workspace SFTP tabs restore only as authentication-required placeholders, never as silently reconnected live sessions. | End a refused line or use Ctrl+C, then enter a new command; disconnect/close to Launcher, or restore and authenticate again; inspect reported partial paths before manual cleanup or retry. | P,H,N,U; target |

## D2. GUI SFTP file manager lifecycle

For `SFTPG-02/03/08`, the shared backend admits every remote-derived local
basename, including selected file and directory roots, before joining it to
the requested directory and checks immediate-child containment. Unsafe names
fail visibly before any collision, enumeration or destination write; no partial
cleanup is needed and unrelated queued work remains usable. Exact requested
local paths retain their semantics. Text-mode `get` (`SSH-09`) uses the same
check for default/existing-directory targets. See
[remote-to-local name admission](sftp-ui-design.md#remote-to-local-name-admission).

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `SFTPG-01` | `GuiSftpAuth → GuiSftpReady` | Authenticate a GUI SFTP destination with a fresh password/private key or a saved profile's opaque native-store credential; when the presented host key is new or changed, resolve the inline trust prompt first, then browse either pane. | Host trust is resolved before GUI SFTP sends or loads credentials, matching SSH/text SFTP ordering. A first-seen host offers Reject / Accept Once / Accept and Remember; a changed key requires the deliberate changed-key warning flow; one accepted fingerprint is reused across the paired browsing and transfer-worker SSH connections so one launch does not double-prompt. Pane headers reserve state/connection actions before truncating long host identities; full identities remain available on hover. Long breadcrumbs stay inside a horizontally scrolling toolbar row; their text cannot overlap the filter or file actions, and empty-background double-click still edits the full path. Two panes keep independent sort/filter/selection state, directories render factual Name/Size/Modified/Type metadata, folders sort before files by default, and the configured pane order swaps visuals only. Entering a folder starts at the top; Back, Up, and ancestor breadcrumbs restore scroll only while retracing the active stack, while re-entered popped folders start at the top. Filters remain active across navigation. A refused remote command leaves path/history/scroll/loading unchanged, and navigation recovers when admission becomes available. Selection footers show bytes only for complete known sizes from the current non-stale snapshot without overflow; otherwise they keep the count only. | Navigate, refresh, change folders, or close without affecting any sibling shell tab. | P,H,N,U; partial |
| `SFTPG-02` | `GuiSftpReady → GuiSftpReady/TransferDrawer` | Queue uploads or downloads from the center rail while the remote side is connected and the destination is writable. | Transfers are delegated to `SftpTransferManager`; admitted batches, queued items, recursive plans, and command/event queues have explicit bounds. Enumeration and retained/collision-paused plans share 65,536 owned items and a 64-MiB conservative metadata allowance per worker; row/unit/capacity reservations follow actual ownership, new planning fails visibly without stealing another plan, and progress/resume/cancel releases admission for Retry. Keep Both resolution uses its admitted suffix/requeue envelope rather than requesting new path credit after earlier commits. Local collection is admitted incrementally; remote planning uses one decoded protocol page at a time over the same subsystem, not an eager whole-directory result, and refuses eight consecutive no-progress pages. Indexed snapshot updates retain unchanged request allocations. Ordinary browsing, protocol-private decode, other request/event/view storage and total RSS are outside that allowance. The GUI bridge holds at most 64 commands and 128 events; frontend polls and worker transfer-event batches process at most 64 events per invocation, requesting another repaint for remaining frontend work. Batches above the existing 256-item ceiling are refused before bridge retention. Successful backend admission creates queued rows before collision or terminal events; refused admission creates no rows. Skip and pre-copy failures remain visible without ItemStarted. Header Cancel is one ordered bulk command through both bridges: full admission refuses the whole action visibly, one free slot permits retry, and later queued work is unaffected. Only adjacent same-batch/same-transfer progress is folded; critical barriers remain ordered. Saturation/planning-limit failures are visible without disconnecting browsing. The drawer keeps the latest 128 finished records by completion order, including failures, without evicting ongoing/collision-paused work; retired records have visible cumulative accounting and indexed lookup. The padded drawer and percent/byte progress bars remain within the available viewport width; headings wrap and contrasting fills track the actual progress fractions. Rows scroll within 240 logical pixels, without claiming virtualization. Canceling one item or batch does not halt unrelated queued work. History rows reserve state width before wrapping paths, with a stacked fallback in narrow space; paths and state stay disjoint within drawer padding. | Clear successful/skipped/canceled rows, retry retained failures, or close; older finished rows retire automatically. | P,H,N,U; partial |
| `SFTPG-03` | `TransferDrawer → CollisionModal` | A queued item encounters an existing destination entry. | Modal/backdrop collision UI presents source/destination facts, focuses Skip initially, offers only backend-supported decisions, exposes explicit Skip all/Replace all for compatible remaining conflicts in the current batch, derives Local/Remote source and destination labels from the captured paths, and resolves via the transfer manager before any overwrite occurs. Admission metadata precedes a pre-start collision, so its row can become paused and then enter skipped/canceled history without ItemStarted. Full/closed command admission reports refusal without dismissing an unadmitted decision; active collision-paused rows cannot be evicted by finished-history retirement, and header bulk Cancel includes all preceding paused work in one admitted command. | Choose single-item Replace/Skip/Keep Both/Merge folders or batch Skip all/Replace all where allowed, or cancel to leave the item paused. | P,H,N,U; partial |
| `SFTPG-04` | `GuiSftpReady → GuiSftpStale` | Remote connection drops after at least one successful listing. | Last known remote listing remains visible but read-only, status pairs text with color, transfers disable with explanation, and reconnect affordance stays on the remote identity line. A full/closed reconnect command is refused without changing connection/spinner state; native disconnect/recovery qualification remains deferred. | Reconnect or close the GUI SFTP surface. | P,H,N,U; deferred |
| `SFTPG-05` | `GuiSftpReady → EditorPreview/Viewer/Error (MD-02/MD-03)` | Double-click a `.md`/`.markdown` file in either pane. | A local file opens or focuses its shared editor document in Preview mode; a remote file is fetched in memory over the already-authenticated SFTP session, bounded the same as the local loader, and opened in the standalone viewer without ever touching local disk. Re-opening the same remote file refreshes its existing tab instead of duplicating it. A fetch failure surfaces a dismissible banner naming the file; the panes and connection state are unaffected. Full/closed command admission reports refusal without replacing a previously admitted pending Markdown request. | Dismiss the error banner, or close the opened document surface to return to `GuiSftpReady`. | P,H,N,U; partial |
| `SFTPG-06` | `GuiSftpReady → GuiSftpReady/TransferDrawer` | Drag selected item(s) from one pane and drop them on the other; separately, drag files in from Finder/Explorer. | An in-pane drag carries an `egui` drag-and-drop payload naming only its source pane; dropping it on the *other* pane's frame reuses `queue_transfer`'s existing selection-based enqueue, so a drag enqueues exactly what the toolbar/rail buttons would for the same selection, and dropping back on its own pane is a no-op. An external OS file drop uploads into the remote pane's current directory when the connection is ready and the destination is writable; the same drop over the local pane (or anywhere the connection/writability gate fails) is rejected with a factual transient notice and never silently retargeted. Full/closed GUI commands and oversized batches return failure rather than a successful item count. Dragging a remote item *out* to the OS (Finder/Explorer/Desktop) is not implemented -- `egui`/`eframe` has no native OS drag-source primitive as of the pinned version -- so remote-to-external export still requires an explicit download via the transfer buttons. | Continue browsing/transferring normally; a rejected external drop leaves both panes unaffected. | P,H,N,U; partial |
| `SFTPG-07` | `GuiSftpReady → GuiSftpReady` | Right-click one or more selected items in the local pane. | A context menu offers a single platform-named action ("Reveal in Finder" / "Show in File Explorer" / "Open Containing Folder") that shells out to the OS file manager focused on the right-clicked item, or the first selected item when several are selected; the remote pane never offers this action, since a remote path has no local filesystem location to reveal. | Dismiss the menu without acting, or choose the action to hand off to the OS. | P,H,N,U; partial |
| `SFTPG-08` | `GuiSftpAuth/Ready/Stale/TransferDrawer → sibling surface/Launcher` | Close the GUI SFTP tab or its owning window, including a paused connect/trust prompt, stalled browse/read, or active copy/replace. | Owner cancellation preempts ready work and full queues, rejects pending trust, and retires the connect task and dedicated transport runtime. Transfer cleanup gets at most two seconds; exact owned local output is removed before publication using the platform retained-handle boundary (Unix additionally requires a freshly trusted parent); uncertain local/remote partial output is preserved and reported. Unprovable Unix parents, substituted leaves and hostile same-user/root POSIX races remain outside automatic cleanup. Preserved-output notices are separate from collision/cancellation state, so late conflicts still offer Replace, Skip and Keep Both. An interrupted destructive replace preserves recovery output and reports uncertain commit state. Cleanup failures reach the current owning window after tab close through a bounded application notice queue, or content-free durable diagnostics when delivery is unavailable. A cleanup request does not establish completion after final process exit; already-sent server operations may finish. Sibling shells are unaffected. | A fresh launch authenticates again; inspect reported temporary/destination paths before manual cleanup or retrying an uncertain replacement. | P,H,N,U; partial |
| `SFTPG-09` | `GuiSftpReady/Stale → DirectoryCreateReview → GuiSftpReady/Stale` | Choose New directory on Local or Remote. | A name dialog captures side, endpoint, displayed parent and connection scope. Portable single-child admission and explicit Create enqueue one bounded worker action, without overwrite or recursive creation. Changed scope refuses confirmation; full/closed admission retains the dialog. Local actions remain available while Remote awaits retry. Only the still-current captured parent refreshes on completion. | Cancel without effects; correct the name, refresh/review a changed folder, or inspect a visible failure before a new attempt. | P,H,N,U; partial |
| `SFTPG-10` | `GuiSftpReady/Stale → DeleteReview → GuiSftpReady/Stale` | Select files, links or empty folders and choose Delete. | Permanent confirmation displays exact captured paths and side/endpoint, with Cancel initially focused. Selection/folder/connection changes refuse confirmation; queued actions retain their original connection scope. Non-recursive leaf deletion uses no-follow metadata and refuses observed changes; files/links and empty folders only, no trash or undo. Each mutation is attempted once; partial/uncertain failure reports confirmed removals and requires refresh/review, with no automatic replay or reconnect. | Cancel is inert; after failure or uncertainty refresh and explicitly review remaining targets. | P,H,N,U; partial |
| `SFTPG-11` | `Startup/Launcher/GuiSftp → InterruptedUploadsReview → prior surface` | Start with unresolved GUI upload reports, or choose Review interrupted uploads in the command palette; inspect/copy a report or explicitly acknowledge it. | Before exclusive OPEN and publication effects, the dedicated GUI upload session checkpoints an app-private bounded report with the actual verified endpoint fingerprint and exact paths. Failed checkpoints prevent those effects; cancellation/crash retains uncertainty. Startup/review performs no network work. Closing notices retains reports. Acknowledgement confirms only local removal and refuses active owners. Post-publication retirement failure preserves Completed and separately reports the bookkeeping problem. Explicit Inspect remote location reloads the inactive report and uses only the selected connected normal SFTP tab with the exact endpoint/accepted key/current generation; one read opens the recorded parent without retry/authentication. Missing authority keeps the report visible with connect-normally guidance; changed/stale completions cannot navigate. Inspection never removes the report or authorizes remote deletion/resume/replay. | Copy paths before acknowledgement; leave the report for later review, or correct unavailable storage without assuming an empty catalog. | P,H,N,U,privacy; partial |

## D2a. Desktop Dev Tunnels Files

| Edge | Transition | Action | Invariant | Recovery | Evidence |
| --- | --- | --- | --- | --- | --- |
| `DTFILES-01` | Launcher/Profiles → FilesConnecting/Ready/Refused | Choose Dev Tunnels Files, select an account/host through normal discovery, save metadata or explicitly connect | Saving grants nothing. Foreground privacy-before-vault preparation and fresh ordinary Files proof precede I/O. Synchronous native preparation runs on a blocking worker; tab close remains responsive, the real job retains its admission charge until completion, and cancelled late preparation cannot reach host resolution. Advertised Start in initializes the first snapshot inside the allowed location; unadvertised peers keep `/`, and unavailable starts refuse without creating folders or changing grants. No Control inventory, daemon, terminal, legacy or SFTP fallback. Advertised physical-root metadata is view-only, ephemeral and Debug-redacted; breadcrumb destinations/editor stay virtual, Up is disabled at root, and older peers show Shared folder. An authenticated missing-folder reply keeps explicit navigation available while the previous snapshot stays stale and blocks new mutations until a successful listing. Transport, authority and cleanup failures retain disconnected recovery. Two channels pin the same host/installation/lifecycle scope; each keeps idle liveness independently and previews reuse browsing. Negotiated read_links is confined to authenticated v4 allowlist streams; default alias Start shares the original command deadline and cancellation scope, without fallback. | Choose/review the current account or host; explicit reconnect | P,H; native/provider, GUI/accessibility and usability pending |
| `DTFILES-02` | FilesReady → TransferQueue/ReplacementReview/Uncertain | Browse, upload/download, create a folder, or preview supported text | Existing bounded queue/planner owns progress/collision/cancel. One admitted remote replacement review retains its exact read handle before the dialog through BeginUpload; other candidates park without allocating handles or spinning. Rooted atomic publication never uses remote delete/rename. Keep Both is create-only; a new collision needs review. Unknown finish is terminal with no Retry/replay. Write permission alone grants no remote delete; reviewed deletion has its separate DTFILES-04 gate. Rename and permission changes remain unavailable. Negotiated alias rows bind the listed link to the exact opened parent and expected leaf form. Opened-directory and row facts gate mutations; alias descendants are read-only, server-unsupported Host Files remote rows show Unavailable with a neutral icon and cannot open, preview, Delete or enter any transfer queue (including mixed selections); generic SFTP Other retains its existing semantics. Queued paths keep alias spelling. The directory advisory conservatively reports strict parent qualification or held-identity failure without denying otherwise qualified reads; cancellation and resource limits remain fatal. | Skip/Keep Both/cancel; inspect an uncertain outcome before new work | P,H; native publication/cleanup and usability pending |
| `DTFILES-03` | FilesReady/Queued → Disconnected → explicit new connection | Close, retire an account/privacy scope, or restore workspace | No credential or transport restore, automatic mutation/reconnect, stale review/handle reuse or late disclosure. Idle transfer liveness failure cancels/drains its existing child lifetime without replay. The first finite connection-failure classification survives secondary tab cancellation; unknown cancellation origin stays unknown. Child lifetime isolates siblings/global account. Owner-drop result observation is bounded and conservative; retained history never claims unobserved completion | Restore disconnected; explicitly review/connect | P,H; native lifecycle/GUI evidence pending |

| `DTFILES-04` | FilesReady → PreparingDelete → ExactDeleteReview → Confirmed/Stopped/Unknown | Select up to 8 regular files or empty folders; review then explicitly confirm permanent deletion | Separate default-off protected delete permission requires write and Disabled-only foreground consent. Unchanged base greeting plus explicit Open3/ReadyV3 capabilities; no fallback. Worker retains exact object/parent handles before any dialog. All-or-no-dialog admission; Cancel closes reviews. One-shot sequential deletion stops at first refusal or unknown; late account-retired review metadata never opens a dialog. Deleting links, rename/chmod and recursive deletion remain unavailable. Alias paths and descendants cannot enter remote Delete review; a readable handle cannot authorize replacement after same-inode path cutover. | Inspect unknown target; refresh and explicitly review untouched entries. No automatic retry/replay | P,H; native Windows/macOS/Linux operation, packaged consent/UI/accessibility and usability pending |
| `DTFILES-05` | FilesFailed/Disconnected → explicit fresh opening → local location chooser/Refused | Choose location… in a HOST Files failed view | Fresh foreground authentication pins the original account/host/key/installation/principal before location metadata and checks current guards. The chooser waits for explicit location selection before folder operations. Missing Start or a failed first allowlist listing fails default opening. Legacy metadata absence and authority or malformed-metadata errors refuse. The preference is ephemeral; SFTP has no action | Choose an available location after authentication. Missing or changed identity requires normal host selection | P,H; native Desktop/iOS/Android recovery pending |

## D3. Proposed direct Dev Tunnels sessions

[ADR 0053](adr/0053-separate-dev-tunnels-session-bridge.md) defines the separate
bridge. The [experimental subset](dev-tunnels-experiment.md) uses explicit
peer profiles and advanced CLI-to-GUI activation, GitHub-provisioned scoped tokens and one configured
existing generation. Attach/detach and actionable disconnect are implemented
with partial deterministic evidence; real-service/native qualification remains
pending. Native sign-in/name discovery use the SDK-published service GitHub App;
live qualification remains open under #429;
inventory/create/takeover/terminate remain unavailable.
Publication and broader qualification remain gated on standalone usage
rights in ADR 0053; the owner authorized the bounded integration tests below.
An owner-authorized isolated service-application diagnostic subsequently
passed GitHub account verification and account/existing-tunnel metadata
HTTP 200 with both header forms; see [#429 evidence](https://github.com/fes/fesTerm/issues/429#issuecomment-6527525291).
It requested no connect token and did not change product registration.
That diagnostic alone promotes no edge. The subsequent integrated macOS/Pi
fixture passed native sign-in, one-click clipboard/browser delivery,
account/host approval, scoped-token discovery and actual terminal input/output.
A task-private native-store check passed real secretless refresh, renewed-pair
save/reload, account reverification and fresh scoped-token discovery with the
same host binding. The owner confirmed saved-profile reconnect after desktop
restart without another GitHub sign-in. DT-07 remains partial for expiry/
revocation, two accounts, other native platforms and keyboard/accessibility;
standalone usage rights remain unresolved.

Explicit host installers are a separate operator-side setup action: a new
private tunnel/marked virtual port and uniquely named local daemon, with an
explicitly approved per-user service or controlled foreground mode. They
never add a remote create RPC or run during GUI startup.
Linux/macOS first setup preflights existing service-directory ancestors before
sign-in/provisioning, with named permission failures and no implicit permission
repair or directory creation. Registration rechecks the unchanged trust policy.
All supported hosts also preflight access to the per-user service manager
before cloud mutation, without registering a probe or elevating setup.
Windows helpers explicitly embed `asInvoker` to prevent setup-filename
installer-detection elevation; ordinary-user/token checks remain mandatory.
Release artifacts/signing/clean-machine qualification remain prerequisites.
The earlier macOS/Pi scoped-token GUI fixture passed independently. The former
fesTerm-owned registration's HTTP 401 is historical failed evidence, not the
result of the integrated service-application flow.

Dev Tunnel follows SSH in the creation/type order and uses its own tunnel mark
with unchanged terminal-body sizing. Editor/import cards and native sign-in
use shared action styling; narrow card actions wrap without clipping. Geometry
and widget tests do not promote native theme/scale/accessibility acceptance.

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `TUNNEL-01` | Launcher/profile/setup → authenticated remote destination | Select Dev Tunnel Name/Tunnel and a shared account (or Save and Connect to sign in as part of saving); the editor shows a single action row — **Save**, **Save and Connect**, **Cancel** — with a **Back** control beside the heading and **Advanced** directly above the row; Advanced retains trusted metadata and scoped-token input. | Profiles share a GitHub account by key (`[[accounts]]`) while each keeps its own connect credential and host pin; immutable launch pins; no global login/token slot, CLI/VS Code client dependency or plaintext persistence; SDK-published service application, remaining live acceptance gate #429. Managed-host storage validates every ancestor, admitting the exact Windows servicing SID only for ancestors; final objects remain current-user-only. Windows host setup uses the daemon's PowerShell-preferring shell discovery and starts in the user's home directory when available. Its service uses a signed windowless launcher, preserving interactive installer output; existing hosts switch only by explicit owned-task upgrade. | **Save** persists through the composition root and returns to the profile list only after the write succeeds, keeping the exact draft and an actionable error on failure; it never connects, signs in or closes the window. **Cancel**/**Back** discard staged edits without saving or connecting. Cancel leaves existing sessions untouched. | P,H,N; partial |
| `TUNNEL-02` | Authorized destination → live remote terminal | Attach the one configured existing exact generation. Create/takeover are unavailable. | Atomic daemon admission refuses occupied/replaced targets; bounded validated recovery is adopted before live output and replies remain daemon-owned. A measured viewport precedes subsequent input: Desktop buffers behind a refused resize; mobile forces the pending resize or reports input not sent and disconnects without replay. DT-02 requires fresh actual Copilot parity with the server-local reference across all 24 Desktop/iOS/Android campaign cases at matched grid size, recorded pixel geometry and actual terminal environment/query observations; CPU/replay coverage remains separate. | Detach via `TUNNEL-03`. | P,H,N; partial |
| `TUNNEL-03` | Live/disconnected remote terminal → detached/reopened | Close attachment or explicitly reopen the same selected target with current metadata/token. | Disconnect/bridge restart does not terminate the daemon-owned shell; no input replay, automatic takeover or changed-target substitution; remote links grant no client-local reads. A *lost* (not displaced) attachment of a profile with **Reconnect automatically** (default on) reattaches once when the tab is activated or the window regains focus, presenting the tab's client id without takeover, so it only reclaims that tab's own stale attachment; an in-use session is left for an explicit Reconnect (ADR 0057 amendment). On mobile the terminal header holds the session chips (friendly profile names) with per-chip green/amber/red connection dots, instead of a title, duplicate status row or raw tunnel ID; recovery remains in the reconnect banner. | Explicit reopen or close view. | P,H,N; partial |
| `TUNNEL-04` | Exported session → terminated | Explicitly confirm supported termination of the exact selected generation. | Stale identity/ownership changes refuse; cancellation, EOF and tab close never imply termination; uncertain outcomes reconcile without blind retry. | Refresh bounded inventory. | P,H,N; deferred |
| `TUNNEL-05` | Connecting/live/disconnected → credential/setup recovery | Token is rejected/expired, host changes, relay is lost or the exported daemon disappears; operator deliberately verifies setup and reopens. | Content-free actionable status and no weaker ACL/anonymous fallback. The worker watches the exact daemon lease independently of relay health and withdraws a dead target. Default recovery retains the same generation. ADR 0066's explicit host opt-in permits a new default shell only after instrumented unexpected daemon loss, with a persisted three-start/ten-minute budget and exact launch reservation; deliberate exit/stop, unknown evidence, changed identity and uncertain creation refuse. The tunnel/account/key stay fixed; no automatic cloud provisioning, client takeover, input replay or cross-generation automatic reattach. Updated helpers are required; signed/native recovery and expiry/revocation qualification remain open. | Explicit reconnect to a replacement generation or operator repair after refusal. | P,H,N; partial |
| `TUNNEL-06` | Remote terminal → remote text/Markdown snapshot | Deliberately open a detected path or explicit OSC 8 file target through the originating SSH/SFTP or Dev Tunnel filesystem capability. | Shared resolver/dispatch; source-relative file:///localhost; provider/endpoint/profile/session-generation-bound reads and adoption; native path semantics, bounded regular-file content and no client-local/OS/shell fallback. | Close snapshot or return to source; stale/missing capability refuses. | P,H,N,security; partial |
| `TUNNEL-07` | Settings GitHub accounts / explicit connection sign-in → verified account | Explicit Sign in, Add account or Sign in again obtains a code, then attempts native copy and browser opening once. Report independent actual outcomes; retain the code, Copy again, Open browser and Cancel. SDK-published service application is included by default. | Mobile AppLock Inactive notifications preserve HOST/export/recording invalidation while pausing sign-in; actual content/device lock cancels it. Mobile native background pauses new token-poll admission while retaining the same challenge and provider expiry; foreground resumes once. Delayed UI suspension reconciliation repeats transport invalidation without pausing sign-in again. Lock/Cancel invalidate the captured generation, checked after profile-store admission before a credential write and again before successful result publication; native vault IO never blocks privacy cancellation. Cancelled ready or completed results are rejected on consumption before clipboard/browser effects or connection continuation. No in-flight request is replayed. Fixed device URL, bounded interval-respecting polls, no OAuth permission scopes, /user numeric identity verification, no CLI/client secret/borrowed credentials. Paint never repeats platform attempts. Reauthentication must match the selected numeric account. V2 vault credentials bind application and numeric account; cancellation or stale credentials discard unpublished results before platform effects. | Retry copy/browser explicitly or cancel; draft and original-operation intent remain intact. Native clipboard/browser delivery remains separately qualified. Private identity HTTP warnings contain fixed stage/cause/status only; browser grant is not client credential success. | P,H,N,security; partial |
| `TUNNEL-08` | Verified account → trusted bridge → attach | Resolve the named tunnel with connect-only scope; approve account/host fingerprint before read-only discovery. | Exactly one marked bridge port/host (label or exact description), pinned encrypted endpoint, bounded versioned discovery without daemon admission/IPC paths; changed identity needs Cancel-default confirmation. | Cancel preserves all daemon sessions. | P,H,N,security; partial |
| `TUNNEL-09` | Bound saved profile → refreshed native credential | Explicit Connect may refresh expired device-issued credentials without a client secret. | Account revalidation and serialized atomic native-store replacement before further lookup; identity and connect references remain profile-independent; stale completion refuses; no repeated sign-ins/input replay or mutation of live bindings. | Cancel connection; interrupted/failed rotation requires explicit reauthentication. | P,H,N,security; partial |
| `TUNNEL-10` | Dev Tunnel editor → public setup preview → new profile | Paste bounded versioned setup JSON; validate tunnel/endpoint/generation and preview its host fingerprint; explicitly create profile. | No tokens/credential bindings or client-local paths in imported data, no silent overwrite, network, sign-in or host approval; authenticate separately through existing flow. | Cancel discards staged import without changing profiles or clipboard. | P,H,N,security; partial |
| `TUNNEL-11` | Dev Tunnel editor → GitHub device sign-in → owned bridge tunnels → new profile | Show each tunnel's friendly description before its immutable locator. On iOS, select a stored GitHub account or add another without signing out; switching accounts clears the draft target and old discovery, while saved profiles retain their bindings. Pick one to fill the locator/account and, if profile name is blank, seed the profile name with the friendly description; the user may edit it before saving. iOS bounds the seeded name to its profile-name limit. Rename updates the tunnel description (desktop and iOS); delete remains explicitly confirmed. Optional setting extends the owned tunnel's expiry on sign-in/connect. | Same fixed device flow as `TUNNEL-07`; listing is filtered to tunnels with the fesTerm bridge port, active hosts first, account re-confirmed after listing. Saved tunnels are marked but remain pickable. Extension is opt-in (default off, 30 days, 1-365), owner-only and best effort. | Close the dialog; nothing is created. | P,H,N,security; partial |
| `TUNNEL-12` | New Session → my running Dev Tunnels → connect once | Opt-in `show_running_dev_tunnels`: New Session lists the first account's running bridge tunnels with no saved profile; Connect attaches once using that account's stored sign-in. | Off by default; lists with the account's stored credential (no prompt), cached for 60 s, refreshed with Running Sessions Refresh; read-only listing, saved tunnels excluded, failures show nothing. Connecting saves no profile and no credential (`TUNNEL-14`); it follows the `TUNNEL-08` host-trust flow, so the host fingerprint is confirmed on every connect. | Leave New Session; turn the setting off to clear the list. | P,H,N,security; partial |
| `TUNNEL-13` | Command palette or Dev Tunnel editor → Set up a Dev Tunnel host → reviewed script | Choose **Dev Tunnel: Set up a host…** in the palette or **Set up a host…** in the Dev Tunnel editor; pick a platform, enter an optional friendly name for a new host, toggle take-over (default on), "Upgrade an existing host" (default off) and, on Linux, dependency installation; **Copy command**, **View script** or **Copy script**. | The panel shows the version-pinned install command (`--friendly-name`/`-FriendlyName` when provided; `--no-takeover`/`-NoTakeover` when take-over is off; `--upgrade`/`-Upgrade` when upgrade is on). The copied command verifies downloaded installer bytes against a SHA-256 pinned from the embedded script before execution; failed downloads or mismatches refuse. View script opens the exact embedded installer as a read-only untitled editor tab (reused if already open); the app runs or writes nothing. | Back returns to the profile list; close the script tab. | P,H,N,security |
| `TUNNEL-14` | New Session → Dev Tunnel card → explicit legacy single-session disclosure → connect once or save | Choose the legacy single-session flow; pick a GitHub account (**Add GitHub account** signs in), pick a running tunnel or type a name/id, keep **Allow takeover of an attached session** (default on) and **Save as profile** (default off, reveals a name seeded from a picked tunnel's friendly description), then Connect (Enter submits, Esc/Back cancels). The seeded name remains editable. The primary host/session workflow is `HOST-01`. | Connect is ephemeral: an in-memory profile, the account's stored sign-in reused (or a one-off device sign-in that is discarded when none), host fingerprint confirmed each time, no profile, credential, recent or pin written. Takeover off sends `takeover: false` in the hello, so a held session is refused instead of displaced; the host's own setting still applies. With **Save as profile** the named profile is saved and connected through the normal `TUNNEL-07`/`TUNNEL-08` flow. Existing legacy profiles remain compatible; their editor is explicitly **Legacy single-session Dev Tunnel**, separate from the new host-based profile editor. | Cancel returns to the launcher; nothing is created. | P,H,N,security; partial |
| `TUNNEL-15` | Local native persistent profile -> consented detached host | Explicitly enable **Expose via Dev Tunnel**, select the account (`TUNNEL-17`), then Save. Save may start the configured command without opening a tab; a live legacy session is retained and hosting is deferred until the user ends it and reopens the profile. | Prepared/config/Requested transaction; dedicated private runtime without repairing legacy ACLs; exact argv/cwd/name and one-shot reservation. No session is stopped automatically. The gate clears only on successful new-generation binding, never authorization, startup or Retry. No file/observation grant; updates preserve account, key and target. Details require readiness. | Failed save retains draft. Explicit local open may finish deferral after the legacy generation ends; restoration attaches existing only. Missing/foreign consent retains ordinary local use without cloud authority; unknown state refuses duplication. Retry cannot renew shell consent or recreate a cloud object. | P,H,N,security; partial |
| `TUNNEL-16` | Hosted profile or locally owned cloud entry -> revoked exposure and owned cleanup | Disable and Save, remove native persistence, delete the profile, or confirm deletion of its locally owned cloud entry. | Protected revocation precedes config write and wins even on save failure; stop only exact owned relay images, then delete only the verified recorded cloud identity/account. Never terminate the daemon, sweep cloud prefixes, clear global credentials or resurrect from stale config. | Pending local inventory survives profile deletion with foreground sign-in/Retry; uncertainty retains records and refuses destructive guesses. A fresh explicit enable creates new consent, not authority to discard an uncertain old reservation. | P,H,N,security; partial |
| `TUNNEL-17` | Local exposure checkbox -> verified host GitHub account | Checking the checkbox immediately opens the account chooser, before Save. Select the compatible verified CLI account or explicitly connect through the browser. | Bounded read-only desktop/default-script inventory; unknown entries refuse. New browser login is unavailable while any known binding needs its account; recovery checks all known accounts. Older custom-state script hosts cannot be inventoried and the sign-in warning discloses possible interruption. Exclusive account/canonical-installer leases fence login; preparation holds the shared lease. Five-minute single-use tab/request/profile receipt gates Save; protected initial reservation pins and reverifies the numeric identity. No credentials enter configuration. | Cancel unchecks exposure and creates no grant/shell/cloud object; completed official CLI authentication may remain, as disclosed. Stale, expired or changed-editor replies cannot enable exposure. No automatic logout or startup browser prompt. | P,H,N,security; partial |

Mobile `HOST-01`/`HOST-02` and `TUNNEL-09` share the selected-account refresh
lease. Foreground privacy and the full account snapshot fence native reads;
verified removal of refresh authority precedes exchange, and same-account
replacement readback precedes use. Uncertain exchange/publication cannot rearm
or replay the old pair; no automatic device sign-in or account fallback occurs.

For `TUNNEL-15`, the tagged app-to-helper request preserves numeric session
generations through `u64::MAX` exactly; larger or malformed generations are
refused before host setup. Stored targets retain the full `u128` range.
This compatibility boundary does not create HOST authority. Under `HOST-02`,
creation and sign-in startup checkbox edits invalidate prior confirmation;
only a fresh explicit review sends the selected settings to the host worker.
Neither checkbox shares a session or approves an owner key.
Ordinary profile saves also refuse a name already used by an
enabled host and retain the editor draft. Builds without hosting support show
an error rather than opening a hosted profile in the default runtime. Delayed
opens preserve newly entered drafts, report failures on the originating
surface and reconcile a bound target even after navigation or attachment failure.
An occupied hosted profile offers explicit **Take over session...** with
Cancel focused; it revalidates the profile, consent and exact generation and
warns that the current local/remote client will disconnect. It never starts a
replacement. Running Sessions offers the same confirmation for its selected
generation. Older daemons without generation-aware admission must be accessed
or ended with a compatible fesTerm version.

For `TUNNEL-15`/`TUNNEL-16`, interrupted staging is retryable: executable
permissions precede atomic publication, and a cached CLI's mode is repaired only
after pin verification. An absent service-registration directory does not block
cleanup when the exact native service is also absent; unsafe paths and unknown
or foreign loaded state still refuse. Deterministic regressions cover missing
directories, unsafe/symlink ancestors, executable-mode recovery and tampered
CLI refusal; native DT-08 acceptance remains separate.
Standalone setup/upgrade/repair rejects desktop-origin installations before
mutation; desktop fresh-shell consent remains with the profile coordinator.
`standalone_repair_refuses_desktop_records_before_any_mutation` checks both
repair modes without changing the saved installation or creating a repair journal.
`detached_native_start_once_preserves_local_attachment` uses only private
fixtures with policy-compliant ancestors, including on hosted Windows runners;
the test does not weaken permissions or qualify DT-08 real-service behavior.

The host-only filesystem extension for `TUNNEL-01`, `TUNNEL-03` and `TUNNEL-05`
is defined by ADR 0067 and `docs/dev-tunnel-files-protocol.md`: explicit rooted
read/write grants, same-host enable/reconfigure/revoke, independent bounded file
streams and no reconnect replay. The existing Settings edit/review/confirm
commands carry default-off rooted file consent; the foreground review names
the exact folder/write mode and Disabled-only changes reserve one exact-snapshot
Desktop Enable ticket. Cancellation/stale scope cannot silently apply a grant.
Unsupported signed helpers fail closed before setup/replacement effects; client
browsing/recursive-transfer UI and native DT-07 evidence are separate work.

ADR 0071 adds explicit CLI-only dead-session repair to those host setup and
recovery edges. It verifies account/key/host authority, stops only owned
workers, and journals one new shell generation without changing tunnel/key or
grants. A live target and uncertain duplicate creation refuse. Upgrade alone
and automatic recovery keep their existing rules; clients reconnect explicitly.
On Windows a standalone repair utility validates the selected stored/release
worker before checkpoint/stop, not an unused worker beside itself. Normal
setup/upgrade retains the current-executable bundle preflight.

ADR 0070 and `docs/remote-observation-protocol.md` extend those same host
edges with independent read-only roots, identity/revision-checked offset reads,
bounded native watches and non-authorizing daemon generation correlation.
Omitted consent is preserved; explicit revocation stops owned observation
workers before the revised policy becomes runnable. Observation reuses the
exact authenticated connection and retires on expiry/disconnect/replacement,
without terminal admission or reconnect replay. Per-caller/root MCP disclosure
is a separate stacked native-enrollment/broker slice, not implied by hosting.
Native DT-05/07 and external-controller qualification remain open.

## D3. Local source address selection

| ID | From -> to | Action / stimulus | Required oracle | Reverse / recovery | Evidence |
| --- | --- | --- | --- | --- | --- |
| `NET-01` | SSH/SFTP profile or session setup -> configured connection | Leave Automatic selected or enter/select a fixed local source IP; use the equivalent native PSRP endpoint option. | Automatic preserves OS selection. Explicit source binds every outer transport socket before connect, retains hostname trust/TLS identity, rejects unsupported addresses, and never falls back unbound. Port-forward listener/target policy is separate. | Edit the future connection's source or explicitly select Automatic. | P,H,N; partial |
| `NET-02` | Ask profile -> source chooser -> connection or unchanged tab | Launch an Ask profile, refresh available addresses, choose a source or Automatic explicitly, or cancel. | No connection before selection; adapter labels identify addresses only. Choice is bound to the originating request; closing/switching cannot retarget it. Cancel makes no connection. A new session asks again; the resolved choice is not silently persisted. | Cancel and relaunch the profile. | P,H,N,U; partial |
| `NET-03` | Bound SSH/SFTP session -> retry/reconnect/related SFTP | Retry authentication, reconnect after loss, or open SFTP/transfer connections from the session; remove the selected address or edit the saved profile. | Every new outer connection retains the session's resolved source. An unavailable source fails visibly without automatic fallback; saved profile edits do not alter existing sessions. Source selection is not DNS, adapter or VPN-only enforcement. | Restore the source or explicitly start a new connection with another choice. | P,H,N; partial |

## E. Serial lifecycle

Serial session creation is implemented. Linux virtual-loopback automation now covers the cross-connected open/byte path, while macOS and Windows still require representative hardware per `docs/native-smoke-policy.md` and `CP-04`.

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `SERIAL-01` | SerialForm → Opening | Select discovered/exact device, edit supported line settings, Open. | Asynchronous exclusive acquisition; no probe bytes; chip says Opening. | Cancel/close releases attempt. | P,H,N,U |
| `SERIAL-02` | SerialForm → K1 | Back/Escape. | No port acquired; no chip duplication; draft discarded with Launcher. | Reenter through `LAUNCH-06`. | H,N |
| `SERIAL-03` | Opening → `K13` | Loopback or representative adapter opens. | Status says Open, never Connected; inspector shows exact applied settings and only reliable hardware facts. | `SERIAL-05`. | P,H,N |
| `SERIAL-04` | Opening → Failed/Edit | Busy, missing, unsupported, or permission-denied fixture. | Concise cause; Details plus Edit/Back/Close as applicable; raw OS detail bounded; no ownership leak. | Edit/retry or close to `K1`. | P,H,N,U |
| `SERIAL-05` | `K13 → K6` | Close Port via Inspector. | Device released; history read-only; reopening uses the same configured identifier only as a fresh session, without claiming the same live hardware state. | Reopen or close to `K1`. | P,H,N |
| `SERIAL-06` | `K13 → K13` | Type, paste, search, select, resize renderer, and loop back bytes. | Common terminal contracts hold; no peer-grid resize claim or implicit echo/newline translation. | Clear transient UI; retain/close session. | P,H,N |

## F. Chips, identity, switching, overflow, and rename

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `CHIP-01` | `K3 → K3` | Activate chips by click and Next/Previous. | One active chip, active surface focused, state persists per session; logical order is predictable independent of wrap. | Reactivate A. | P,H,N |
| `CHIP-02` | `K3 → K3` | Emit changing/untrusted OSC titles. | Stable primary identity never changes; sanitized bounded one-line secondary follows precedence and coalescing; OS title remains `fesTerm`. | Restore fixture title or restart. | P,H,V,security |
| `CHIP-03` | `K3 → Rename` | Double-click session primary label; also open Rename via inactive-chip context menu. | Double-click activates target first; inline field does not resize chip; current user name selected; no maximize/terminal gesture; Copy/Cut/Paste remain widget-owned without terminal delivery; intentional global bindings retain precedence. | `CHIP-04` or `CHIP-05`. | H,N |
| `CHIP-04` | Rename → `K3` | Enter or valid focus loss. | Sanitized nonempty bounded explicit logical-view alias commits; empty/sanitized-empty edits cancel, while nonempty validation rejection shows a bounded content-free app notice and changes/saves nothing. Reusable profile, provider attachment identity, dynamic title and terminal content/input unchanged; other current views remain independent even when they share a native backend; target terminal regains focus. | `CHIP-12` or rename back to fixture name. | P,H,N |
| `CHIP-05` | Rename → `K3` | Escape, whitespace-only commit, or invalid focus loss. | Prior name restored; Escape never reaches terminal; inactive target is not spuriously activated by context-menu route. | Reenter Rename. | H,N |
| `CHIP-06` | `K3 → K3` | Drag reorder and Move left/right menu actions. | Same session objects/state; groups move as units and remain contiguous after pane swaps; live sibling preview; edge-inapplicable menu items absent; background title drag not triggered. | Apply inverse move/reorder to canonical A,B,Launcher,Settings order. | P,H,N,U |
| `CHIP-07` | ManySessions → same | Progressively narrow a single row; wheel/trackpad row; activate first/middle/last hidden chip. | Focused chip retains natural width while inactive chips water-fill toward a 72 px floor; Search then Inspector collapse before scrolling; scrolling begins only below the exact focused-plus-minimum budget, retains compact widths, keeps New Session fixed, and reveals the active chip fully. Bottom outlines and vertical baselines remain intact at both chip densities; trailing controls never overlap; palette—not overflow—is the searchable switcher. | Close extras; return `K3`. | H,V,N,U |
| `CHIP-08` | `K3 → Wrapped` | Settings: Wrap to multiple rows. | Complete 34 px rows resize terminal honestly; ordering unchanged; no overlay/fragmentation. | Select Single scrolling row. | P,H,V,N,U |
| `CHIP-09` | Long/duplicate identities | Supply long, path-like, duplicate labels/titles. | Reduction order is secondary removal, width reduction, stable ellipsis; full sanitized accessible name/hover; no numeric suffix invention. | Restore fixture names. | H,V,N,accessibility |
| `CHIP-10` | Any chip state | Inspect visual/accessibility anatomy. | 16 px type identity and separate state badge target; active close only; state conveyed beyond color; neutral chip surfaces and documented active contrast. | No mutation. | H,V,N,U |
| `CHIP-11` | `K3 → compact K3 → K3` | In Settings, turn **Show session details in chips** off, then on. | All chips change together between `34` px two-line and `28` px single-line geometry; stable identity/type/state/active Close and width range remain; each transition causes one coherent terminal resize and no title/profile mutation. | Restore the default on value. | P,H,V,N,U; target |
| `CHIP-12` | Aliased session → default | Choose **Use default name** from an active or inactive aliased session's context menu. | Typed reset clears only this logical view's override and its associated verified native seed when present; other current views retain their aliases. It does not save today's default as another alias or activate an inactive target. Saved defaults omit the menu item; a failed reset keeps it available until removal commits. Profile/provider and terminal input/content remain unchanged; viable prior focus returns. | Rename the same view again. | P,H,N,U; qualification pending |
| `CHIP-13` | Aliased session → saved/restored/reattached | Rename/reset, move between windows, restart with opted-in isolated workspace metadata, authenticate restored SSH/SFTP, reconnect, and open a fresh native Running Sessions view without workspace restore. | Saved frontend aliases survive backend recreation/auth/retry/movement. A new native view may receive an exact PID/creation-generation/endpoint seed; recycled generations do not inherit old seeds. Registry broadcasts never override existing views or saved tab aliases. One atomic centralized save preserves other fields; actual failure is visible and does not broadcast unsaved metadata. OSC titles stay unsaved; opt-out remains opt-out and legacy metadata keeps defaults. | Reset names and restore the isolated fixture. | P,H,N,U; qualification pending |
| `CHIP-14` | Aliased tmux/Screen view → saved/restored view | Save/restart local and SSH tmux/Screen tabs, recreate their backend if needed, and separately open another attachment using the same target. | The saved logical tab keeps its own alias through opted-in workspace metadata even after backend recreation. The separate new attachment uses its default, not another view's name. No arbitrary mux/backend-global alias lookup, provider rename, input injection, protocol/helper/dependency/platform change or weakened attach-only validation. Opt-out or missing restorable descriptor gives live-only feedback. | Use default name on only the target view; remove owned workspace fixtures. | P,H,N,U; qualification pending |

## G. Chrome, native window, menus, and responsive layout

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `WIN-01` | Baseline window → moved/maximized/restored | Drag chrome background, double-click, minimize/maximize/restore, snap/tile, Alt+Space where applicable. | Child controls win hit testing; terminal gets remaining height; native conventions/state icon accurate; no duplicate macOS controls. Final full-frame edge/corner cursor feedback follows actual resize/control ownership; native Mac control interiors, ordinary interiors and maximized/fullscreen windows retain their cursors. Hover alone never starts resizing. macOS key-window activation refreshes this view’s cursor rectangles after the callback while preserving native control ownership. | Restore baseline bounds/state. | H,N,U; partial |
| `WIN-07` | Resized/moved window → quit → relaunch | With Workspace restore on, resize and move the window, quit, and start fesTerm again. | The window reopens at the size and position it was left at, not the default size; a live drag writes the configuration once the window settles rather than once per frame, and a resize immediately before quitting is still saved. With Workspace restore off, or on a platform that reports no geometry, the window opens at the default size and nothing is written. | Turn Workspace restore off and restore baseline bounds. | N,U |
| `WIN-02` | Baseline → multi-monitor/DPI states | Move between displays and scale factors. | Point sizes preserved; chrome/icons/modal/IME remain aligned; terminal recalculates once without blank/fragmented regions. | Return to baseline monitor/scale. | V,N,U |
| `WIN-03` | `K2/K11 → same` | Shrink progressively to minimum. | Reduction order: inactive chip width/ellipsis while focused width is protected, Search then Inspector to overflow, horizontal scrolling only after inactive 72 px minima; stable identity/type/state/New/window controls persist. | Restore `752 × 516`. | H,V,N,U |
| `WIN-04` | `K2 → fullscreen → K2` | Enter/exit OS fullscreen. | Chrome and 24 px footer remain; alternate-screen output cannot change OS fullscreen. | Exit through native command. | N |
| `WIN-05` | Any → About → prior | Open About; inspect the last-exit diagnostic; Copy Version Information; disclose Licenses; Close/Escape. | Exact approved content; bounded metadata-only support summary shows the newest retained inactive failure, otherwise the newest clean exit, without session count/path/host/settings. Raw local reports/logs are explicitly identified as potentially sensitive, not comprehensively redacted or uploaded. Live concurrent runs are excluded; unrelated clean exits and caught panics cannot hide failures. Native smoke journals are isolated from user history. Diagnostic initialization failure warns without preventing startup. No update UI without capability. About keeps its action footer visible while the details scroll. | Close restores prior focus/state. | H,V,N,U; partial |
| `WIN-06` | Any → update check/result/restart consent | In a packaged build, press Check for Updates; download and install require separate later actions. Publish a newer release after discovery, then again after download, before installation. | Fixed GitHub Releases endpoint and transmitted-data policy disclosed; signed artifacts only; quiet dismissible factual states; package manager respected; developer/incomplete builds have no network action. Both explicit download and consented install refresh the release: select a newer eligible version directly, verify its artifact before installation, reuse an already verified same-version download, and never fall back to stale bytes after refresh/verification failure or withdrawal. Refresh is busy and About names the actual download/install version. An available release found by the automatic check marks the More actions control with a single accent dot and an Update to fesTerm <version> menu entry that opens About; the accessible label names the version, and opening About clears the notice for that version permanently. Install proceeds immediately when no live session would be lost; otherwise an aggregate restart-consent modal names the live-session counts, defaults to Cancel, and leaves the verified update installable when cancelled. After a consented install succeeds, dirty documents from the shared registry, application-wide live-session counts, and manual-recovery notices are rechecked before the updater-owned close bypasses ordinary quit interception exactly once; a document owned only by another window or held by multiple views refuses the action with guidance rather than being discarded. Update-ready actions stay reachable when disclosures are expanded in a short window. | Cancel consent or close About; retry a failed refresh with a new explicit check; reset fixture endpoint/state. | P,H,N,U,privacy; partial |
| `MENU-01` | macOS checkpoints | Traverse fesTerm/File/Edit/View/Window. | Native items and dynamic labels/enabled state match active surface; no empty Help; Copy/Paste responder chain obeys focus and paste safety. | Escape menus; restore prior focus. | N,U |
| `MENU-02` | Windows/Linux checkpoints | Inspect chrome/overflow/system menu. | No persistent in-window menu bar; overflow contains only applicable owned actions; terminal actions/session switching are not duplicated. | Dismiss via Escape/outside click without terminal input. | H,N,U |

## H. Command palette and global commands

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `PAL-01` | Any surface → Palette | Open via icon, shortcut, native menu. | Larger root-bounded overlay does not resize terminal; search focused; category sidebar or narrow dropdown; both sidebar and results scroll in short windows; applicable implemented commands only. | Escape through `PAL-04`. | H,V,N |
| `PAL-02` | `Palette → TargetSurface` | Navigate Open views, Sessions & connections, Terminal, Panes, Files & documents, Application; select each route. | Views retain chip order with active identified; quick-switch labels match presented chip positions and the focused group member actually activated. Existing opaque command routes converge on semantic policy; trust/auth remain on owned surfaces. Standalone views omit group-only pane commands; Rearrange/Finish follows mode. Category Enter cannot execute a result; Up/Down/Page Up/Down scroll the selected result into view. Terminal-scoped commands restore terminal focus/input like `PAL-04`, without a stray selection or swallowed next keystroke. | Return with inverse action or checkpoint rebuild. | P,H,N |
| `PAL-03` | Palette → filtered | Select a category; search words across stable identity, dynamic secondary, command and category names; no-match. | Category scope is explicit; empty groups disappear; result list scrolls while field/context remain. Selection follows stable ID across reorder/removal; a removed result cannot retarget Enter. Query never persists/logs. | Clear query or choose All categories. | P,H,V |
| `PAL-04` | Palette → prior | Escape or select no action. | Category popup Escape closes only the popup first; palette dismissal clears query/category and restores exact viable prior focus; no terminal Escape byte. | Reopen `PAL-01`. | H,N |
| `PAL-05` | `K5/K6 → Editor/Save As` | From the command palette, choose **Open Terminal History in Editor** or **Save Terminal History As…**. | The active terminal tab is the only snapshot source. The action freezes retained primary history plus the currently applicable visible screen into an independent plain-text snapshot with no ANSI/control-sequence export and no PTY input. **Open…** activates a new untitled dirty editor tab; **Save As…** opens that same snapshot and immediately continues into the ordinary Save As sheet; later plain **Save** / `:w` / `:wq` on that untitled snapshot also route through Save As until a destination exists. If the retained text exceeds the editor's declared bounds, the action refuses without opening a document and says which limit stopped it. Exited/disconnected retained history works the same way. | Close the snapshot editor, or complete/cancel Save As. | P,H,N |
| `PAL-06` | `K5/K6 → same` | Choose **Redraw Terminal** from the palette; no new shortcut. | Typed active-terminal presentation is rebuilt in full, including unchanged native retained regions. Core state, selection, history offset and zoom stay unchanged; no input, resize or recovery control is sent. Ordinary cache reuse resumes afterwards; Ctrl+L/Ctrl+R still reach the TUI. Non-terminal surfaces omit the command. | Continue in the same terminal. | P,H,N |
| `KEY-01` | `K2/K4` | Exercise all documented shortcuts, plain Ctrl+T/C/W, and Page Up/Down in terminal-program fixtures. | Reserved physical modifiers act once; plain terminal chords reach PTY; Page presses/repeats emit exact VT sequences in primary/alternate and cursor modes, releases emit none, Shift remains local history and other modified Page chords stay unsupported; foreground/read-only suppression and bounded input admission remain intact; same-batch actions retain event order and current target; IME suppression ends on owner loss; menu/palette routes exist. | Exit fixture TUI and rebuild `K2`. | P,H,N |
| `KEY-02` | Any → Settings → Keyboard shortcuts › → customized | Open the Keyboard shortcuts sub-page from its Settings row, filter by scope/customized/unbound, search title and description, select rows, type and **Record shortcut** chords, unbind/reset; restart with isolated config. | Actions stay grouped by scope; only one inline editor is open; row keycaps, gutter dots, **Customized** badges, effective defaults/scopes and hints agree; captured keys are not dispatched; overlapping/invalid chords retain error feedback; save/reload preserves unrelated settings; Ctrl+Shift+F12 remains recovery. | Reset keyboard bindings only. | P,H,V,N; partial |
| `KEY-03` | Terminal → recording → stopped | Record input routing in Inspector, exercise keyboard/copy/mouse, stop/clear/copy report. | Off by default; bounded RAM-only, content-free report; actual core/queue and local-selection decisions correlated without invented OS IDs or frame-level “both”; deferred queue settlement retains original event/session identity, never revives cleared/evicted records; no input side effects. | Stop and clear recording. | P,H,N,privacy; partial |

`LAUNCH-11` also accepts a typed/pasted **File or folder path**: absolute paths,
`~/...`, or paths relative to the displayed picker folder. Enter/**Open path**
opens regular files (text or Markdown) and navigates directories. Ctrl+L
(Command+L on macOS) focuses the field; editing/navigation cancels stale
asynchronous path results. Input and useful errors remain on failure, and
field-owned Enter cannot also activate a selected row or reach the terminal.

## I. Terminal viewport input, context menu, selection, links, and IME

The fixed **Shift+right-click** local-menu override is documented in Settings'
**Terminal mouse** card and the keyboard/mouse guide. It remains available
regardless of supported TUI mouse-reporting mode/encoding; ordinary clicks
still belong to a mouse-aware TUI. The full press/release pair has one owner.
Completed local selection survives no-button hover under mouse reporting,
including terminal-owned/unreported motion; actual reports continue unchanged.

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `TERM-01` | `K2 → K2` | Type printable/Enter/Backspace/arrows; focus out/in. | Exact encoded bytes/order; initial/activated session types immediately; selection clears only per contract. | Fixture reset line/screen. | P,H,N |
| `TERM-02` | `K2/K4` | Drag/right-click/middle-click with mouse reporting off/on; repeat with Shift. | Unmodified drag ownership follows terminal mode; SelectionClaimed means terminal-owned/unreported, not local selection. Shift+left-drag is a latched local selection escape hatch with zero terminal reports; Shift context-menu/middle-paste/history gestures remain local and separate. Never infer TUI selection merely from a forwarded report. | Escape menu; clear selection by controlled click/type. | P,H,N |
| `TERM-03` | Selected primary/history text | Copy via shortcut, menu, native Edit; duplicate Copy and Copy without selection at a controlled token prompt. | Soft wraps/Unicode preserved; Windows `CF_UNICODETEXT` uses required CRLF without reordering multiline or rectangle rows; clipboard not logged; copy clears selection and never sends bytes, interrupt, EOF or Enter. Actual Ctrl+C remains distinct and usable. | Enter a fake token, then replace clipboard with empty fixture. | P,H,N,privacy |
| `TERM-04` | Primary/history buffer | Single/double/triple/Shift-click and Alt/Option rectangular selection; edge autoscroll. | Word/logical-line/cell ownership rules; wide/combining indivisible; selection persists per session and invalidates only overwritten/evicted content; a single click with no pointer movement never leaves a selection behind, even while heavy output streams in between press and release. | Click safe empty cell or type fixture reset. | P,H,N,U; partial |
| `TERM-05` | Explicit OSC 8 link | Hover, modifier-click, context Open/Copy; malformed/unfamiliar schemes. | Only explicit target metadata acts; visible labels never select a path. HTTP(S) uses the unchanged web-only OS sink. Local file URIs retain same-local-tab/generation no-follow read/reload/save authority. Remote file:///localhost targets use the originating verified SSH/SFTP or Dev Tunnel filesystem capability and shared `TUNNEL-06` snapshot dispatch, never client-local I/O or OS associations. Foreign authorities, unsupported namespaces/streams, malformed targets and stale bindings refuse. Generation changes retire press/menu/pending intent. Previews remain bounded and display-safe without changing action values. | Dismiss refusal/menu or close fixture document/browser; clear clipboard. | P,H,N,security; partial |
| `TERM-06` | `K2 → IME preedit → K2` | Compose/commit representative text at center and edges. | Preedit is local overlay only; committed text enters once as typing; Escape offered to IME; no history/log/diagnostic copy. | Cancel composition or commit then reset fixture. | N,U; target |
| `TERM-07` | IME preedit → another surface/session/read-only | Switch/close/focus app field/disconnect. | Uncommitted composition cancels and never reaches wrong owner; read-only rejects composition. | Return to original checkpoint. | N; target |
| `TERM-08` | Any retained buffer | Open terminal context menu over selection/link/plain text and live/read-only state. | Exact applicable ordering: explicit Copy/Save image actions for a non-transparent drawable image hit, detected path or URL actions, explicit link actions, smart-selection scopes (`TERM-14`), Copy, Paste, Find, then history-snapshot actions only without a selection; unavailable entries omitted; disabled path Open explains missing metadata while Copy path remains available; no session/global actions or Select All. Target previews never justify or wrap, fit a viewport-aware 320-point content limit, favor recognizable roots/hosts and filename tails, escape display controls, and expose the complete target on hover/accessibility. Image actions freeze the exact decoded source image rather than a placement crop or terminal screenshot. Menus without targets retain their existing sizing. Selection survives. | Escape/outside dismiss; focus restored. | H,V,N |
| `TERM-14` | `K2/K4/K5/K6 → inferred selection` | Local context menu Smart Select Sentence/Paragraph/Block; Ctrl+Alt+Shift+S/P/B, with Ctrl+Alt+Shift+arrows for keyboard targeting. | Explicit bounded grid/layout inference only; supported borders/gaps never merge panes, ambiguous pane segments stay one visual row, blank/border/oversize contexts refuse without changing selection. Soft wraps join, explicit newlines and Unicode cells remain exact. Highlight first, deliberate existing Copy only; selection itself has no input/clipboard side effects. Revalidate selected cells/wraps/dimensions before Copy; overwrite/eviction/resize cancels with a transient notice. Recognized key events stay local, while any accompanying Text/IME payload remains terminal-owned so AltGr/Option/dead-key characters are never discarded. Held arrow repeats continue moving while duplicate non-repeat presses stay local. All instruction/refusal feedback expires; Escape is consumed only for actual inferred/target state. Ordinary drag and rectangle-copy mode retire smart state; reporting/Shift override stays unchanged. Unsupported unmarked columns and model quality are not certified. | Escape cancels inference/keyboard target; drag replaces selection; separate Copy clears selection. | P,H,N,U; partial |
| `GFX-01` | Graphics-disabled eligible local session → explicitly enabled graphics session | Review the session/profile policy, keep recording and durable recovery unavailable, and open with trusted physical cell geometry | The exact reviewed Kitty direct-only capability is announced; no filesystem, temp-file or shared-memory medium is touched. Sessions outside the eligible local-PTY class remain unchanged and receive no graphics capability reply. | Disable before next launch; reset | P,H,N,privacy,security; deferred under ADR 0089 |
| `GFX-02` | Graphics-enabled terminal → bounded image action | Upload, place, query, replace or delete a direct Kitty image within the configured encoded/pixel/quota limits | Protocol-visible IDs, quota, cursor and replies commit in terminal order behind a bounded validation barrier. Malformed, over-limit, interleaved or disabled protocol input never becomes text or cursor side effects; accepted pixels are clipped to the terminal viewport and never paint chrome. | ED 2/explicit delete/reset or close | P,H,N,performance,security; deferred under ADR 0089 |
| `GFX-03` | Active graphics placement → text mutation, scroll, resize or teardown | Erase, scroll margins, resize/zoom, switch alternate screen, close or reset; copy/select covered cells; explicitly Copy/Save an image hit | ED/scroll/reset placement policy remains exact. Above-text opaque coverage omits hidden text and disables covered links; text drawn over lower layers retains ordinary selection/link behavior. A non-transparent hit freezes the topmost drawable decoded source image for **Copy image** or **Save image…**; transparent hits export nothing, the PNG is the full source rather than a placement crop/screenshot, and no protocol/OSC 52 bytes are involved. Resize/zoom clips or evicts honestly. Recording and authoritative recovery are refused rather than reproducing an absent graphics store in the first slice. | Re-enter an eligible session; retransmit explicitly | P,H,N,U,privacy; deferred under ADR 0089 |
| `TERM-09` | Frozen terminal cell range | Right-click a visible local or remote filename/path or HTTP(S) URL; choose Open/Go or Copy. | Hit detection is bounded to the clicked logical line/cells and remains stable while output scrolls. Core-owned occupied extents exclude synthetic wide-character wrap padding without stripping printed spaces, on the live screen and in retained history. Preview sanitization/elision never alters Open/Go or Copy values. Copy path uses the resolved local/remote path when available, or the detected path otherwise. Go validates and launches through the existing external-link command. Absolute local paths and local `~` open existing text/Markdown surfaces. SSH/SFTP paths keep their source identity, reuse the same live verified SSH/SFTP transport that produced the text, and report honest disconnected/subsystem/permission/bounds errors instead of guessing, prompting for hidden trust, or replaying shell/auth state. Relative paths resolve only from trustworthy session cwd metadata (for example text-mode SFTP), never from prompt parsing, launch directories, or shell evaluation. OSC 8 link behavior remains unchanged and may coexist in the same menu. | Dismiss refusal or close the opened viewer/editor/browser. | P,H,N,U,security; partial |
| `TERM-10` | `K5/K6 → Editor/Save As` | Open the terminal context menu with no selection and choose **Open Terminal History in Editor** or **Save Terminal History As…**. | The snapshot actions appear only when no text selection is active. They freeze retained primary history plus the currently applicable visible screen into independent plain text, never send PTY input, and stay available for disconnected/exited retained history. A later terminal update cannot mutate the opened editor snapshot. Oversize retained text is refused honestly before any editor buffer is created. | Dismiss the menu, close the snapshot editor, or complete/cancel Save As. | P,H,N |

| `TERM-11` | `K2/K5/K6 → frozen copy` | Invoke **Bounded rectangle copy** by palette or configurable Primary+Shift+B. | One typed active-terminal command admits at most 16 MiB of conservatively counted visible presentation before allocation; refuses an in-progress mouse gesture. Border/FROZEN badge and accessible instructions appear without changing layout. Live output/parsing/replies and bounded queues continue; pending paste authorization is invalidated. Non-terminal surfaces omit the action. | `TERM-13`. | P,H,N |
| `TERM-12` | Frozen copy → selected rectangle | Click two cells, reverse corner order, repeat alternating updates, choose the same cell twice, or primary-button drag from either corner. | Drag starts a fresh inclusive rectangle, updates during motion, clamps owned movement/release to grid edges and finishes without copying on release; same-cell press/release stays an alternating click. After dragging, clicks update the anchor first. Focus/pointer loss or foreground blackout ends drag ownership; hover/orphan releases cannot redraw. The rectangle remains stable despite output, live resize/reflow, screen switches and full-redraw requests. Copy uses separate physical rows, preserves interior/blank rows, never exports URI/protocol data, and includes intersecting wide/combining graphemes once. Persisted trim-ASCII-row-ends preference defaults on and can preserve selected width. | `TERM-13`. | P,H,N,U |
| `TERM-13` | Frozen copy → menu/live viewport | Enter/keyboard Copy after both corners; right-click for Copy and applicable path/URL/OSC 8 actions; Escape or relinquish/reset cancels. | Menu Copy always available, using current bounds or the full frozen visible viewport with no corner; keyboard incomplete Copy remains active. Detection is confined to the rectangle, joining cropped rows at its edges; without one, use frozen full-width soft-wrap/occupied metadata. Outside an existing rectangle offers only Copy. Shared 16-row/8-KiB capture and existing application destination/origin/transport policy apply; oversize detection still permits Copy. Path/URL/link Copy retains frozen mode, while rectangle Copy resumes. Menu interaction never redraws corners or rereads live content. No typing, paste, mouse-report or wheel input leaks; paired terminating keys/buttons stay local. Foreground overlays own input. Refresh current live state on exit; old paste callbacks remain invalid. | Begin another rectangle with `TERM-11`. | P,H,N,privacy,security |

`TERM-09` rejects local UNC/network/device namespaces before filesystem access,
including decoded URI and mixed-separator spellings. `TERM-11` admission counts
heap capacity (including CompactString's minimum), vectors and metadata, not
only text length. `TERM-13` pins capture-time origin/verified identity,
generation, availability and trustworthy cwd; changing authority cancels the
mode rather than upgrading old content. Its exit barrier also discards every
shortcut and paired payload in the application-deferred original batch suffix,
while preserving release cleanup and later independent live paste.
`TERM-13` authority cancellation retires an already-open frozen popup, captured
text/target/link metadata and pending activation together; no later live frame
may resolve or activate its old content against replacement authority.
Only the frozen view's owned popup is closed; ordinary live menus remain usable.

## J. Paste and drop safety

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `PASTE-01` | `K2 → K2` | Ordinary mode, one line below threshold, each clipboard route; type Enter/text before or with callback. | Paired payload used without reread; identified read bound to original tab/generation/ownership; clipboard bytes precede following keyboard input using the existing bounded write queue; no dialog or retained clipboard value. | Fixture clears input buffer. | P,H,N |
| `PASTE-02` | `K2 → K12` | Ordinary mode multiline. | Exact title line count/identity, execution warning, state, exact counts, faithful bounded preview; Cancel focused. | `PASTE-05`. | P,H,V,N,U |
| `PASTE-03` | Bracketed `K2 → K2` | Ordinary multiline. | One ordered write with bracket markers, no dialog. If the shared ingest budget left that session's output queued, the cached mode may be stale: `PASTE-02`'s confirmation opens instead, states that earlier output is still being processed, and cancels if that output changes bracketed paste. | Disable bracketed mode/reset fixture. | P,H,N |
| `PASTE-04` | Any live mode → `K12` | Exceed character or line threshold. | Large confirmation appears even bracketed; threshold is implementation fact, not safety claim/preference. | Cancel or `PASTE-06`. | P,H,V,N,U |
| `PASTE-05` | `K12 → K2` | Immediate Enter, inactive Markdown Ctrl+F then Enter, Escape, Cancel, outside click. | Waiting input remains behind the barrier, never activates a new dialog; asynchronous opening-frame controls are inert. Cancellation and dispatch share runtime applicability: inactive scoped/unbound/disabled chords and suppressed app repeats cannot dismiss confirmation. After that frame, Enter targets Cancel until focus is deliberately moved. Escape/Cancel discard waiting keys with feedback; backdrop does not dismiss or touch terminal. | Already `K2`; reopen with risky fixture. | H,N |
| `PASTE-06` | `K12 → K2` | Deliberately focus Paste, activate once. | Captured normalized original—not preview—is one noninterleaved ordered operation, followed by waiting keyboard input; ordinary-mode line breaks encode Enter (CR) in source order, while bracketed mode preserves the captured payload; modal closes; terminal focus returns. | Fixture resets input. | P,H,N |
| `PASTE-07` | Clipboard read / `K12 → K2/other` | Change clipboard, switch/close tab, reconnect/disconnect, stop input, or generation; supersede read or deliver late/duplicate callback. | Read/prompt cancels; zero captured bytes; never follows another chip/fresh generation or fulfils a newer request, including switching away and back; focus returns to viable owner. | Rebuild `K2`. | P,H,N |
| `PASTE-08` | `K12/K11` | Preview CRLF/CR, trailing newline, tabs/spaces, Unicode, controls, over-limit content. | Counts and omission exact; only non-tab/newline controls escaped for display; CRLF, CR and LF each produce one ordinary-mode Enter without reordering, dropping blank/trailing lines or changing typed Ctrl+J; bracketed payload bytes are unchanged by the core. Queue admission uses exact encoded length and remains atomic. | Cancel and clear clipboard fixture. | P,H,V,N |
| `DROP-01` | `LiveLocal → LiveLocal/PasteConfirm` | Drop plain text. | Same ordering/confirmation as Paste. | Cancel/reset fixture. | H,N; target |
| `DROP-02` | Live local → path preview/input | Drop one/multiple files. | Absolute client paths, space-joined and unquoted in stable drop order, bounded preview (control characters escaped for display) offering Insert Path or Cancel — no reliably known shell family yet, so raw-path preview is always used rather than guessing PowerShell/POSIX-shell/`cmd.exe` quoting; no Enter/read/upload. | Cancel preview or clear input line. | H,N,U,privacy |
| `DROP-03` | SSH/serial/read-only/other tab | Drop file path/text. | SSH/serial never insert a misleading local path and are rejected with a factual transient notice instead of a dialog; a disconnected/exited/non-input-accepting session is rejected the same way; Launcher/Settings with no active session are rejected. | Transient notice clears itself. | H,N |

## K. Scrollback, search, read-only history, and generations

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `HIST-01` | `K5 bottom → anchored` | Wheel, Shift+PageUp, selection, scrollbar drag/track. | Follow suspends only after enough precision-wheel movement accumulates to cross a terminal row; inertial sub-row tails do not force a delayed extra row. Scrollbar overlays without consuming grid; TUI ordinary wheel follows mode but Shift remains local. | `HIST-03`. | P,H,N,U |
| `HIST-02` | Anchored → anchored+unseen | Fixture emits output. | Reading position stable; compact Jump to Latest appears only after unseen output; no fabricated count; inactive chip gets no generic unread badge. | `HIST-03`. | P,H,V,N,U |
| `HIST-03` | Anchored → `K5 bottom` | Jump control or Ctrl+End. | Bottom/follow resumes, focus restored, zero PTY input. | Scroll up again. | P,H,N |
| `HIST-04` | Anchored → resized/evicted | Repeated height-only and narrow/wide resize and force bounded eviction. | Logical viewed region preserved where possible; indexed capture/identity-checked resolution avoids full-history anchor walks during height-only resize without new persistent state; nearest retained position on eviction; older-history notice; no stale rows/fragmentation. | Ctrl+End, baseline size. | P,H,N,performance; partial |
| `HIST-05` | Per-session anchors | Leave A in history, B at live bottom, switch repeatedly. | Each restores own offset/follow; activation does not fabricate read acknowledgment; state not persisted after close. | Ctrl+End each; close extras. | P,H,N |
| `HIST-06` | `K6` | Scroll/select/copy/find/link; attempt typing/paste/mouse report/Ctrl+C. | Read-only actions work even with stale remote mouse modes; pointer/focus reporting stays local/suppressed and modes are preserved; input actions absent/ignored; cursor no blink; no unseen-output indicator; compact overlay does not capture viewport. | Clear selection, close to `K1`. | P,H,N |
| `HIST-07` | `K5/K6 → snapshot` | Open or save a terminal-history snapshot while output continues, after soft-wraps/Unicode, with alternate-screen content visible, and after disconnect/exit. | The exported text is logical plain text only: grapheme clusters preserved, hard newlines preserved, soft wraps not converted into synthetic newlines, and ANSI/control sequences omitted. Primary snapshots include retained primary history plus the visible primary screen; alternate-screen snapshots include retained primary history plus only the visible alternate screen. The snapshot is immutable after creation even if live output continues or the saved copy is edited. Histories that would exceed the editor's declared byte, line, or single-line bounds are refused without truncation or document creation. | Close the snapshot editor or saved file, then return to the terminal. | P,H,N |
| `SEARCH-01` | `K5/K6 → Search` | Open via `Ctrl+Shift+F`/`Cmd+F` shortcut or command palette ("Find in Terminal…"). | Overlay does not resize the grid; query focus suppresses PTY input (`terminal_input_enabled` blackout); literal case-insensitive search over retained scrollback + primary screen, or alternate-screen content only while alt-screen is active. | Escape via `SEARCH-04`. | P,H,V,N |
| `SEARCH-02` | Search → match navigation | Type query; Enter/Down, Shift+Enter/Up (both wrap). | `N of M` count/position display and local auto-scroll to the current match (top-of-viewport for scrollback matches, latest position for live-screen matches); output refresh is coalesced with a bounded delay, navigation flushes pending changes, and a surviving primary match keeps its content row through eviction when the layout is unchanged. Buffer replacement does not reuse an old row identity. In-grid visual highlight (subtle all-match/strong active) is not yet implemented — see `docs/gui-design.md` "Terminal-content search" known gap. | Reverse navigation or clear query. | P,H,N; partial |
| `SEARCH-03` | Search → no result | Query absent text. | `No matches`, not fabricated `0 of 0`; Copy still requires explicit selection. | Edit/clear query. | H,V |
| `SEARCH-04` | Search → terminal | Escape. | Query/highlights clear, follow remains suspended if search moved backward, terminal focus restored, no PTY Escape. | Reopen search. | H,N |
| `GEN-01` | Old history + fresh generation | Reconnect/relaunch/reopen success. | UI boundary cannot be forged/erased/searched/copied; crossing selection contributes one structural break; shared budget evicts oldest predictably. | Close/rebuild checkpoint. | P,H,N; deferred |

## L. Inspector, contextual errors, diagnostics, and attention

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `INSP-01` | Session → Inspector | Open **Session inspector** from More actions. | 320 px with 8 px insets, or near-full with 16 px margins ≤480; overlay/no scrim/no grid resize; fixed header focused; body scrolls. | `INSP-04`. | P,H,V,N |
| `INSP-02` | Inspector local/SSH/serial/failure | Inspect ordered sections and selectable values. | Actionable message, Session, applicable transport, Trust, Actions, collapsed Diagnostics; a newly placed local persistent-start failure with typed content-free evidence opens Inspector once and initially expands Diagnostics for its controller identity. Missing starter generation/ring/daemon attribution is explicit unavailable; returning after Close does not reopen it, and a new generation clears it. Unknown/inapplicable rows omitted; sourced facts only. **Copy startup diagnostics** exists only for the retained typed local persistent-start snapshot and copies it through a tab-bound central command; keyboard focus scrolls this control into view in short Inspectors; missing/replaced snapshots never copy generic errors, routing data or sibling evidence. | Collapse Diagnostics and close. | H,V,N,U |
| `INSP-03` | Inspector A → Inspector B | Switch chips while open. | Panel stays open, swaps subject/facts/actions, header focus resets; no stale focus/action. Activating non-session closes Inspector. | Switch back or close. | H,N |
| `INSP-04` | Inspector → prior | Close, Escape, or first uncovered-terminal click. | Prior viable focus restored; outside click consumed; second click interacts; no selection/input/mouse side effect. | Reopen. | H,N |
| `INSP-05` | Error overlay → Inspector diagnostics | Details. | Diagnostics opens expanded with relevant event emphasized when event model exists; overlay state remains truthful; no pause/resize. | Collapse/Close. | H,N; partial |
| `DIAG-01` | Inspector diagnostics; About Diagnostics / Remote access setup summary; Mobile Settings → Diagnostics | Inspect/copy details; inspect last setup operation. Refresh local HOST status to inspect recognized historical runtime evidence. | Owned lifecycle/generation/timing/grid/buffer/queue/error facts; raw detail collapsed/selectable; bounded summary redacts identity/host/user/path/device/fingerprint/content/secrets. About and Remote access share typed last-setup stage/HTTP status/category/recovery only, never provider text; generation-fenced results clear on changed consent, new work, cancellation or success, without a readiness claim. Runtime history is a separately labeled, bounded two-file read correlated with protected run/managed history; it never implies readiness or retry authority, and unavailable logs do not fail Refresh. Mobile counters and existing observations occupy a separate Diagnostics page with Back to Settings and no policy change. | Clear clipboard and collapse. | P,H,N,privacy |
| `ERR-01` | Fixture failures | Trigger startup/transport/config/trust/auth failures. | Answers what/which/retry/next action; concise contextual level before details; no whole-terminal telemetry footer. | Take primary recovery or close. | H,V,N,U |
| `STATUS-01` | `K2/K9/K13/K1/Settings → same` | Observe persistent footer during normal operation and switch surfaces. | Exactly 24 px when enabled; terminal shows sourced grid/locality/state with accessible label; Launcher/Settings preserve empty geometry; no clock, encoding, shell, command timing, byte/queue/frame metrics, or duplicate identity while chip details are visible. Long left facts truncate on one clipped line before the reserved right state band, with full-value hover; labels and dot remain disjoint at narrow widths. | No mutation; restore original active surface. | P,H,V,N,U |
| `STATUS-02` | Normal → exceptional → normal | Trigger starting, reconnecting, auth/trust required, startup/transport failure, or diagnostic detail. | Contextual notification appears only while actionable/transitional, near affected session, with truthful primary action. A disconnected/failed terminal shows Reconnect beside Open Diagnostics only when its backend supports recovery; in-flight reconnect, exited, and unsupported sessions do not offer it. Resolving/cancelling removes the notification without leaving permanent telemetry. | Take safe/primary recovery and prove ordinary quiet state. | P,H,V,N,U |
| `STATUS-03` | Compact-detail live session → same | Hide chip details with status bar on; change the active terminal title, switch sessions, narrow the window, then turn status bar off. | Only the active sanitized secondary value appears after dimensions/locality and before state; it follows title/fallback precedence, updates without animation, yields before dimensions/type/state, never claims command semantics, and is absent on Launcher/Settings. With both settings off it remains available through palette, hover/accessibility, and Inspector without forcing the footer. | Restore both preferences on and the fixture title. | P,H,V,N,U; target |
| `STATUS-04` | Active SSH session with forwards → same | Leave the status bar visible, establish one or more active live SSH forwards, then remove or disconnect them. | The footer may add only a compact factual count such as `1 active forward` or `3 active forwards`; it appears only while the active SSH session has active forwards, excludes failed-only entries, and disappears when the list clears or the session disconnects. | Remove the forwards or disconnect to restore ordinary footer content. | P,H,V,N,U; target |
| `STATUS-05` | Session attached to a durable session → same | Turn on **Show durable session name in status bar**, then visit local `festerm-sessiond`, local tmux, local GNU screen, and persistent SSH sessions, an ordinary session, and an application surface. | The footer names the attached session as `provider · session name` using the same non-secret metadata Session Inspector shows, sits with the left-hand session facts, and updates on active-tab change without recreating the session. It is independent of **Show session details in chips** and may appear alongside the relocated detail. Ordinary sessions and application surfaces render no placeholder or empty separator. Off by default and restored to off by Reset Settings. | Turn the preference back off. | P,H,V,N,U; target |
| `BELL-01` | Active session | Emit repeated BEL. | Only badge briefly pulses/coalesces; no window flash, focus/scroll/cursor movement, session switch, sound, or OS notice. Reduced motion uses static change. | Wait bounded expiry. | P,H,V,N,U |
| `BELL-02` | Inactive session | Emit BEL then ordinary output. | Attention badge + exact secondary until activation; lifecycle state wins; ordinary output adds no unread badge/count. | Activate session; attention clears. | P,H,V,N,U |

## M. Settings, profiles, configuration, and workspace

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `SET-01` | Any → Settings | Open via each route repeatedly, including at the default window width; enter and leave each sub-page by Back and by Escape. | Singleton chip focused; simple real sections only, in the documented order (Terminal, Startup & sessions, Window & tabs, Keyboard shortcuts ›, Files & documents, Dev Tunnels (ending with Remote access ›), Recording, Automation (Beta), Updates & privacy, Reset all settings…); Tab focus reveals an offscreen drill-in row without opening it or repeatedly overriding later manual scrolling; each drill-in row opens its sub-page with Back focused, and Back or Escape returns to the main page with focus on that row, while a popup, focused text field or shortcut recording consumes Escape first; terminal sessions continue; no inspector/sidebar/one-choice selectors. Card controls stay within the viewport at default and narrow widths. Rows reserve space for controls and wrap descriptions. Wide choice and file-setting controls stack below their descriptions when they cannot fit beside them, and segmented choices wrap in order. At a 375×461 logical-pixel viewport, scrolling to Recording exposes the entire Allow session recording switch, and a pointer click dispatches its ordinary command. | Close Settings; prior session or Launcher active. | P,H,V,N |
| `SET-02` | Settings → changed → baseline | Change chip layout, session-detail visibility, status bar, live-close confirmation, Windows PowerShell preference, and workspace restoration. | Compact grouped Startup & sessions and Window & tabs rows apply immediately and independently, with no Apply/Save fiction; chrome/footer/close/workspace behavior follows its contract across surfaces. On Windows, **Prefer PowerShell when available** defaults on and selects the current user's standard `WindowsApps\pwsh.exe` alias for future default local sessions, falling back to `%COMSPEC%` when unavailable or disabled. Every preference persists automatically; workspace restoration defaults on and close confirmation defaults off. | Choose original values, or use Reset all settings… (confirmation, listing what is and is not reset, only shown when settings differ from defaults). | P,H,V,N,U |
| `SET-03` | Settings → reload result | Reload valid/missing/invalid config. | Complete candidate swaps atomically only on success; existing transports unchanged; source status hides sensitive path. | Reload baseline valid config. | P,H,N |
| `SET-04` | Settings → scroll speed changed | Move the Terminal card's History & scrolling clickstop slider through each named step. | Slider only ever lands on one of five named clickstops (Very slow/Slow/Normal/Fast/Very fast); each step scales rows moved per trackpad/wheel step relative to fesTerm's original fixed pixel-to-row mapping; preference persists automatically and independently of other Settings cards; Reset all settings… also restores Normal. The slider reads as a slider inside its card: the rail is painted a surface step above the card fill (egui paints rails with `widgets.inactive.bg_fill`, which the theme sets to the card's own colour), the travelled part uses the same accent the toggle switches use for "on", and the named value is centred beneath it. | Return slider to Normal, or Reset all settings…. | P,H,N; partial |
| `SET-05` | Settings → quick-switch overlay toggled | Toggle "Show quick-switch numbers", then hold Cmd (macOS)/Ctrl (elsewhere) with chips visible. | On by default; while held, each of the first nine chips overlays its `Cmd+N`/`Ctrl+N` quick-switch digit in place of its status dot (or, for `Neutral` chips with no dot, in a reserved slot); reverts immediately on release; preference persists automatically and independently of other Settings cards. | Release the modifier, or toggle the preference back off. | P,H,N; partial |
| `SET-06` | Settings → compact New Session layout toggled | Toggle "Compact New Session layout" in the Startup & sessions card, then open New Session with saved profiles and running sessions. | On by default; when on, the Launcher's top launch cards keep their descriptions but shrink their mark and padding, so the Saved Profiles and Running Sessions panels start higher. Saved Profiles remains a table with one row per profile; the old responsive saved-profile grid is not restored. The persisted `compact_launcher_grid` key still round-trips for compatibility with existing configuration files, and the preference persists automatically and independently of other Settings cards. | Toggle the preference back off. | P,H,N; partial |
| `SET-07` | Background-session unread output; retired pulse setting | Produce output in an inactive session tab; repeat focused/unfocused and with accelerated/software rendering. Load an older configuration containing either pulse boolean, then save. | Always show a static dot inside a circle in the connection color; schedule no animation repaints; never mark the active tab; remove the marker on activation. Settings has no pulse control. Older booleans are ignored and omitted on save. | Activate the unread tab. | P,H,N; partial |
| `SET-08` | Settings → show-resumable-sessions toggled | Toggle "Resume unattached local sessions from New Session" in the Startup & sessions card, then open New Session while a locally running, unattached `festerm-sessiond` session, a tmux session, or a GNU screen session exists. | On by default; when on, the Launcher's Running Sessions panel lists each locally running, unattached `festerm-sessiond` session, each locally running tmux session, and each locally running GNU screen session in provider groups. Reattach dispatches the provider-specific resume command and opens a session tab. An already-attached `festerm-sessiond` session never appears (its daemon only supports one attached client at a time), while an already-attached tmux/screen session still appears, annotated "attached elsewhere", since both multiplexers natively support more than one attached client. When off, or when none of the three are available, the panel stays empty with no error surfaced; preference persists automatically and independently of other Settings cards. | Toggle the preference back off. | P,H,N; partial |
| `SET-09` | Settings → default-sftp-local-directory changed | Enter or clear the Files & documents card's default local SFTP directory. | Blank clears the override; any non-empty control-character-free path string is saved immediately and persists for future SFTP tabs only, with inline feedback reserved for invalid control-character input. Live SFTP sessions keep their current local directory until changed with `lcd`. | Clear the field or restore the baseline directory. | P,H,N; target |
| `SET-10` | Settings → sftp-pane-order changed | Choose Local-left or Remote-left in the Files & documents card. | The preference persists additively, affects only the GUI SFTP file manager's visual pane order, and never changes command wording or accessible names away from Local/Remote. | Re-select the other radio option or Reset all settings…. | P,H,N; target |
| `SET-11` | Settings → automatic-update-checks toggled | Toggle "Check for fesTerm updates automatically" in the Updates & privacy card, then relaunch and wait out the first automatic check. | On by default and persisted additively; while on, fesTerm contacts only the fixed GitHub Releases endpoint about once a day, sends no profile, session, terminal, device, or configuration data, downloads and installs nothing, and stays silent on failure; while off, only explicit check/download/install actions contact the release endpoint. Package-managed and developer builds never check automatically. About discloses the automatic check while it is on. | Toggle back on, or Reset all settings…. | P,H,N,U,privacy; target |
| `SET-12` | Settings → local-shell customization toggled | Toggle **Customize local shell before launch**, then choose Local Shell from New Session. | Off by default; when off, the platform default shell starts immediately in the user's home directory. When on, the executable/arguments/working-directory form opens with a text field focused, and Enter in the final working-directory field launches the validated shell. The preference persists automatically. | Toggle the preference back off. | P,H,N; target |
| `SET-13` | Settings → shared image allowance | Choose **Image memory budget**, lower it below admitted usage, increase it, fail autosave, reset and restart; repeat across windows. | 512 MiB default, bounded 64/128/256/512/1024/2048 MiB choices and four actual workers shared by manual/automatic viewer and saved-local Preview loads. Existing images survive lowering/saturation; new growth is visibly refused. Sufficient capacity unblocks temporary refusals without a retry loop. The live choice remains after a reported save failure; stale sibling initialization/unchanged broadcasts cannot overwrite it. Reset restores 512 MiB without eviction. This is a managed allowance, not process RAM/VRAM. | Restore the default; close owned image fixtures. | P,H,N,U; partial |
| `CONF-01` | Startup → Recovery | Invalid configuration. | “Configuration needs attention”; file unchanged; concise source-owned explanation; supported Open Folder, Copy Details, primary Safe Defaults. | `CONF-02`. | H,V,N,U |
| `CONF-02` | Recovery → `K1` | Continue with Safe Defaults. | Launcher/terminal usable for run; no overwrite/repair/persistence claim. Rejected startup sources block automatic and explicit persistence for that loaded run, including sibling writers. Repair the source and restart before saving. | Restart with valid disposable config. | P,H,N |
| `CONF-03` | Unsaved config recovery target | Exercise a refusal proven to occur before this candidate's `save_to_path` call, with no unresolved prior save; then exercise future Retry and close-with-unsaved-state handling. | The candidate was not installed by that request; any last committed document is only last-known state, not proof of current disk contents. Future Retry requires safe admission and clears the warning only after success. An error returned by `save_to_path` is indeterminate and follows `CONF-04`, not blind Retry. | Retry only after safe admission, or reconcile manually and restart when required. | P,H,N; target |
| `CONF-04` | Automatic save → unresolved outcome | Using disposable, controlled fault injection, report an error returned by `save_to_path`; exercise another save and a second window. | Warn all live windows; retain potentially referenced resources, block later in-process writes before attempting them, and distinguish a busy gate. A missing path or failed directory creation before the call does not itself latch; a refusal due to an earlier latch still requires reconciliation. Do not claim disk state or successful cleanup. | Manually reconcile affected configuration and resources, then restart the whole application. | P,H; native fault/presentation evidence pending |
| `PROF-01` | Profiles → edit | Create/edit local and SSH definitions from the standalone Profiles surface. Activating a row here opens its editor rather than connecting, unlike the Launcher's saved-profile rows (`LAUNCH-07`), because Profiles is the management surface. An SSH/SFTP profile opens with its stored destination already composed into the `user@host:port` field. | Transport-specific launch fields; multi-field staging; validation local; running sessions unchanged. | Cancel discards draft. | P,H,V,N |
| `PROF-02` | Profile edit → saved | Save valid staged definition. | Versioned definition; future launches use snapshot; profile name seeds stable identity; no password/output/history. | Edit back/delete via confirmation. | P,H,N |
| `PROF-03` | Profile → duplicate/delete | Duplicate, delete referenced profile. | Distinct editable name; delete reports workspace references and is blocked while any exist. | Cancel confirmation or delete disposable copy. | P,H,N,U |
| `PROF-04` | SSH profile edit → password stored | Enter/replace a password in the SSH profile editor's Authentication section for an already-saved profile. | Native secure storage only; no plaintext in the saved configuration file; no auto-launch (unlike the live-connect form's "remember password"); redacted from debug output. | Leave blank to be prompted at connect time instead. | P,H,N |
| `PROF-05` | Profiles list → reordered | Drag-and-drop a profile card onto another (or past the last row) in the standalone Profiles surface. | Persists immediately to configuration document order (`Configuration::with_reordered_profiles`); the Launcher's own saved-profile ordering reflects the same order since both read `Configuration::profiles` in document order; unrelated profile content/credentials untouched. | Drag again to restore a prior order. | P,H,N |
| `PROF-06` | Local profile edit → saved → launched | Enable durable local sessions, select fesTerm native/tmux/screen, and enter a validated session name on a saved Local profile. | The native provider attaches to or starts the packaged owner-scoped daemon through the `Session` boundary; tmux/screen retain their direct provider commands. After explicit profile-metadata recovery, the completed Disabled and unbound host uses the ordinary local persistent-session route, so saved local profiles work without first enabling Dev Tunnels; any later lifecycle advancement restores protected owner-catalog routing. Built-in Local Shell remains fresh. Closing a native-backed tab detaches without terminating the shell; a later launch reuses the identity and bounded replay, and the newest successfully adopted attach visibly displaces the old client. Windows retains at most 16 waiting attachment connections per daemon; overflow closes the excess new connection without evicting the active client, and early recovery disconnect offers factual busy/shutdown and Reconnect/Resume guidance in the viewport overlay and Inspector state message without opening Diagnostics. Consuming a waiting slot permits a later retry; this is not a limit on open terminals. One candidate per daemon turn prevents a continuously refilled attachment drain, and listener failures remain visible independently of queue saturation. Bursts of input/resize commands wait in order under bounded backpressure rather than disconnecting when the daemon command queue fills. After a disconnect, overlay Reconnect and Inspector Resume reattach the existing daemon in the same tab, never start a replacement shell, and discard previous-connection pending input. Inspector reports provider and session name. Enabling durable sessions on a brand-new Local profile now defaults the provider to whichever of tmux/GNU screen/fesTerm native is detected first available on the local `PATH` (tmux, then screen, then native), rather than always defaulting to native; an explicit provider choice is never overridden. | Relaunch the same native profile to exercise takeover, then use `festerm-sessiond kill --name`; disable persistence and relaunch for a fresh shell. | P,H,N,U; partial |
| `PROF-07` | Profiles list → session/GUI SFTP authentication | Choose **Connect** (including SSH/SFTP crossover) from a saved-profile row menu. | Local, SSH, terminal SFTP, serial, and graphical SFTP consume the active Profiles chip in place, preserving position, identity, focus, and unrelated tabs. Missing/invalid metadata does not replace Profiles; synchronous terminal startup failure keeps Profiles and activates an actionable error session separately. GUI SFTP credential validation stays in the reused chip. Its password/private-key/passphrase draft and toolkit edit/undo state belong to that exact authentication surface rather than the reusable chip identity, so every replacement or close discards both. Back to Profiles, Escape, and the global/chrome **Open Profiles** route restore Profiles without retaining credentials; opening another profile in the same chip always starts with empty drafts and password mode, and Undo cannot recover a prior target's values. Accepted authentication continues in that chip; later trust/authentication/failure uses ordinary session recovery. Ad-hoc launches and configured launches from unrelated active surfaces still add a tab. Workspace metadata reflects replacement, and Open Profiles remains available. | Close the session and reopen Profiles, or cancel the GUI SFTP credential form back to Profiles. | P,H,N,U; partial |
| `WORK-01` | `K3 → saved recipe` | Explicit Save workspace. | Metadata only: order/names/focus/valid launch definitions; no terminal content, scrollback, secret, runtime state; profiles preserved. | Delete disposable workspace only. | P,H,N,privacy |
| `WORK-02` | `K0 → K10` | Start with mixed workspace. | Fresh launches, exact active progress counts only during restore; independent starting/auth/trust/failure/running results; selected/actionable precedence. | `WORK-04`. | P,H,V,N,U |
| `WORK-03` | `K10 → same` | Inspect missing/failed entries and successful siblings; explicitly Connect a stopped host-managed local profile. | Failure never blocks siblings; missing definition remains visible, not dropped; stable order/names/focus preserved; terminal titles not promoted. Host-managed restore attaches only to running generations; absence shows Stopped with Connect, never an automatic replacement or generic shell-start failure. Connect revalidates the current profile and replaces only the still-current stopped tab. | Connect valid stopped profile or leave stopped/failed. | P,H,N |
| `WORK-04` | `K10 → K1` | Close restored surfaces and delete workspace. | Runtime closure does not delete definitions/profiles; workspace deletion does not delete referenced profiles. | Already `K1`. | P,H,N |

For `PROF-06`, new native recovery writes schema 3 and upgrades released
schema-2 snapshots in memory without restarting the shell or relabelling its
registry generation. Unknown/missing schemas remain refused. Both supported
layouts retain the 768-MiB payload limit. Encoding sizes before wire allocation and owns one fixed
header-prefixed buffer; decoding retires the received payload before
validating/restoring owned terminal state. Invalid, trailing, truncated or
over-limit payloads never reach adoption. The managed wire observations do
not establish a total attach/process-memory budget or signed-package/native
visual acceptance; acknowledgement and old-client rollback remain unchanged.
ADR 0081's smaller in-memory cells preserve the original history charges and
schema-2/3 cell encoding for `PROF-06` and `TUNNEL-02`; `HIST-04` eviction
decisions remain unchanged.

## N. Terminal typography, scheme, zoom, cursor, and focus mode

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `TYPE-01` | Representative sessions | Render ASCII, CJK, combining, VS15/VS16, ZWJ, keycap, flag, Agency-style emoji/fallback, non-Latin UI, styles and ligature boundaries; switch color/monochrome emoji presentation. | Cell ownership/cursor/selection/mouse geometry remains authoritative; owned color glyphs are clipped to their core span; monochrome bypasses color textures without changing cells; application Inter/fallback remains independent from terminal font. | Reset fixture/baseline typography policy. | P,V,N,U; partial |
| `TYPE-02` | Saved optional font or Settings family selection | Start/upgrade with an empty, partial, corrupt, or verified cache; select a family, change it during acquisition, retry a failed or superseded download; exercise two windows sharing one egui context where one succeeds and the other remains pending/fails, including a sibling whose old preference is replaced by the same-pass configuration broadcast before its next reconciliation. | JetBrains remains embedded and usable; automatically acquire all four manifest-pinned faces without changing the saved family/ligature/emoji policy. Show temporary fallback and progress/error; stale completion cannot activate or falsely claim success, and superseded work stays quiescent until Retry or a changed live preference. Verified faces work offline; the shared context owns the effective family/generation, so a pending/failed sibling cannot reinstall fallback and terminals continue painting. The stale-sibling guarantee depends on synchronous in-process broadcast before the next window frame. Packaged About contains complete manifest-versioned notices for bundled JetBrains Mono/Noto Emoji and every optional family without source-tree or network access. | Retry explicitly, repair cache permissions, or select default; retain verified partial downloads. | P,H,N,U; partial; ADR 0049, NP-05 |
| `ZOOM-01` | `K2 → zoomed` | Zoom in/out/reset through shortcuts/palette. | Per-session only; temporary noninteractive factual overlay; one coalesced resize; bottom/anchor preserved; chrome unchanged; profile not rewritten. | Reset Zoom. | P,H,V,N; partial |
| `ZOOM-02` | Zoomed + DPI move | Clamp extremes and move displays. | Tested readable range; point size stable across DPI; physical pixels/grid recalc coherently. | Reset Zoom and baseline display. | P,V,N,U; partial |
| `SCHEME-01` | Session → alternate scheme | Choose complete real scheme when implemented. | Per-session re-presentation of history, explicit protocol colors faithful, accessibility fallback, no profile rewrite/remote inference. | Restore default scheme. | P,V,N,U; deferred |
| `CURSOR-01` | `K2/K4` | Default cursor, focus loss, every DECSCUSR style, hidden/blink. | GUI default steady bar until program request; requested style exact; focused block filled with readable glyph; no core-state mutation. | Fixture reset cursor sequence. | P,V,N |
| `FOCUS-01` | `K2 → FocusMode` | Enter explicit Focus Mode through the command palette. | Chrome/footer hidden; one coalesced resize; active session/zoom preserved; brief exit-route hint; trust/error overlays remain. | `FOCUS-02`. | P,H,V,N; partial |
| `FOCUS-02` | FocusMode → `K2` | Explicit Exit Focus Mode command. | Chrome/footer restored; one coherent resize; Escape/terminal sequence alone cannot exit; mode not persisted. | Reenter if needed. | P,H,N; partial |

## O. Closing, stopping, quitting, and destructive safety

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `CLOSE-01` | Starting/running local/SSH/serial → `K12` | With live-close confirmation on, close via every invocation route. | One shared modal bound to typed tab/generation; exact stable identity and consequence; unsaved history warning; Cancel focused; target may be inactive without activation. | `CLOSE-02` or `CLOSE-03`. | P,H,V,N,U |
| `CLOSE-02` | `K12 → prior` | Immediate Enter, Escape, Cancel, outside click. | No destruction; backdrop does not dismiss; zero PTY/transport action; prior viable active surface focus restored. | Reopen `CLOSE-01`. | H,N |
| `CLOSE-03` | `K12 → remaining root` | Deliberately focus Close Session and activate. | Exact bound transport receives bounded shutdown once; correct inactive target removed; other sessions unchanged; final chip returns Launcher. | Recreate fixture session. | P,H,N |
| `CLOSE-04` | Failed/exited/disconnected/Launcher/Settings → root | Close through every route. | Immediate, no destructive dialog; final surface follows root rule. | Recreate checkpoint. | P,H,N |
| `CLOSE-05` | `K12 → prior/fresh generation` | Reconnect/state transition while prompt open. | Stale dialog safely cancels or updates; cannot close fresh generation; focus returns to viable owner. | Rebuild original checkpoint. | P,H,N |
| `CLOSE-06` | Starting/running local/SSH/serial → remaining root | Turn live-close confirmation off, then close through chip, context menu, shortcut, palette, and native menu. | Every route bypasses the modal and closes exactly the targeted session through the same bounded application close path; other sessions and final-surface fallback are unchanged. | Recreate fixture session and restore the default on value. | P,H,N |
| `STOP-01` | Inspector live transport → `K12` | Stop Process/Disconnect/Close Port when implemented. | Verb-specific confirmation states history becomes read-only; not confused with Close Session. | Cancel safely or confirm then reconnect/relaunch/reopen. | P,H,N,U; partial |
| `QUIT-01` | Multiple live sessions → aggregate modal | Close the primary fesTerm window (close button, native Quit menu, or Cmd+Q — all three surface the same OS close request on the primary window, which is the application quit path per ADR 0032). | Exact local/SSH/serial counts, unsaved-history consequence, one modal, Cancel focused, action says Quit fesTerm; accessibility Cancel dismisses without terminal input or destruction. | Cancel returns exact window state; close request is not re-cancelled a second time. | P,H,V,N,U |
| `QUIT-02` | Aggregate modal → `K0` | Deliberately confirm by pointer, focused keyboard action, or accessibility invocation. | `evaluate_close_request`/`show_quit_confirmation` mark the confirmation consumed and reissue `ViewportCommand::Close`; process exits once; no workspace-definition deletion; background terminal controls remain inert. | Restart from isolated fixture. | P,H,N |
| `QUIT-03` | Zero live sessions → `K0` | Close with no live local/SSH/serial sessions. | No confirmation shown; close proceeds immediately. | Restart from isolated fixture. | P,N |
| `WINDOW-01` | Any surface → additional window | Run **File ▸ New Window** from the macOS menu bar, **New Window** from the command palette, or its keyboard binding (`Cmd+Shift+N` on macOS; unbound by default elsewhere because `Ctrl+Shift+N` already starts a local shell). | A second OS window opens on the Launcher with the current profiles and preferences. It does not clone the originating window's tabs, and the originating window's tabs, active tab, focus, and scroll position are unchanged. | Close the new window; its live sessions are confirmed exactly as a quit would, and only that window goes away. | P,H,V,N,U; target |
| `WINDOW-02` | Two open windows → same | In one window change an interface setting, create or edit a profile, and rebind a keyboard shortcut, while the other window shows the Launcher, the Profiles list, and the bindings editor with an edit in progress. | Each committed change is visible in the other window on its next pass, with no restart and no configuration file re-read. The other window's focus, scroll offset, selection, open editor row, and in-progress text entry all survive unchanged. A save that fails reaches no other window. | Revert the setting, profile, and binding from either window. | P,H,V,N,U; target |
| `WINDOW-03` | Two open windows → tab moved | Drag a session tab's chip out of its window and drop it on another window's chip row, and again on that window's body away from the chip row. | The chip lands where it was dropped on the chip row, or last when dropped on the body; the same session keeps running with its scrollback and state, and is never restarted. The source window no longer lists it. Dragging inside the source window's own chip row still only reorders. The Launcher, Settings, and Profiles chips never leave their window: dragging one onto another window or clear of every window leaves it exactly where it was. | Drag the chip back to its original window and position. | P,H,V,N,U; target |
| `WINDOW-04` | Any window with two or more tabs → detached window | Drag a tab's chip clear of every fesTerm window and release. | A new window opens under the pointer, sized like the window the tab left, owning exactly that tab with its live session intact. Detaching the only tab of a later window does nothing. | Drag the tab back and let the detached window collapse. | P,H,V,N,U; target |
| `WINDOW-05` | Window that gave up its last tab → collapsed | Move the last tab out of a later window, then out of the first window. Separately, close a later window holding a live session with "confirm before closing a live session" off and then on. | The later window closes with no confirmation, merging into the destination; the first window falls back to the Launcher and stays open with its menu bar and quit path. Closing a later window outright follows the preference, and when it confirms it asks to close that window rather than to quit fesTerm. | Reopen windows and move the tabs back. | P,H,V,N,U; target |
| `WINDOW-06` | Several windows → restored arrangement | With workspace restore enabled, arrange tabs across two windows, quit, and start again. | Both windows reopen with their own tabs and selected tab, and - where the platform reports window position - in place. A workspace saved by a single-window build still restores one window. | Disable workspace restore, which clears the saved arrangement. | P,H,N; target |

## P. Accessibility, privacy, appearance, and non-actions

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `A11Y-01` | Every major node | Traverse keyboard-only and platform accessibility tree. | Correct roles/names/selected/state; logical focus order and visible non-color focus; icon-only labels/hover; no essential hover/drag/precision dependency. | Escape/cancel to checkpoint. | H,N,U |
| `A11Y-02` | Exceptional transitions | Trigger failure/auth/trust/disconnect/bell repeatedly with screen reader. | Reliable exception announced once; ordinary output/repeated bells do not flood; terminal output cannot create app controls/announcements. | Clear state/restart fixture. | N,U |
| `A11Y-03` | High contrast/reduced motion/UI scale | Apply platform settings. | Contrast strengthens without geometry loss; pulse/fade removed without hiding state; chrome scales independently of terminal zoom; scrollbar hit area usable. | Restore platform settings. | V,N,U |
| `PRIV-01` | Screenshots/task switcher/window overview | Exercise fixed title and multiple sessions/instances. | Native title and app icon expose only fesTerm; terminal title/host/workspace/bell never leaks into OS title. | Close extra instance. | N,U |
| `PRIV-02` | Copy diagnostics/version/workspace evidence | Inspect artifact contents. | Redaction/exclusion contracts hold; literal Copy Fingerprint/terminal Copy contain only explicitly selected content. | Delete artifacts and clear clipboard. | P,N,privacy |
| `PRIV-03` | Focus mode/screenshot/accessibility | Evaluate privacy claims. | No UI calls Focus mode a privacy mode or promises to block OS capture; notifications/sound absent by default. | Exit mode/close capture. | H,N,U |
| `VIS-01` | Approved baseline states | Compare Launcher, terminal, default/compact chrome, Settings, Inspector, reconnect, disconnected, dialogs, context menus, and narrow state to linked PNGs. | Blue-graphite roles, geometry, hierarchy, density, icon usage, typography, terminal dominance; prose/negotiated deviations override static image. | No mutation; rebuild checkpoint per image. | V,U |
| `NON-01` | All surfaces | Search for out-of-scope affordances. | No split panes, detach/migrate, dashboard/onboarding, disabled promises, automatic URL/path detection, Select All, transcript persistence, generic telemetry, one-option theme/font control, or invented status data. | No mutation. | H,V,U |

## Q. Approved post-transport Markdown viewer

`MD-01` is resolved by the approved readability-first design in
`docs/markdown-viewer-design.md`. Saved-local editor Preview makes `MD-02`,
`MD-04`, `MD-05`, and the local part of `MD-06` testable. The standalone viewer
is reserved for remote snapshots; the GUI SFTP browser's double-click route
(`SFTPG-05`) supplies that concrete selection action, so `MD-03` is testable
too, though still only partially covered.

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `MD-01` | `TransportComplete → ViewerScopeApproved` | Review the accepted viewer specification and mockups. | Readability-first is the named target with explicit syntax, resource, security, lifecycle, accessibility, and local/remote ownership bounds; no ambiguous “accurate Markdown” promise. | Reopen product review before materially widening the approved boundary. | U,architecture; design-approved |
| `MD-02` | `LocalFileSelection → EditorPreview/Error` | Explicitly select a repository-owned local Markdown fixture. | The shared editor opens in Preview mode; supported structures match the accepted target, `Edit | Preview | Split` retain one document identity, unsupported constructs are safe and understandable, and binary, oversize, and encoding failures are concise. | Close/Escape restores the exact prior surface; final editor returns Launcher. | P,H,V,N,U; partial |
| `MD-03` | `RemoteFileSelection → Viewer/Error` | Explicitly request an SSH-remote fixture (via `SFTPG-05`'s double-click) while connected, then disconnect/reconnect. | Remote path never becomes local: the fetch is explicit, bounded the same as the local loader, and held in memory only. Reload after a disconnect/reconnect is honestly reported as unsupported (`RemoteReloadUnsupported`) rather than silently retargeting to a later transport episode or a stale snapshot claiming to be fresh; no silent upload, local disk write, or persistence occurs. | Cancel the fetch (dismiss the error banner) or close viewer; restore prior SFTP surface. | P,H,N,U,privacy; partial |
| `MD-04` | `EditorPreview/Viewer → same` | Navigate headings, links, tables, tasks, code, Find, selection/Copy, reload, resize, scale, and accessibility traversal. | The bounded renderer behaves consistently in saved-local editor Preview and remote viewer surfaces; outline, scrolling, readability/fidelity, link/resource policy, semantic navigation, and content privacy follow the owning surface's controls. Table columns are measured from their own unwrapped content before drawing, without layout feedback. Inline-code highlighting uses its own glyph metrics without tightening mixed prose rows. | Clear Find/selection and restore scale/scroll fixture baseline. | P,H,V,N,U,privacy; partial |
| `MD-05` | `Viewer/Preview → SafePrompt/Error` | Exercise raw HTML, scripts, local/inline SVG, safe HTML anchors, external/local/remote images, data URLs, includes, math/diagram features, malformed/huge resources, rooted/UNC links, traversal/symlink escapes, loaded-source/root/final/intermediate name rebinding, hard-link parent replacement, Windows junctions/name surrogates and Unix FIFOs. Saturate the shared budget, reparse and close/rebind while work runs. | Nothing executes. Saved-local relative raster/static-SVG files and intrinsic inline SVG load automatically, up to 64 eligible distinct references per snapshot. File reads remain inside the complete canonical file identity's original parent directory and require both that parent identity and the Markdown handle to match the exact loaded authority/generation, under actual 8 MiB raster/1 MiB SVG reading and pre-expansion 16 Mi-pixel/texture-axis limits. Inline SVG grants no file/network authority and additionally obeys ADR 0048's XML/reference/CSS/glyph and temporary-layer bounds. Safe HTML anchors share ordinary link commands; decoded rooted/UNC/control-character destinations are disabled before filesystem access. All other HTML stays inert. Canonical final-name checks, no-follow root acquisition and directory-handle-contained final resolution reject changed aliases without suppressing ordinary Windows Cloud Files hydration; supported in-root image aliases still work, and completed/refused reads retain no directory capability. Reload/save generation changes retire old image state before reparse. Unix special files cannot wait for a writer. All manual/automatic panes share four actual workers and `SET-13`'s managed allowance; reservations follow actual worker/result/texture/CPU-upload owners and reclamation uses rotating 128-entry scans. Permanent failures need explicit retry; temporary refusals retry only when their whole required space/slot is available. Remote/untitled/history origins gain no local authority. Other resource classes remain blocked; saturation preserves admitted images and visibly refuses growth. See ADRs 0030/0048 for decoder-private/native-GPU/RSS exclusions. | Close fixtures, restore allowance, or explicitly retry a repaired failed resource. | P,H,N,security; partial |
| `MD-06` | `EditorPreview/Viewer → Reloaded/Stale/Closed` | Modify, replace, delete, or conflict with source under the owning surface's freshness policy. | Local editor Preview follows ADR 0034's reload/conflict rules; read-only remote snapshots make no editing/conflict claim, and SSH loss/deletion preserve safe bounded state. | Restore fixture, reload baseline, then close to prior surface. | P,H,N,U; partial |
| `MD-07` | `Desktop/CLI → Document/Error` | Choose fesTerm in Open With for one or more `.md`/`.markdown` files, cold and already running, or use `festerm --open -- <paths...>`. Launch the Linux desktop entry without files as well. | The installed handler is optional and does not seize defaults. Linux uses optional-path `--desktop-open --`: no files starts the normal application; supplied files use the same document activation. Explicit empty `--open` and bare `--` remain errors. Native events and bounded user-scoped IPC converge on the document command, never terminal drops/uploads. New files open in Preview in the last-active window; existing files focus their view without losing unsaved edits. Blocking dialogs defer requests; malformed, missing and over-limit requests report errors. | Dismiss errors, close opened documents, or uninstall only fesTerm's association metadata. | H,N,U; partial |

`MD-04` includes offline `mermaid` fences in standalone and shared Preview:
all native-renderer diagram families are admitted under ADR 0050's bounds;
source toggle, exact Copy and Find remain available. `MD-05` retains inert
resource/callback/link behavior and source fallback for invalid/oversize input.

`MD-04`, `MD-05` and `EDIT-09` also share restricted rich selection Copy with
the original plain-text fallback. Right-click preserves selection and offers
rich Copy; Shift at menu opening adds exact selected Markdown source from
parser spans. Partial transformed spans without an exact mapping explicitly
disable source Copy. HTML is escaped, only HTTPS links stay active, no image
or resource authority is exported, and unsupported/over-limit selections
fall back to plain text. Snapshot reparse and hidden/closed viewport ownership
retire menu payloads. Source-mode and explicit code-block Copy stay plain.
Native format delivery and paste interoperability remain CP-06/CP-15 evidence;
the current Wayland backend publishes only text.

`MD-04`/`EDIT-09` include mouse selection past a scrollable document edge:
the owning viewport scrolls while the original anchor remains selected, in
either direction, and stops at its bounds or when the drag ends. Source and
editor selections offer plain **Copy** on right-click; Preview retains its rich
menu. Other viewports do not acquire the drag. An unfocused editor keeps its
selection for Copy when another pane is focused, but drops that selection if
its shared text changes.

`MD-04`, `MD-05`, `EDIT-09` and `EDIT-18` share ADR 0048's static SVG and
native HTML anchor projection. Source/Find retain exact document bytes.
Named targets navigate by source byte without phantom headings; local SVG and
inline SVG appear in actual editor Preview/Split and standalone views.
Empty and plain-containing named targets consume navigation requests and bring
the actual offscreen target into view, retaining UTF-8 byte positions and
first-duplicate precedence. SVG marker elements are explicitly refused before
parser admission, including inherited/CSS/nested cases, pending bounded
per-vertex expansion. ADR 0048 was owner accepted 2026-10-14 after these repairs.
Reparsing retains an inline image only if its owned XML is also unchanged.
Native DPI, readability, browser/font differences, link handoff and accessibility
remain CP-06/CP-15 evidence rather than inferred from headless tests.

New documents start at the top; `MD-04`/`EDIT-09` switching restores each open
document's own scroll state rather than inheriting the last active document.

`MD-04` and `EDIT-03` additionally have complete-table/editor-body preparation
oracles: exact dependency invalidation, warm preparation/copy counters, bounded
ordinary fallback and live offscreen navigation, selection/Copy, accessibility
and same-pass editor IME. All document widgets remain live; this does not add
virtualization or implement table-cell byte navigation. Native/manual gates
remain unchanged.

`MD-04` and `EDIT-09` table-divider regressions inspect actual emitted border
segments: one full-height internal stroke per column boundary, independent of
row count, with unchanged cell allocations, horizontal scroll clipping and
border-overlay order. Header-only, empty-cell and ragged-source fixtures use
the same layout path. Removing repeated antialias blending intentionally need
not reproduce the old border pixels; CP-06/CP-15 native readability remains
pending.

`MD-04` also covers right-click **Copy path** on the standalone toolbar and
saved-local editor origin bar: the clipboard receives the complete path before
display abbreviation, including spaces/Unicode, in Preview/Source and
Edit/Preview/Split respectively. The standalone overflow action is equivalent.
Opening/dismissing a menu copies nothing; copying does not reload, edit, change
mode or retarget the document. Hover/accessibility retain the full path, and
untitled editors offer no file-path action. Editor presentation parity belongs
to `EDIT-09`; native clipboard delivery remains CP-06/CP-15 evidence.

`MD-04`'s outline oracle includes unchanged/scroll/resize/scale/font/revision
controls: bounded cached geometry must preserve variable wrapping, all live
heading identities/accessibility nodes and offscreen keyboard navigation.
Visible ink is compared against the ordinary renderer; overflow beyond the
4096-row preparation cap must retain every heading. Shared Preview's reused
heading-position storage must still replace old revision positions.
Source's bounded unwrapped job preparation must preserve every selectable
label, exact syntax/Find formats, wrapping under width/font/scale/theme changes,
offscreen byte navigation, Unicode/CRLF/trailing-space selection/Copy and live
accessibility. Entry/payload/query overflow falls back without hiding text or
truncating Find; snapshot replacement/close releases the actual cached owners.
The Source offscreen-geometry candidate additionally requires complete clipped
shape, intrinsic-size, interaction-sense and accessibility equivalence to the
descriptor-cached ordinary labels. Exact finite geometry is limited to admitted
jobs; width/font/scale/options/revision changes must invalidate it, while every
row and offscreen byte/heading target remain live. Warm normal/narrow 400-section
controls count actual layout requests and cloned-buffer capacities rather than
cache access, with additional bounded metadata accounted separately. Focused
CPU qualification does not close `MD-04`/`MD-06` native gates.
Source/Outline dependency-font metadata admission must precede any clone:
128 entries per map, 8192 cumulative owned String-capacity/custom-family-name
bytes and 256 family-reference capacity slots. Overflow must drop the key and
stale geometry, retain every ordinary live label and exact Copy, and recover
cold then warm when valid definitions return. Borrowed comparison and temporary
key-clone payloads are bounded/accounted separately from label layout work.
The standalone viewer's shared outer-frame paint route must match the actual
Preview/Source caller pixels at narrow/wide widths and 1/1.25x scale, retain live
accessibility/response identities, and use ordinary fallback at reduced opacity.
The callback oracle does not establish completed Markdown draw time.

Automated `MD-04` Find regressions preserve the complete ordered match set,
including long Unicode lines and multiline queries, and compare indexed
Preview/Source highlighting with a full-scan format oracle. The optional
interactive-surface probe measures Find-heavy frames and query construction
separately; it does not replace native `CP-06` qualification.
Table-cell regressions additionally compare the complete galley against an
independent constrained layout at fractional widths and 0.75-3 pixels per
point, allowing only the unused wrap-limit metadata to differ. They require
measured-galley reuse for fitting cells and preserve wrapping, styles, Unicode,
Find formatting and intrinsic size without removing any labels.
Frame-local reuse across Preview tables additionally compares complete live
cell responses/accessibility and clipped shapes against ordinary current
preparation. It counts actual job construction, unwrapped/constrained layout
requests and owned-buffer capacities on the 400-section normal/narrow fixture,
including Find, scrolling and real dependency changes. The 32-entry,
256-byte-input and 64 KiB accounted-galley-payload bounds must refuse complex,
highlighted and over-budget cells without hiding them; later invocations
recover normally. Unicode selection/Copy and offscreen heading navigation
remain live. No persistent galley/font key or native-latency acceptance is added.
The frame-local code-header caption oracle for `MD-04` and the shared Preview
path in `EDIT-09` compares ordinary and prepared rendering of the actual
outline-disabled 400-section fixture: complete clipped shapes, accessibility
nodes/IDs/bounds, live Copy responses, cold/warm and dependency changes, text
selection, source scrolling to the tail and exact per-fence Copy payloads.
It requires one caption preparation rather than 400 only while the actual
painter dependencies match; every widget and code body still runs. These
regressions passed the combined Windows workspace qualification. They prove
CPU correctness, not timing benefit, native clipboard delivery or usability;
the separate synthetic measurement and its adverse controls do not replace
native evidence.

The opt-in `markdown-controls` WARP replay adds four actual `MD-04`
Preview/Source construction and completed-render controls at normal/narrow
widths. The CPU semantic regression verifies rendered-heading versus raw
Source readiness and the last of 400 owned code sections. The replay keeps
same-frame original-renderer pixel guards and separate draw/readback buckets;
it does not cover Find, native input/presentation, scrolling or usability.

For `EDIT-04` and `MD-04`, the shared owned-modal helper lets the Save As/Open
File frame join the backdrop on the installed eligible panel renderer.
One unique complete opaque frame and its original black shadow must retain
fill/stroke/rounding/blur, clipping and every live Modal/widget ID, response
and input. New same-layer shapes matching the actual owned frame rectangle
are the only candidates; preceding or nested non-owned frames,
ambiguous/clipped frames and unsupported/ineligible contexts keep their
fallback. Consolidation retains the newer shared modal implementation rather
than reviving the draft's picker-only wrapper. The existing
`modal_surface_preserves_pixels_responses_and_guarded_fallbacks` regression
uses fresh RenderState ownership per arm at 100%, 125% and 200% scale and
additionally covers independent backdrop/frame diagnostic controls.
Historical eight-picker qualification below remains tied to its recorded
source; it is not evidence for the consolidated head.
Frame attribution disables
only owned frame conversion, leaving the default backdrop live; historical
backdrop attribution disables both owned conversions to retain its original
schema/geometry and one-additional-callback oracle. These test-only controls
are not production environment switches or new native acceptance.

Code-byte navigation regressions for `MD-04` and `EDIT-09` render all 400
fences, prove the tail is initially outside the viewport, then require its
selected row to be visible through viewer Find and the shared editor Preview.
The horizontal child retains the existing target while the vertical target is
forwarded after that child closes. Wrapped-code geometry/offset, selection,
exact raw fence Copy and keyboard activation remain covered. These CPU
interaction checks do not replace native `CP-06`/`CP-15` evidence. Table-cell
byte navigation is a separate, still-unimplemented gap; it is not part of this
code-row repair.

For `MD-04` and `EDIT-09`, bounded snapshot-owned code-line galleys reuse the
shared exact document-layout epoch plus each line's wrap width/alignment/
justification. Complete ordinary/prepared shape, response and accessibility
oracles retain every live selectable Label, including offscreen and newly
revealed fences. Warm controls require zero full-job clones/layout requests
and exact pointer reuse; font/options/style/scale/atlas/reparse, bounded-payload
fallback, Unicode selection/Copy and retirement controls preserve the same
workflow. These are CPU correctness invariants, not native performance or
`CP-06`/`CP-15` acceptance.

## R. Approved text editor and shared document model

`EDIT-01` is resolved by the design decisions recorded in
`docs/adr/0034-shared-mutable-text-documents.md`. Every other edge in this
section is design-approved and not yet implemented: builds must not offer a
disabled or non-working editing promise before the corresponding capability
exists.

| ID | From → To | Action / guard | Oracle | Return | Layer |
| --- | --- | --- | --- | --- | --- |
| `EDIT-01` | `ViewerScopeApproved → EditorScopeApproved` | Review the accepted editing specification and mockups. | Document ownership, identity, conditional publication, freshness, conflict, auto-save, per-view presentation, vi subset, and bounds are all named explicitly; no ambiguous "it is editable now" promise. | Reopen product review before materially widening the approved boundary. | U,architecture; design-approved |
| `EDIT-02` | `Document → Editor` | Open a supported local or SFTP text/Markdown file for editing, including one already open elsewhere. | An editable buffer appears with the document's encoding, BOM, and line endings preserved; opening an already-open file adds a view of the same document rather than a second buffer; unsupported or binary input is refused rather than corrupted. | Close the view or accept its owning window's close; each remaining view is released once and the last releases the document. | P,H,N,U; design-approved |
| `EDIT-03` | `Editor → Editor` | Type, undo, redo, and watch the tab chip and banner; churn history, undo to its retained base, and save at an undone point. | Edits enter one document-scoped history bounded by 2,048 transactions and 8 MiB of descriptors/string capacities/slots; front retirement preserves saved/dirty identity; no-ops preserve revision/redo/coalescing; a fitting edit splits optional over-budget coalescing. The body's private widget history is limited to one baseline plus egui's transient changing state, while small editor fields keep local undo; dirty state is announced by words/chip shape/accessibility, never colour alone; presentation toggles never enter history. | Undo to a retained point, or reload to release history allocation. | P,H,V,N,U; design-approved |
| `EDIT-04` | `Editor → Saved/Error` | Save, and Save As… to a new local destination chosen in the picker; the remote destination remains visibly unavailable. | The write revalidates source identity, metadata, and content digest, captures the current target privately and publishes without overwrite (with a briefly absent name), requires exact security-metadata preservation, retains private manual-recovery versions after ambiguity, and never claims `Saved` for an interrupted publication; cleanup failure after verified publication may retain private staging but does not falsely report failure. The Save As press pins an existing destination by exact handle and binds an absent-or-exact-generation destination expectation, so later appearance/change or an equal-size in-place rewrite with restored timestamps refuses before displacement, refreshes a stale picker listing, and keeps the explanation visible until the next explicit attempt or navigation away. An already-open dirty/conflicted destination refuses visibly without changing disk or either buffer; a clean one supplies its recorded exact generation, or its explicit missing state accepts a confirmed-absent destination, and receives the source buffer/history when the saving view rebinds. Symlink and hard-link aliases resolving to the same loaded file identity share one document through a retained identity handle, and cached secondary aliases plus authority-matched destination documents are revalidated before focus, Save As destination reuse, or rebinding. Save As to a different hard-link pathname creates a distinct destination document because publication splits the entries, rebinds only the saving view, and refuses while the source has pending recovery. A final symbolic link/reparse point refuses without moving it. Unix refuses a shared-writable parent unless it is sticky and current-user- or root-owned, and refuses an extended ACL grant of child mutation, access-policy mutation, or ownership change to another account before staging; self-only and restrictive ACLs remain valid. Windows staging and child creation is native handle-relative, first rejects a parent owner/DACL that permits an unprivileged principal to delete children or alter parent policy. Add/create, generic-write/Modify, parent-delete, and inherited grants remain usable because every private stage/new payload has a protected DACL. Only the current user, LocalSystem, and Builtin Administrators are privileged. One coherent owner/DACL snapshot is captured, and every exact returned handle is verified as non-reparse, same-volume, current-user-owned and protected current-user-only before bytes. Windows parent trust loss refuses and deletes only the exact empty staging object by handle; Unix may retain that empty stage rather than delete through an untrusted pathname. Existing-target replacement preserves owner/group/DACL/audit-SACL/label/resource/scoped-policy/attributes or refuses before staging when `SeSecurityPrivilege` is unavailable, when integrity-stream/no-scrub policy cannot be reproduced, when NTFS extended attributes (including WSL owner/group/mode metadata) are present, or when another required Windows security property is unsupported. Publication and rollback use transient identity-checked move handles, pin the final pathname without delete sharing through verification/cleanup, and keep both a restricted displaced original and an independent current-user-only original byte copy on ambiguity. A manual-recovery notice names the exact retained directory, polling cannot replace it, and the failed save immediately promotes it to an ordered application-level notice without replacing any visible modal; queued or displayed recovery notices block menu, shortcut, and OS close paths until explicit acknowledgement. Bounded overflow preserves 64 additional exact breadcrumbs before surfacing a counted latest-path notice. Asynchronous open refusals are likewise queued from real worker results rather than overwritten. The picker stays available when Save itself cannot run. A process crash or power loss in the absent-name window can leave private recovery versions without startup discovery and remains a CP-15 native/manual residual. | Reload from the origin, resolve/save the already-open destination, confirm Save As again, choose the regular file behind a refused link, recover the named private staging directory, or close without saving. | P,H,N,U,security; design-approved |
| `EDIT-05` | `Editor → Find/Replace` | Find and replace within unsaved text, including replace-all and an indivisible over-budget change. | Search covers the live buffer; match counts and Previous/Next are accurate; replace-all is one undoable transaction. An undo-budget refusal preserves text/revision/saved state/undo/redo, labels the action Change refused rather than Invalid pattern, and shows content-free exact-byte guidance in the existing command-result area; no-ops retain match counts without recording history. | Close the strip; undo an admitted replacement or submit a smaller refused change. | P,H,N,U; design-approved |
| `EDIT-06` | `Editor → PerViewOptions` | Toggle line numbers and fixed columns, set a column value, and narrow the window. | Both are per-view and change presentation only: fixed columns wraps visually at the boundary and never inserts a newline; invalid or zero values cannot apply; the controls stay reachable from the compact options menu when the toolbar cannot hold them. | Restore the defaults from the options menu. | P,H,V,N,U; design-approved |
| `EDIT-07` | `Editor → ViEditor` | Enable vi compatibility, exercise the agreed subset, and try something outside it; exceed the 8,192-key change-recording budget with Insert/Replace or Visual churn. | The current mode is shown as text; the subset behaves deterministically; unsupported commands fail honestly; `:` and `/` never reach the command palette; vi keys yield to Find/Replace fields, dialogs, and IME; a non-vi way to switch it off is always available; `:w`/`:q`/`:e` dispatch the ordinary Save, dirty-close, and Refresh commands. Recording exhaustion releases its key array, preserves accepted edits and gives a visible nonfatal warning for an actual change; `.` refuses rather than replaying a partial or older change. Pure navigation/yank preserves the previous repeat; smaller completed changes restore it; repeat remains one shared undo transaction. The separate undo-storage limit refuses an oversized whole text change with document/history intact and visible content-free guidance. | Complete a smaller change to restore repeat or fit undo storage, or disable vi compatibility from the options menu. | P,H,N,U; partial |
| `EDIT-08` | `Editor → AutoSaveState` | Toggle Auto-save from one view, then edit, lose the origin, and fail a write. | Auto-save is document-scoped so sibling views agree; writes are debounced and coalesced, never per keystroke; the states `Unsaved`, `Saving…`, `Saved`, `Offline`, and `Conflict` are textual; a failure leaves the document dirty with a persistent, actionable error and never claims `Saved`. | Disable Auto-save; changes remain. | P,H,N,U; design-approved |
| `EDIT-09` | `Document → MultipleViews` | Open one document in two tabs via **Duplicate view**, in two windows, and in Split; then move a tab between windows. | Text, dirty state, save generation, conflict state, auto-save, and undo history stay coherent while caret, selection, scroll, find, and view options stay independent; Preview reflects unsaved edits on the next frame with no disk or SFTP round trip; Split shares one view's caret and settings across both panes and reflects unsaved text with no disk or SFTP round trip; a Markdown file opens in Preview in one tab rather than in a viewer tab beside it; moving a tab neither duplicates, discards, nor reloads the document. | Close the extra views; the document survives while one remains. | P,H,V,N,U; design-approved |
| `EDIT-10` | `Document → Reloaded` | Change a clean document's backing file outside fesTerm, and separately save from fesTerm. | The external change reloads every view and preserves position by source or heading anchor where possible, with a brief nonmodal notice and no false dirty state; fesTerm's own save generation is recognized and causes no reload, duplicate undo entry, caret jump, or conflict; a watcher that overflows or is unavailable degrades to manual Refresh and says so. | Restore the fixture and reload. | P,H,N,U; design-approved |
| `EDIT-11` | `Document → Conflict` | Change the backing file externally while the document is dirty, locally and over SFTP. | Every view enters one shared Conflict; Auto-save pauses; nothing is merged or overwritten; Compare, Reload, Keep my version, and Save As… are offered; Keep my version does not itself write, and a later Save is confirmed against the newer generation. | Reload from the origin, or Save As to a new destination. | P,H,N,U,security; design-approved |
| `EDIT-12` | `Document → Unavailable/Offline` | Delete, rename, replace with binary, or remove permissions from the backing file; disconnect and reconnect a remote origin with the generation both unchanged and changed. | The buffer is kept and the source is clearly marked unavailable or `Offline`, with Save As offered where safe; a reconnect revalidates before any upload, resuming only when the generation still matches and entering Conflict when it does not. | Save As to a reachable destination, or close after the dirty-close prompt. | P,H,N,U; design-approved |
| `EDIT-13` | `Document/Editor → RefusedLarge` | Open a document beyond the tested size/line bounds, or commit a change whose undo record exceeds the retained-storage limit. | Oversized opening is refused with its concrete limit and read-only inspection where supported. An oversized indivisible change is refused before text/history mutation, preserving revision/saved state/undo/redo; normal widget, vi and substitution routes visibly explain the content-free refusal. The 8-MiB history budget covers retained descriptors/string capacities/slots, not transient allocation peaks or RSS; no partial or truncated result is presented as success. | Close the surface, open a smaller fixture, or submit a smaller change. | P,H,N,U; design-approved |
| `EDIT-14` | `Editor → DirtyClosePrompt` | Close the last view of a dirty document from the chip, the window, application quit, and vi's `:q`; and close a view other views still hold. | Only the final view prompts; the prompt names the document and its fully qualified origin; Save is the default and focused action, Escape is Cancel, and Discard is an explicit separately worded press that Return never triggers; Cancel abandons the close and leaves every view intact. Accepted view teardown removes that view's text-widget state without clearing a surviving sibling's state. A short viewport scrolls the prompt body and gives all three choices a visible, responsive footer. | Cancel the prompt, or save and close. | P,H,V,N,U; design-approved |
| `EDIT-15` | `Conflict → Compare` | Open Compare from the conflict banner, step through the changes, leave, and try it with an offline or deleted source. | The conflict banner stays pinned with all four actions; both panes are read-only and line-oriented with collapsed unchanged runs, leading `-`/`+` markers, a stated change count, and working Previous/Next; comparing writes nothing and clears no dirty state; a sibling view keeps editing meanwhile; leaving restores the view's caret and scroll; an unfetchable source disables Compare with a reason instead of an empty pane. | Leave Compare; the conflict and the buffer are unchanged. | P,H,V,N,U; design-approved |
| `EDIT-16` | `Editor → SyntaxHighlighting` | Open a source file in a supported language, one in a language with no grammar, and one past the highlighting size bound; then toggle highlighting off. | Colour is presentation only: it never changes the document's bytes, revision, dirty state, or undo depth; the parse is cached per document revision and shared by every view of the file; only the visible range is queried; an unknown language, an exceeded bound, or a grammar failure falls back to plain text and says which, without a dialog; no application or document state is expressed through a syntax colour. | Turn Syntax highlighting off in the options menu. | P,H,V,N,U; design-approved |
| `EDIT-17` | `Application → UntitledEditor` | Choose **New File** from More actions or the native File menu. | A separate blank editor opens immediately with a unique `Untitled-N.txt` identity, explicit unwritten dirty/unsaved state, and `UNTITLED` origin, without a synthetic undo entry or revision bump. Undoing real edits does not mark never-saved content clean. Auto-save is unavailable before a destination exists, and the first Save enters the ordinary Save As flow. No existing New Session, New Window, or Start Local Shell shortcut is reassigned. | Save As to bind the document to a file, or close through the final-view dirty-document policy. | P,H,V,N,U; implemented |
| `EDIT-18` | `SavedLocalEditor → PreviewImages` | Open a saved local Markdown file, including a symlinked filename, in Preview/Split; edit prose around an unchanged image; retarget the alias and reload; explicitly load beyond the automatic reference limit; first Save/Save As/rebind to a different parent or nonlocal origin, fail source resolution, and fail a reparse. | Complete canonical typed local file identity, its loaded parent identity, and the exact loaded generation authorize reads; lexical symlink-file parents, labels and fallback names never do. An unresolvable or replaced local source keeps readable text Preview with a visible image-refusal reason. An ordinary reparse retains completed state only for the same reference kind/class/target at the same index, preserving its admission count and avoiding repeated decode/upload; pending or changed references are discarded. Reload/save/rebinding discards old approvals/cache/receivers before parsing the new generation; stale results cannot populate the new snapshot or use an old directory. Ordinary Save uses the loaded canonical parent (including through a selected symlink); Save As captures the newly selected destination and its absent-or-exact generation expectation. Both retain capability-bound authority through owner-only unpredictable staging, final no-follow target validation, conditional replacement and sync; Windows uses native handle-relative staging/child creation and verifies non-reparse, same-volume, current-user-owned protected handles before bytes; existing Unix owner/group/mode/ACL/xattrs or Windows owner/group/DACL/label/resource/scoped-policy/attributes are preserved without a broader intermediate file; late/partial failure retains all versions for visible manual recovery; and authority is never recovered from a later pathname occupant. Preview uses `MD-05`/`SET-13` policy and the same central image command as the viewer. Failed parsing releases hidden images without reloading the old snapshot. Remote/untitled/history Preview explains the saved-local requirement instead of offering a non-working local-load button. Document bytes, dirty state and undo are unchanged by image work. | Close the view/fixtures, or return to Edit. | P,H,N,U; partial |

For `EDIT-04`, Windows private-DACL creation/publication and explicit
missing-privilege refusal run in the default suite. Audit-preservation and
privileged thread-scoping assertions run in a separate mandatory Windows CI
job; unavailable privileges fail that job. The refusal test removes the audit
privilege only in an isolated child and verifies unchanged bytes/DACLs, no
new audit-capable file and no residual impersonation. This changes validation
organization, not the save or installer privilege policy.

For `EDIT-03`, `EDIT-05`, `EDIT-07` and `EDIT-13`, ordered multi-edit apply,
inverse replay and vi scratch share borrowed-span construction instead of
repeated suffix shifts. Unicode and coincident insertions match the old splice
oracle, one transaction remains one undo, and preallocation byte refusal
preserves history/revision/saved state. Single/equal-length replay stays in
place; length-changing multi-edit replay may temporarily own one extra bounded
result without adding a retained owner. Actual splice/write counts are
automated; native responsiveness/caret/IME, memory peaks and fragmentation
remain separate evidence.

For `EDIT-07`, ready/Normal motions and count prefixes borrow current UTF-8
text without constructing whole-document character/offset indexes. Indexed
and borrowed word coordinates share semantics; large counts stop repeated
work at an unchanged empty-line target. Repeat's final diff streams common
character prefixes/suffixes without two full-document character arrays.
Frozen indexed oracles, mixed-mode/repeat/recording churn and actual index/
local-scan controls preserve caret, action, pending and register state.
Operator/pending, Insert/Replace and Visual fallbacks remain keystroke-local;
no retained cache, limit increase, native responsiveness or RSS claim.

For `EDIT-04`, `EDIT-08`, `EDIT-10`–`EDIT-12`, `EDIT-14` and `MD-06`,
[ADR 0047](adr/0047-bounded-local-document-background-io.md) moves automatic
local freshness/reload/debounced saves into 16 bounded immutable work slots.
Unchanged results have no UI repaint timer or completion wake; focus forces
worker checks without waiting. The app alone applies identity/epoch/generation/
revision-validated results, and saves retain the exact history point written
when later edits exist. Order-preserving removal and tail rotation of unchanged
checks prevent overdue freshness peers from starving each other or autosave.
Close/cancellation cannot discard recovery evidence or allow a queued older
autosave after a newer write. Recovery protection is retained for up to 64
source path/authority records independently of views/notices; completion drained
while closed still protects a later Open and a closed Save As destination.
Acknowledge dismisses the notice, not the write protection or exact breadcrumb.
Protection overflow retains existing records and explicitly refuses all local
writes for the application lifetime, rather than evicting protected sources.
Save/Save As and explicit Refresh/Reload retain synchronous admitted semantics,
but do not wait for a
running background publication: its visible refusal says to wait for completion
and **Retry** (or try Save As again). Ordinary background reads never occupy
write admission. Controlled worker tests cover responsiveness, cancellations,
errors, bounds and exceptional retry; real volume latency, shared-window wake
and packaged/native retry UX remain `CP-15`, without acceptance promotion.

For `EDIT-16` and the fenced-code part of `MD-04`, repeated documents and
blocks reuse only the immutable compiled query for their language. Parser,
tree, text, revision, spans and query-cursor state remain independent across
documents/blocks. The closed grammar set bounds process-lifetime query
retention; first-language compilation and the existing honest size/parse
fallbacks remain. Constructor reuse, full-span equivalence and independent
document/block state have deterministic regressions; setup/first-frame
measurements are opt-in, not a native latency or smoothness qualification.
The `MD-04` code-line projection also advances through ordered spans rather
than rescanning the complete fence for every line. Its roles and source bytes
must equal the full-scan reference across Unicode, multi-line tokens, CRLF,
empty lines and a final unterminated line; no highlight or parse bound is
relaxed to obtain a performance result.

For `EDIT-09` and `MD-04`, shared text-selection regressions distinguish the
press-event anchor from the current endpoint when movement shares a UI frame.
Separate clicks in one batch collapse at the latest press; overlapping controls
retain input ownership instead of starting selection in a label beneath them.
The real editor and Preview/Split prose/table cells retain exact selection and
semantic Copy without mutating bytes; disabled, clipped and modal-covered
widgets do not acquire that selection. Unicode, transformed coordinates,
forward/reverse/Shift drags and ordinary cross-paragraph selection have
deterministic evidence. Native latency, OS clipboard routing and complete
cross-widget batching remain unqualified.

Accepted ADR 0046 adds an exact complete-frame pixel oracle for eligible
`EDIT-09`/`MD-04` document surfaces without changing input or document ownership.
The host shares the bounded prefix image and rejects mutable/unknown inputs.
CP-18 now records fresh source/test-binary-bound all-miss evidence from
Windows x64 run 38100443816; all three independent ABBA controls passed.
Final integration review on PR 411 accepted the bounded architecture on
2026-10-28. Hardware, device recovery and broader native latency remain
pending. Application hashes cannot identify the separate test executable;
hosted timing is not physical-latency evidence.

## Coverage map to the GUI design

The separately ignored `profile_small_preview_navigation` adds a small-fixture
performance protocol for the shared `MD-04`/`EDIT-09` Preview pane. Stationary,
wheel, page-unit wheel and heading requests retain actual scroll-offset
change counts, frontend build/tessellation and completed offscreen WARP costs.
It adds no product action, keyboard-paging claim or native qualification.
The protocol is documented in `validation/windows-warp/README.md`; execution,
source-bound comparisons and CP-18 physical/native evidence remain separate.

This index prevents a design section from becoming unreachable merely because
it has no implemented control yet.

| Design section | Graph coverage |
| --- | --- |
| Product posture and core principles | `ROOT-*`, `NON-01`, `VIS-01`, all privacy oracles |
| Root application states / viewport / window ownership | `ROOT-*`, `PRIV-01` |
| Session Launcher and lifecycle | `LAUNCH-*`, `ROOT-03..06` |
| Primary layout, chrome, context menus, platform menus, About, status | `WIN-*`, `MENU-*`, `TERM-08`, `CHIP-*`, `SET-02` |
| Tab model, identity, icons, states, overflow/wrapping | `CHIP-*`, `BELL-*`, `VIS-01`, `A11Y-01` |
| Local / SSH / Serial creation | `LOCAL-*`, `LAUNCH-*`, `TRUST-*`, `AUTH-*`, `SSH-*`, `SERIAL-*`, `SFTPG-*` |
| Profile editing | `PROF-*` |
| Settings / configuration recovery | `SET-*`, `CONF-*` |
| Workspace restore/failure/identity | `WORK-*` |
| Diagnostics, Inspector, errors, reconnect/history/privacy | `INSP-*`, `DIAG-*`, `ERR-*`, `SSH-03..05`, `HIST-*`, `GEN-01`, `PRIV-*` |
| Contextual notification and persistent status bar | `STATUS-*`, `SET-02` |
| Visual language, color, density, typography | `VIS-01`, `TYPE-01`, `A11Y-03`, `WIN-03` |
| Terminal typography, scheme, cursor | `TYPE-*`, `ZOOM-*`, `SCHEME-01`, `CURSOR-01` |
| Keyboard, palette, search | `KEY-*`, `PAL-*`, `SEARCH-*` |
| Clipboard, IME, paste | `TERM-03`, `TERM-06..07`, `PASTE-*` |
| Scrollback, background output, links, bell, mouse, focus | `HIST-*`, `TERM-02/05`, `BELL-*`, `CHIP-01`, `INSP-04` |
| Fullscreen/focus mode, closing/quitting, OS title | `WIN-04`, `FOCUS-*`, `CLOSE-*`, `STOP-01`, `QUIT-*`, `PRIV-01` |
| Privacy and drag/drop | `PRIV-*`, `DROP-*` |
| Accessibility and selection | `A11Y-*`, `TERM-03/04` |
| Responsive behavior | `K11`, `WIN-03`, responsive variants of `PAL-01`, `INSP-01`, `PASTE-08`, `CLOSE-01` |
| Populated Launcher | `LAUNCH-07` |
| Approved native Markdown viewer | `MD-*` |
| Approved native text editing | `EDIT-*` |
| Validation and iteration | The execution protocol below plus `VIS-01` |

## Exploration walks

These walks cover the graph efficiently while always returning to a known
state. A manual/native evidence run records each edge separately even when one
walk shares setup.

### Walk 1 — empty root to local terminal and back

```text
K0 --ROOT-01--> K1
   --LAUNCH-01--> K1
   --ROOT-05--> K2
   --TERM-01/02/03--> K2
   --PAL-01/03/04--> K2
   --INSP-01/02/04--> K2
   --CLOSE-01/02--> K2
   --CLOSE-01/03--> K1
```

### Walk 2 — multi-surface identity and reversible organization

```text
K2 --ROOT-03--> K3
   --ROOT-06--> MultiSurface
   --CHIP-01/03/04/05/06/07/08/09--> canonical K3
   --SET-01/02--> K3
   --ROOT-04--> K2
```

Every rename/move/layout mutation is inverted before the next probe.

### Walk 3 — risky input without accidental effects

```text
K2 --PASTE-01--> K2
   --PASTE-02/05--> K2
   --PASTE-02/06--> K2
   --PASTE-04/07--> rebuilt K2
   --TERM-06/07--> K2
```

Clear the disposable clipboard after every edge. The PTY oracle uses only
hashes/counts outside the guest.

### Walk 4 — history, attention, and terminal ownership

```text
K5 --HIST-01/02/03--> K5
   --HIST-04--> K5
   --CHIP-01/BELL-02--> K5
   --LOCAL-05--> K6
   --HIST-06--> K6
   --CLOSE-04--> K1
```

Run the mouse portion once with reporting off and once from `K4`.

### Walk 5 — SSH safety path

```text
K1 --LAUNCH-02/04/05--> K7
   --TRUST-02--> SshDestination --LAUNCH-05--> K7
   --TRUST-03--> K8
   --AUTH-01/03--> SshDestination --LAUNCH-05/TRUST-03--> K8
   --AUTH-02--> K9
   --SSH-01--> K9
   --CLOSE-01/02--> K9
   --SSH-02--> K6
   --CLOSE-04--> K1
```

### Walk 5a — persisted and changed host-key trust

```text
K1 --LAUNCH-02/04/05--> K7
   --TRUST-03(remember)--> K8 --AUTH-02--> K9
   --SSH-02--> K1 --LAUNCH-05--> (reconnect, TRUST-05, no prompt) --> K9
```

```text
K1 --LAUNCH-02/04/05--> K14
   --TRUST-04(cancel)--> SshDestination
```

### Walk 6 — restore, configuration recovery, and privacy

```text
K0 --CONF-01/02--> K1
   --WORK-02--> K10
   --WORK-03/01--> K10
   --PRIV-02--> K10
   --WORK-04--> K1
```

### Walk 7 — native window and accessibility sweep

For each platform, repeat `K1`, `K2`, `K3`, `K6`, `K7`, `K8`, `K11`, and
`K12` through `WIN-01..04`, `MENU-*`, `A11Y-*`, `PRIV-01`, and `VIS-01`.
Restore window bounds, scale, accessibility settings, and focus after each
edge.

## Execution and evidence protocol

1. Record candidate SHA, platform/desktop/display metadata, driver version,
   checkpoint, edge ID, invocation route, and capability guard.
2. Prove the checkpoint using semantic and content-free state before acting.
3. Perform one edge. Do not combine independent actions into an unobservable
   macro.
4. Assert application semantics first, transport/grid facts second, pixels
   third, and human usability judgment last.
5. Follow the declared Return edge and prove its known state. A failed return
   is a separate failure, even if the forward action passed.
6. Capture screenshots only for edges marked `V` or on failure. Sanitize them
   under the existing evidence policy.
7. Reduce reproducible failures into the lowest deterministic test layer.

Automation definitions should reference edge IDs and semantic operations,
never embed arbitrary commands. The six initial VM packages in
`ui-test-plan.md` map naturally as follows:

| VM workflow | Primary graph edges |
| --- | --- |
| `session-lifecycle` | `ROOT-*`, `LOCAL-*`, `CHIP-01`, `CLOSE-*` |
| `paste-safety` | `PASTE-*`, `TERM-03`, relevant `A11Y-01` |
| `inspector-context` | `INSP-*`, `DIAG-*`, `ERR-*` |
| `history-navigation` | `HIST-*`, `SEARCH-*`, `TERM-04/05`, `GEN-01` |
| `native-chrome` | `WIN-*`, `MENU-*`, `PRIV-01`, responsive `VIS-01` |
| `accessibility-traversal` | `A11Y-*` plus semantic checks from every package |

The manual registry remains the evidence dashboard. Its scenario groups map to
this graph as follows:

| Manual scenarios | Action-graph edges |
| --- | --- |
| `AS-01..08` | `ROOT-*`, `LAUNCH-*`, `CHIP-*`, `KEY-01`, `CLOSE-*`, `QUIT-*` |
| `TI-01..07` | `TERM-*`, `HIST-*`, `INSP-*`, `DIAG-*`, `ERR-*`, `TRUST-*`, `AUTH-*`, `SSH-*` |
| `PS-01..10` | `PASTE-*`, applicable `TERM-03/08`, `A11Y-01`, `PRIV-02` |
| `NP-01..06` | `WIN-*`, `MENU-*`, `A11Y-*`, `PRIV-*`, `VIS-01`, `TERM-06/07` |
| `CP-01..11` | `SET-*`, `CONF-*`, `PROF-*`, `WORK-*`, `AUTH-04`, `SERIAL-*`, `MD-*`, and capability-specific deferred edges |

## Completion rule

The GUI design is graph-covered when every row in the coverage map resolves to
at least one edge, every edge has a declared checkpoint and safe return, and
every applicable edge has automated evidence, qualifying native/manual
evidence, or an explicit capability-blocked result. “Control not found” is a
valid failure or deferred result; it is never permission to skip the design
branch silently.

## Proposed host-based Dev Tunnels (ADR 0084)

The [HOST contracts](host-protocol.md) provide codec, identity, authorization
and budget evidence for `HOST-01`–`HOST-03`. Client-local metadata/commands and
explicit-browse state add evidence for `HOST-01`/`HOST-02`. Their end-to-end
native GUI/mobile acceptance remains deferred behind endpoint/session-control and
security review in [#681](https://github.com/fes/fesTerm/issues/681), not accepted
behavior. Experimental desktop Profiles manages saved recipe metadata offline
and now exposes a separate foreground review path described below. Existing TUNNEL edges
retain their current coverage until explicit migration. The single
`host-protocol-owner-contracts` trace group combines these evidence sets.

For `HOST-02`/`HOST-03`, ordinary mobile original recovery uses the trusted
index/vault retained by discovery, never a profile-path reconstruction. Advanced
iOS/Android recovery retains native-root/profile identity validation. Mismatched
legacy/native indices and cancelled accounts still refuse without repair.

For `HOST-02`/`HOST-03`, Android protected-original publication keeps a durable
reservation marker while exclusively creating and syncing the complete native
base. Marker-visible state refuses read/update/delete and cannot become absence;
collision/failure never grants replacement or clears uncertain originals.
The earlier hard-link publisher is blocked by Android SELinux, including ordinary
put. No hard link/replace-capable rename or authority relaxation is permitted.
The isolated API35 publication/factory evidence remains separately attributed;
host tests, compilation and source gates are not substitutes for actual native
execution. The bounded Native-index evidence below adds no full-device/HOST
workflow acceptance.

The separate fixed debug-only `NativeIndexForgetSmoke` now supplies bounded
`HOST-02`/`HOST-03` native evidence at exact `ad219ad7`, not a new product action:
actual API35 native receipt/encrypted-payload storage and same-root production
reopen, retained-store Forget review, stale-record refusal and unrelated-original
preservation pass **1/0/0, 16.386s**, new campaign exit0, enforcing before/after.
The first campaign remains exit1/missing-post despite its case PASS; a corrected
private collector, not production code, supplies the separate new evidence.
Its synthetic uncertain peer is only in-memory test composition; fixture-only
confirmation does not exercise GUI/default-No consent or account/privacy/pending
fences. Full HOST/provider/vault-auth/cold-start/app-lock acceptance, namespace
rotation/different-native-namespace proof, API36 runtime, physical devices and
TEE remain excluded. See the [sealed evidence](adr/0084-host-based-dev-tunnels.md#android-native-indexforget-runtime-evidence).
The completed root-factory case is unchanged; required CI for this docs-only
successor remains UNRUN, not inherited from `406ca499`.

The portable selected-host `host_client` executor adds actual native-vault/
relay/role-proof composition, bounded inventory and frontend-confirmed
existing-generation adoption. Its executed `selected_host_*` tests are not
desktop/mobile GUI coverage. The exact client/core union now passes all fourteen
owned native SSH/PTY fixtures on actual rustc 1.98.0, including the combined
collector, scope/snapshot acknowledgment and actual stored-frontend output/
isolation oracle. This is separate automated qualification, not native GUI or
vault acceptance. The protected remote-client approval receipt
loader now derives only from an explicitly reviewed host-local full binding and
independently confirmed pin, with a private local pending-reference journal and
separate native-key preparation. Host-local owner approval is still a distinct
action. Public-key fingerprint display uses the canonical client-safe
`owner_auth` formatter; it does not enable host-local owner enrollment or
lifecycle features. The compatibility reexport retains the host-local API
without duplicating formatting. The explicit Create/Ensure continuation checks
fresh capabilities and protected permissions, retains the original issued action
for in-process retry, and uses the same frontend snapshot/adoption path.
HOST-01/02 remain partial. The subsequent opt-in shared mobile `host-clients`
route adds explicit account-scoped discovery/refresh, protected owner review,
inventory, Create/Ensure and installed-frontend adoption; it cancels HOST work
from native callbacks without another frame. Non-relay receipt crash/race
regressions cover staged atomic no-replace
publication, inert abandoned staging and exactly-one-key recovery; malformed
finals remain Storage rather than absence. These do not prove native vault or
actual jetsam behavior. Framed mobile tests and the
separate signed-SSH/native-PTY adapter fixture are automated evidence. Combined
source `c5f2d024` passes all sixteen individual actual-helper routes once,
with fresh private1.98 helper-copy hashes preserved before/after each command,
and links the Simulator binary; the a13a 2/14 native RED is retained separately.
These do not establish physical mobile/native-vault/GUI acceptance.
Local Settings/Remote Access,
sharing, durable client-action reconciliation and native acceptance remain open.

HOST-01 / HOST-04 normal Enable and Check host process review uses human task
headings and action buttons, with account/shell-access disclosure retained.
Advanced exposes installation/epoch and exact-bundle mechanics. Confirm and Not
now still dispatch the existing typed Confirm/Dismiss intents; no label authorizes
work or bypasses complete current-snapshot/draft/owner-revision checks.

HOST-01 enabled Settings show protected current-epoch last-run history separately
from current connection readiness. **Check host process…** uses the existing
reviewed native observation action; refresh retires a previous process observation.
Disabled or stale runtime history never becomes enabled or ready.

HOST-03 initial recovery uses the separate single admitted snapshot transaction
(8 MiB existing codec ceiling), preserving live queue/control budgets and full
terminal state. Busy or Incompatible before snapshot publication leaves the
original generation intact; cancellation retains late reader/frame/adoption
ownership until buffers are released. Native/mobile acceptance for the corrected
signed route remains separate from portable codec/budget tests.

HOST-03 live history changes above 512 KiB are refused locally before queuing;
the current attachment remains usable. The server's malformed/over-limit wire
refusal and the separate recovery snapshot budgets remain unchanged.
Tunnel views constrain their calculated grid before resize dispatch to the
existing 256×128 wire bound; SDK requests outside it fail locally without
retiring the current attachment. Local/SSH view sizing is unchanged.

HOST-02 Start completion may reobserve only ancillary RunHistory/WouldBlock
under the original native-operation deadline, with full scope and cancellation
checks. It neither repeats Start nor settles an earlier uncertain checkpoint.

The mobile HOST-03 viewer shows **Connection closed** with plain guidance to
reconnect to the same session, input paused, and bottom **Reconnect** and
**Close** actions. Ordinary previously adopted live HOST tabs arm one automatic
Attach when returning to an unlocked, foreground, visible active terminal; other
screens and background tabs do not start work. Both automatic and explicit
Reconnect refresh the same account and known provider locator, require the full
original host identity and exact Running logical/generation, and attach without
takeover. Missing/replaced native key state refuses without key bootstrap.
Failures stay in the same viewer; Close only retires this attachment. Existing finite attachment stage/category/I/O detail and the
unknown-not-absent/original-action warning remain in the existing terminal-menu
diagnostics without navigating Back. Synchronous HOST input or immediate
viewport-resize admission refusal also retains the finite `full`, `closed` or
`too-large` category before cancellation (`invalid-dimensions` for an unrepresentable
viewport). Closed retains an already available finite HOST lifecycle cause, or
explicitly reports unknown. No input content, lengths or queue-capacity values are
included; refusal still disconnects without continuation or replay. Generic closure does not infer a background
cause. Reconnect never Ensure/Creates, replaces a generation, replays input, or
bypasses privacy/account/context cancellation. Shared-profile tabs use the matching advertised profile name as display
metadata, with the prior generic description as fallback. Portable framed EOF
and viewer regressions are not native connection acceptance.

For the mobile HOST-03 review surface, fingerprint, multiline connection details
and profile/session inputs publish the shared native field document instead of
using a bare system-IME editor. Pairing field identities include the selected
account, locator, recipe and host; native edits still clear prior consent and
inventory before any action can dispatch. Display-only host labels and saved
hints prefer a bounded description, then name, then locator. CPU regressions
cover targeted input, context identity and consent invalidation. Native hardware
keyboard, software keyboard, multiline paste and first-contact review remain
MOB-06 / TUNNEL-11 acceptance checks, with Simulator versus device recorded.
The subsequent shared Session adapter consumes bounded frames with event-loop
wakes, preserves recovery ordering and uses correlated detach. Typed desktop
installation checks the originating editor and account credential before work;
configuration adoption cancels removed/rotated accounts. Its privileged command
is produced only after the reachable `Review and connect…` recipe action,
foreground consent, exact account confirmation, HOST-only selected resolution and
authorized inventory selection. Rendering/save/import remain offline. The
original twelve selected-host tests and subsequent protected receipt, selector,
reachable-button and foreground fencing regressions are headless evidence, not
native acceptance. The prior Rust 1.97.1 desktop qualification used
`--ignore-rust-version` and remains diagnostic. Named Rust 1.98.0 union
qualification is recorded separately in `milestone-progress.md`, without
changing the global default, package versions or these acceptance boundaries.

### Historical runtime component checkpoints

The following component results retain their original fixed-source boundaries;
they are not automatically qualification of the later client/core union.

HOST-01–03 additionally have an opt-in source implementation of actual
SSH-stream owner challenge/proof framing and control/terminal dispatch
(`host_runtime`). Four passing native TCP SSH tests cover control inventory,
terminal negotiation, revoked policy, cross-connection proof replay and aggregate
admission/frame bounds. The qualified session correction, consuming
protected enrollment and actual multi-session daemon round trips remain pending;
this adds no GUI transition or installed endpoint and does not change P/H/N status.

HOST-01–03 also have protected enrollment/native-vault-reference fixtures.
Actual pinned SSH proof helpers bind the signed connection and role-ordered
channel IDs, transferring authority only with that exact stream. Failure retains
the unauthenticated stream for bounded denial and close. These are tested
helpers, not authenticated endpoint coverage; first-connect controls/native
vault qualification remain deferred.

The unexposed dispatcher/client now enforce negotiated operation flags,
preserve correlated Busy/uncertain refusals, separate idle/exchange deadlines
and retain reply capacity through publication. HOST-01–03 retain the same
partial status; native effect fixtures use an explicit cfg(test)-only backend
advertisement, not production capability widening.

The unexposed paired terminal module adds bounded adoption/correlation, frame
and byte-budget, no-replay and FIFO-turn fixtures for HOST-02/03. Native
fixtures passed all nine owned control/terminal cases at `1a66a935`, including unchanged
old-writer progress while a takeover candidate waits and independent control
under slow output. The bounded nonblocking candidate fixes the former native
stall. Endpoint qualification still requires the backend hotpath/history work.
Actual consuming owner-channel integration and all H/N gates remain deferred.
The current source union awaits its own native-nine/clippy and cross-family
antagonist qualification; the older result is not transferred automatically.

Additional paired control fixtures bind issued creation operations across
reconnects, refuse account/endpoint/host changes before writing, reject
missing/forbidden or wrongly echoed scopes, and preserve privacy-filtered
Unknown targets alongside healthy inventory. HOST-01–03 remain partial.

HOST-05 Linux sign-in retry is restricted to typed login-proof unavailability
(reserved CLI exit 75, `Restart=no`/`RestartForceExitStatus=75`). Bundle/current
owner validation precedes login admission and is refreshed before retry.
Disabled/StopRequested/CleanupPending, missing/revoked/changed consent and
cloud/bundle/other failures never authorize automatic retry. HOSTSETUP-01 must
still verify real-manager behavior and OS logout/cgroup survival independently.
The ignored Linux-only `linux_login_native_read_only_logind_proof` prepares
direct production login1 observation under explicit ordinary-UID/expectation
inputs and an exact-one selection guard. Query errors are never negative
evidence; source/portable checks and Linux compilation are not native execution.
This read-only smoke leaves transport/manager/logout/daemon-survival gates open.

The composed HOST-01–06 contract is the detailed table following the current
Setup and private-sharing sections. Setup never implicitly enables sharing
or End; earlier per-slice summaries do not override the combined contract.

HOST-03 also has isolated exact-generation native End confirmation: protected
authoritative absence of a previously bound generation plus fresh End permission
may produce the existing Ended reply. StopRequested remains uncertain. The
ephemeral observation is rejected by non-End authorization/publication and by
lease storage; missing, unbound, retired and replacement records do not qualify.
One new real SSH/native-helper case resolves its original End; the existing
replacement and retirement cases retain their separate source attribution.
Native-vault, GUI/device and installed-service acceptance remain open.

Primary `HOST-04` Setup explicitly acquires the exact trusted build/native-target
official bundle on the bounded worker. Version/target and acquisition status are
visible; no manual paths are required. Advanced signed local files are separately
selected, never a download/sign-in/vault fallback. Owned authenticated bytes flow
directly through existing native publisher/staging/controller admission. Fresh
account/full-snapshot/epoch/settings/observed-policy-revision and cancellation
guards fence acceptance; synchronous verification is not CPU-preempted. 404 is
NotPublished with no older/latest/schema-1 retry. Mock fixtures do not qualify
genuine release availability, real native install/vault/cloud, endpoint Ready
or usability. Setup alone never shares a shell.

HOST-04/HOST-05 Windows registration retains raw task XML and checked native
security. A submitted, unobserved reservation may adopt only an exact native
re-preparation of its original definition under the original receipt CAS,
including Scheduler's security-descriptor insertion. Existing observed snapshots
are unchanged; this reconciliation never recreates or starts the task.

**Private-session sharing child — controlled source integration, not native acceptance:**
`HOST-03` routes exact connected-local review → explicit private Bind → separate
explicit Switch, original-operation status Resume and exact Release/irreversible
rollback. The bounded worker delegates the agreed protected native-vault core
adapter at immutable `defece877`; no widget, profile metadata or PID authorizes effects. Central-command
and live-target fences cancel stale review, while independent exact-operation
reduction covers queued/late results without touching the original frontend or
PTY. Refresh/owner review cannot retarget prior sharing consent. Older/unknown
sources still refuse. Reviewed recovery explicitly selects the reviewed session
and typed original operation; status-group actions retain their displayed
target/operation independently. Missing/malformed/stale reviewed recovery
refuses, and unknown IDs never fall back to Bind or Switch.
Model/render and real caller refusal oracles are distinct
from the shared adapter's controlled NativeVault-fixture/native-daemon proof;
neither qualifies actual native-vault, installed endpoint, GUI or usability.

Detailed contract and fixture coverage:

HOST-03 lease maintenance and Detached receipts may wait within the existing
15-second admission budget only on pre-effect Busy, with fresh protected policy
and generation fencing on every attempt. Cancellation and other refusals remain
final; possible mutation, input/adoption or receipt publication prevents replay.
Owned terminal fixtures require actual adoption, isolated bytes and exact
Detached replies; pre-snapshot Busy and partial read-only inventory are bounded
readiness states, not success, absence or installed/native qualification.

| Edge | Transition | Action | Invariants | Recovery | Coverage |
| --- | --- | --- | --- | --- | --- |
| `HOST-01` | Launcher → host → authorized inventory | First New Session → Dev Tunnel entry shows Find & Connect with account/hosts beside sign-in/loading/empty/error detail, before selecting a host; automatic account-scoped host directory on opening the normal browser or completing sign-in in the foreground; explicit Refresh after failure and host expansion for authorized inventory; local profile editors remain offline | Captured account/credential, request/tab, privacy and cancellation fences; Mobile device-key failure Details preserve the short notice and add only finite stage/class/inner operation/I/O kind/known errno, never paths or key data; no diagnostic-driven repair or replacement; expired refreshable Desktop credentials renew under the existing account lease only after verified native removal of old refresh authority, then verified same-account replacement; uncertain completion requires explicit sign-in without replay or device-flow fallback. One automatic directory attempt per captured account, no browser launch or host-inventory fan-out on paint; shared/private publication checks remain authoritative. ADR 0086 ordinary connection integration is pending: provider-admitted encrypted route, fresh creator-only policy and device proof replace manual first-contact pairing in the normal flow. Advanced owner proof retains its separate native-vault and bounded protocol checks Mobile Back returns to discovery even for stale saved profiles; no duplicate host-selection action. Full diagnostics and advanced owner setup stay under Connection details. Saved session request review stays context-gated and never replays a request. | Sign-in completion resumes directory discovery only for the still-open foreground browser; stale, closed, changed-account and cancelled results cannot publish. Errors retain useful results and require explicit Refresh; no manual fingerprint/JSON fallback in the required normal flow. Choosing another stored account for new discovery never retargets independently bound live tabs | P; automatic-directory worker/model/render and legacy framed/auth regressions; ordinary capability/host-expansion integration and all normal cloud/native-vault/GUI/device H,N acceptance remain open |
| `HOST-02` | Local recipe → resumed/new remote shell | Offline save/edit/duplicate/import/export/delete; separate foreground Connect/Create/Ensure and protected original reopen; computer-level host profile registration; running sessions first with exact Connect; separate capability-gated New host shell; separate default-No local Forget | Public metadata grants no authority; fresh protected context/capability/launch/lifetime consent; stable host/account/logical IDs and fresh duplicates; explicit future-only retarget edits never transfer protected approval or alter issued actions; deletion preserves shell; remote catalog Connect resolves the host-stored recipe only when no exact logical live session exists; local Connect uses the same protected logical namespace and exact generation even when remote creation is OFF; local restoration never creates; profile-scoped creation stays separate from generic creation; authoritative absence/current creation permission; exact generation; original UUID/epoch/body before wire, snapshot before activation, no input replay | Failed saves retain state; mobile skips/reports invalid entries; typed conflicts/Unknown never create or replace originals; stale profile revisions refuse and disabled entries grant no remote access; missing/conflicting catalog state never starts a legacy sibling; no startup retry/sign-in, ambiguous selection or duplicate spawn; local Forget abandons only selected retry history, never remote absence or replacement consent; 16+16/64KiB bounds remain | P; metadata/command, protected-store/framed/reopen, local Forget and per-source actual SSH/helper/PTY fixtures; integrated native-vault/device/GUI acceptance remains open; start failures add fixed lease/fence/manager/observation stages with original kind/known errno, preserving result/deadline and forbidding automatic replay |
| `HOST-03` | Session → shared/detached/ended | A displaced original Desktop Local persistent view routes explicit Reconnect to a Cancel-default Take back review of its captured tab/lifecycle generation and exact native runtime/PID/generation/endpoint; Confirm takes back once in place through local IPC after an occupied-identity refresh, while ordinary reconnect remains resume-only, input is discarded and snapshot adoption gates writer displacement; stale/closed/replaced views refuse and activation never steals. Profile export binds one supported authenticated existing local shell; reversible publication Off/On preserves its runtime root, generation and writer; an explicit On for an already active bound profile reauthorizes against fresh same-host policy after an upgrade, without rewriting the immutable binding or relaxing initial Bind/Switch epoch checks; explicit live-profile export waits only for lock acquisition within one bounded deadline, rechecking cancellation/current authority before effects, and never retries publication or saving on generic Busy; unsupported/ambiguous sources refuse without recipe substitution; exact local persistent generation review; private Bind, separate Switch, original-operation Resume/Release/rollback; host-created exact End and original-End reopen; correlated Close/Disconnect; separate default-No local Forget | Private by default; native registry snapshot reads reopen at most four times only after proving atomic inode replacement and revalidate all private checks; no launch replay or permission repair; protected connected-local provenance/current NativeVault authority, never metadata/PID authority; imported/private bindings cannot native-End even when Absent; End requires fresh exact protected host-created generation authority | Reviewed recovery uses reviewed target/typed original, status controls retain displayed target/original; no implicit Switch or replacement grant; exact reduction preserves frontend/PTY/lifetime; only correlated Ended settles exact originals, StopRequested stays uncertain, stale detach cannot affect replacement; local Forget removes only selected local retry history, not End or remote settlement | P; current sharing/recovery/lease/refusal, local Forget and per-source protected-original/SSH/helper/PTY evidence; integrated native-vault/device/installed endpoint/GUI acceptance remains open |
| `HOST-04` | Unconfigured/disabled → enabled host | Settings → Dev Tunnels → Remote access › one desired-access switch with automatic protected setup; editable friendly name initially seeded from the OS hostname; signed helper/account and explicit ProviderOwner policy for normal account access; advanced manual client approval remains separate | Shared origin/account/OS-user authority; first Windows Enable may initialize only missing app-owned default LocalAppData ancestry through existing private no-follow primitives, never rewrite existing ACLs or adopt foreign/recordless state; full-snapshot/settings/epoch CAS; bounded primary plus independent revoke worker; native vault only; creation and sign-in startup off by default; zero shells; native process/history never Ready  Missing ordinary-access fields remain OwnerOnly; package update never enables provider access. Post-manager/final lifecycle reads wait only for Busy within the original native budget and full captured snapshot, without replaying manager or credentials. Final Disable confirmation shares its existing completion deadline, rechecks the full stopped snapshot and holds runtime exclusion through publication; Busy never replays native stop, revocation or cloud work. Reviewed mode change requires Disabled and exact settings; newly reviewed one-to-eight Allowed locations and optional Start in are separate; absolute/~ owner input resolves in the worker to a protected virtual directory. Enable review names the start and Up boundary or the location chooser. Start-only edits preserve the historical singleton read contract; explicit allowlist review states the ordinary-data read scope. Remote permission drafts apply only through Apply settings; rooted read/write/delete permissions require approved foreground policy, delete is default-off and requires write; interactive shells run with the HOST OS user’s privileges, without an OS sandbox.  Explicit Advanced profile-only recovery is offered only from protected-storage/unobserved scope: read-only review, Cancel-default Confirm/Resume, private original-byte plan and fresh Disabled/unbound lifecycle, sharing off, no native/cloud/session effects or automatic On. Unknown/duplicate/history/foreign facts refuse; completed plans are evidence only. | Reconfirm edited/stale consent; cancelled workers retain admission and original issued scope, late results cannot grant; explicit recovery, revoke/drain disable and typed manual cloud-cleanup guidance preserve drafts/daemons; no browser/DELETE or uncertain removal target  Recovery Cancel keeps current data; partial completion needs read-only Check again and explicit Resume. Stale root/draft/review cannot confirm; admission drains before reuse. | P,H,N; protected policy/migration, reviewed normal Enable consent and controller/service regressions; complete ordinary integration checks, fresh signed bundles and native qualification remain open |
| `HOST-05` | Headless package → configured service | Configure/status/acquisition/staging/native qualification; explicit setup → public owner context → host-local approve-owner → run/run-status; service-status/disable/cleanup-local/uninstall/recover-cleanup; authenticated stopped update/update-status | Shared origin/account/exact-owned receipt policy; disabled configuration, zero-shell access-off setup; independent default-No creation/end/temporary, temporary never creates; exact signed bundle/helper and fresh vault policy; initial child startup retries only installation/service-lease WouldBlock within a fixed2s window with fresh full original snapshot/current consent and cancellation, never manager Start or cached permission; watchdog retries installation contention, never cached permission; update strictly newer current release + explicit signed from-version, existing identity/binding, stopped host/runtime, protected old/new native reservation; history/native Running/cloud presence is not Ready; Linux UserSignIn requires current-logon proof | Revoke before exact native stop/runtime-lease release; never-published absence requires full lease/phase/epoch/instance fences and no replacement history, including Committed/Aborted journals; status stays no-observation; corrupt/foreign/uncertain evidence is not absence; update Prepared/Applying retains unknown old/new state, same-intent retry only, no automatic enable/rollback/repair or daemon kill; partial-update cleanup reconciles both resources; unsuccessful cloud CleanupPending/deletion remains separate | P,H,N; core removal fixtures retain explicit fake cloud/account/native contexts, real Services/private lifecycle and a panic-on-manager runner; update cores use typed fake native/network/credentials and synthetic signatures; coupled daemon launches authenticated old cached entry in installation namespace, preserving PID/generation/endpoint, frontend/control and helper path/bytes with negative controls; current-source binary tagged old is not genuine older-release/publisher/native switching or Windows account acceptance; separate client trust/index/chooser, first bootstrap, platform and cloud-deletion gates remain |
| `HOST-06` | Existing installation → updated/migrated host | Desktop Settings Remote access and startup → automatic exact protected Disable/Update/restore of approved On/Off intent; collapsed Details retains exact manual recovery; authenticated stopped update; owned inventory/preview/reservation; separate owner approval; current-daemon bind/switch/resume/defer/exact release/rollback | Exact signed old/new artifacts; protected source/account/key/claim/namespace/generation, owner/principal/issuer and preview/destination epoch; no grant expansion or frontend acquisition; private maintenance intent checkpoints each exact substep; uncertain in-flight work never infers success or replays; explicit Off remains usable; live stop requires separate default-No exact-generation consent, never setup/sharing/migration consent | Same-operation immutable binding/activation/release intent; revoke before exact release/claims rollback; retain cleanup/revocation evidence and legacy use; old helpers defer without restart/create; manual provider review does not complete removal | P: stopped-update, authenticity/publication, receipt-bound guidance, reservation/authentication/recovery fixtures; controlled current-source live binding/frontend/PTY is separate from genuine cross-version/installed Windows/macOS/Linux switching, cloud/vault/GUI acceptance |

For `PROF-01` / `HOST-02`, desktop Profiles omits the repeated heading/subtitle.
Search and New Profile introduce the table, with the compact Dev Tunnel profiles
route below them. The distinct offline host/session recipe list remains reachable;
the entry does not connect or change saved metadata.

`HOST-04` / `HOST-06` expose **Diagnose & repair** outside Details. **Refresh status** on an uncertain result starts a read-only observation. Labeled retries for enabling or turning off access use the existing reviewed operation path. Repair details keeps version and reason available behind the consent summary.
One explicit request captures the protected host and current access choice,
refreshes on the admitted worker, and automatically restarts only an unchanged
approved stopped/failed host with the current recorded release and unchanged
policy. Starting receives at most twelve further observations, not another Start.
Off with absent/disabled/removed state remains off without installation. Upgrades,
permission edits and retained maintenance use the visible existing Review/Confirm
path; uncertain effects require exact-operation recovery or a finite refusal.
Scope changes, cancellation and Off retire the continuation; no permission,
vault, identity or durable-shell reset is introduced. Reported Listening is
historical local evidence, not endpoint acceptance.
Reviewed repair refuses a retained policy that differs from the displayed
approval before any native effect or journal rewrite. Normal startup maintenance
retains its existing original-policy behavior. A successful Start with stale
terminal history enters finite observation instead of another Start.
For `HOST-02`/`HOST-04`/`HOST-06`/`DIAG-01`, `CleanupPending` exposes an
exact **Review cleanup…** action outside Details; diagnosis and retry cannot
rewind to Disable, enable access or launch a saved local shell. Confirmation
of cleanup uses only Uninstall for that exact host. Native removal may already be
complete; if the cloud resource remains, independent provider review is
required to remove it and no DELETE is sent. On Windows Desktop, when an exact
local receipt is available, Diagnose offers a choice instead of selecting
cleanup. **Review restore…** followed by **Restore with access off** verifies
the original cloud tunnel and rebuilds its missing task from the current signed
bundle without starting it. Only a verified stopped registration returns the
same host and saved profiles to `Disabled` at a new epoch. Retry a saved profile
with explicit Connect, or separately enable remote access. Cancel, unknown
evidence or a changed account, tunnel or scope do not allow restoration.
Typed interrupted/foreign/changed maintenance
diagnostics never show raw provenance paths or replay original work. Matching
maintenance metadata may retire after the removed tombstone or completed
disabled restore and native replacement settlement, not after sign-in or an
assumed cloud absence; foreign, corrupt and unsettled records survive.
A removed host's saved local profile
requires a separate local profile rather than a fallback shell.

HOST-04/06 reviewed friendly-name changes use the existing automatic settings
sequence. Stopped setup completion updates only the same authenticated
registration's display name and reviewed policy; native definition, startup,
identity, binding, helpers and durable shells stay unchanged. Failed settings
completion is distinguished from missing helpers. TUNNEL-16 can retire an
incomplete legacy consent only when its journal proves no target binding or cloud
submission and installer/worker fences succeed; uncertain or corrupt receipts
remain tracked with a local-recovery explanation, not a sign-in suggestion.

HOST-02/04 startup and saved-profile catalog observation never initialize host
storage. Missing catalogs provide no catalog entry; incomplete/corrupt/contended
catalogs remain errors, without legacy fallback or automatic repair.

HOST-02/03 first live publication retains the original local route and stable
pending candidate until exact protected confirmation. Busy, master Off,
cancellation, save failure or source drift cannot route local Connect to a
replacement shell. Explicit same-source recovery may settle a confirmed
association without export, or retry only after protected catalog and exact
native source prove NoEffect together. Unknown outcomes retain intent across
restart; Off reduces only the exact receipt and Delete cannot discard it.
Recovery runs off the GUI thread. Known saved profile facts are reconciled even
when the editor closes after commit; Cancel suppresses subsequent actions.
Stale autosaves cannot overwrite an unadopted fact. Owner loss requires explicit
reconciliation, and unrelated disk/live profiles survive adoption and autosave.

HOST-01/03 occupied-session selection is explicit on both Desktop and mobile:
**In use → Take over… → Cancel/Confirm**. The default-Cancel review captures
exact account/host/request and logical generation; confirmation consumes it once
and the worker rechecks that scope before connecting. Ordinary, newly created,
reserved and automatic reconnect attachments retain non-takeover admission.
Stale/cancelled reviews cannot create a terminal or displace a writer. HOST-03 /
DIAG-01 retain the finite original attachment failure in the terminal banner,
without changing its generic Connection closed guidance or leaving the viewer.
Portable review/wire/banner tests do not qualify installed native takeover.

HOST-01/02 use the approved account → host → sessions presentation: Desktop
host/session panes and mobile host-detail navigation, with account-scoped
Refresh hosts and host-scoped Refresh sessions/New host shell. Duplicate mobile
display names expose complete wrapped public locators and distinct disclosure
accessibility labels before selection. These passive hints neither connect nor
assert availability; unique-name rows keep their existing presentation. Exact logical
identity deduplicates an advertised recipe and running session; names and Unknown
inventory never prove sameness or absence. Per-session Save as profile pins the
host/logical/generation and changes local metadata only. Named durable creation
optionally saves a shortcut after confirmed Created, with in-process save intent
bound to the original operation through uncertainty. Local save failure cannot
retry creation; cold-start recovery requires a fresh explicit save choice.
Existing creation OFF, ordinary authority and privacy/cancellation fences remain.

HOST-04 normal Desktop ProviderOwner Enable explicitly reviews both setup and
starting the listener now; OS sign-in startup remains a separate preference.
Creation-policy changes use Disable → reviewed Enable; this normal Desktop
action starts after setup, while OwnerOnly/headless retain explicit Start.
An ancillary run/status observation failure retains an actually observed
protected phase, with unknown readiness and a finite observation warning.
Failure to observe protected scope leaves status Unobserved, never the old
pre-Enable Disabled phase. Authenticated setup completion is separate from
later status reads; Refresh local status does not repeat Enable or Start.
Cancellation and changed-scope/owner/service refusals remain final. These
source regressions do not establish the boundary of the issue #803 native
failure or qualify its signed-runtime behavior.
Completion projects the reviewed creation/access policy into an exact stopped
registration, retaining full lifecycle/owner/old-receipt CAS, runtime exclusion,
the native definition and registered executable path. A separately verified
identical whole bundle may reside in another cache; no cache path is adopted.
An interrupted mismatch stays fail-closed until explicit authenticated Enable
completion. This never changes the strict newer-binary update rules or grants
owner creation permission. The stopped-projection fixtures cover both directions
and refusal/race paths; signed native platform and durable-shell acceptance
remain open.

The macOS default HOST root can exceed the Unix socket address limit. ADR 0087
adds an overflow-only private socket location while preserving durable roots,
native identities and generation leases. Updated liveness/correlation readers
must verify the exact derived endpoint; a short `/s` path is never PID-only native
evidence. Default-path signed macOS creation/attach/reconnect and older-helper
deferral remain native gates, separate from short-path fixture controls.

HOST-05 additionally permits never-published receipt absence only under the
exclusive Services lease and current phase/epoch/full-snapshot/directory fences;
status remains no-observation. Real controller/Services removal tests use real
private lifecycle and fake cloud, including zero-manager-call absence and
untouched foreign definitions. Pending update old/new journals are reconciled
before missing-receipt handling: stale epochs and corrupt/foreign crash journals
refuse; lost active receipts cannot manufacture Aborted cleanup. Foreground
runtime lease/history guards and independent cloud cleanup remain mandatory.
Settled update history also forbids treating a lost receipt as never-registered
absence; the regression reproduces and fences that uncertain-ownership case.
This does not qualify signed endpoints, native managers, vaults or cloud deletion.

Linux UserSignIn requires actual-UID Class=user graphical/interactive TTY/SSH
login1 proof. Lock/idle retains ownership until the last eligible logout;
manager/linger-only authority is refused. Uncertainty/logout cancels only
hosting and its watcher, preserving grants and daemons. Receipt-owned activation
and private-exit-75 recovery require fresh proof and full reauthorization,
without linger/global changes; Manual is unchanged. Portable parser/watcher and
fake-manager evidence is not actual manager/cgroup/logout-survival acceptance.
Manual provider guidance requires a fresh authoritative Present for the same
authenticated account and complete locked snapshot/epoch/binding revalidation.
Uncertainty remains fail-closed in local-disable/CleanupPending; status context
is unverified, not removal authority. No browser or DELETE is performed.

Windows source allows only the four independently pinned complete AOC03/AOC04/
EOC03/EOC04 chains under the same PCA/root; adding AOC04 retains all prior pins
and requires separate corrected-build native qualification. Windows source
requires the approved publisher/profile, current online-enabled fail-closed PKI policy and exact protected graceful stop/run-lease release,
never Scheduler force-stop. Actual3030 run42881664804 passed25 preflight cases
then aborted during the genuine positive PKI case on a misaligned timestamp
pointer; the unsigned negative was unreached. Native PKI remains **blocked**;
portable/source gates are not native acceptance.

The [bounded backend union](milestone-progress.md#normally-integrating-the-six-gated-backend-source-pins)
has162 full-feature host/setup passes/four existing ignores and one newly
attributed actual14-route local aggregate at28c (172.56s), with freshly compiled
retained helpers and explicit file-measurement/source limits. This does not
promote HOST-04/05/06 or the known-blocked Windows PKI/native-manager gates.
The subsequently normal-merged exact5d timestamp source fix is
[Mac compiled-input-equivalent, not a new14-route run](milestone-progress.md#exact-source-only-windows-timestamp-follow-up);
its mandatory Windows16-vector execution and genuine PKI remain pending.

HOST-02/03 also require connected persistent-writer refusal before reservation
or native admission, with fresh current-policy/record/identity/grant checks.
Exact daemon-observed disconnect must allow a later unoccupied attachment
without bridge cleanup, never clear a newer writer or pending takeover, and
never stop the persistent shell. Deterministic generation-lock contention and
unchanged temporary/binding-watch tests cover the bookkeeping; the original
active-writer-before-takeover native oracle remains independently qualified.
No Busy retry, timeout increase or uncertainty-to-Busy conversion is added.

HOST-03's private-session adapter is distinct from HOST-06's legacy migration:
it consumes an already-Provisioned Desktop host and never synthesizes legacy
installation/claim receipts. Lookup phase is protected observation, not readiness
or cached permission; interrupted Bind reuses its original operation and never
implies Switch. See [ADR 0084 §7](adr/0084-host-based-dev-tunnels.md#7-desktop-host-setup-and-sharing).
The controlled real-daemon fixture is not actual native-vault/installed/GUI or
provider acceptance, and does not resolve existing native CI contention failures.
HOST-01 additionally has a deterministic private-source uncertainty regression:
healthy authorized entries remain visible beside authorized Unknown target
metadata, while record/global/publication authority refusals still fail closed.
Private liveness is point-in-time, unlike legacy shared installer-lock exclusion.

Foreground client execution additionally requires fresh protected context,
while offline metadata retains visible host/account/logical/exact IDs, fresh
duplicates or deliberate exact shortcuts, reviewed import/export and confirmed
delete. Import inspection grants neither execution nor endpoint trust; failed
saves retain identified drafts, stale editor requests refuse and edits affect
future launches only. Foreground execution requires
capability and explicit launch/lifetime consent; original mutation checkpoints
precede wire effects and retain the same UUID/old epoch/body. End has no creation
issuance epoch. Snapshot adoption precedes activation; no input is replayed.
Busy/unknown/denied/offline/stale/pending/corrupt never means absence. Originals
retain sixteen entries per purpose/64KiB, with no startup sign-in/retry or
ambiguous selection. Only a correlated Ended automatically prunes an exact End/confirmed
created generation, including a discarded UI completion; StopRequested remains
uncertain. If native cleanup removes the registry entry and lifetime lease
before the PID exits, the exact End continues observing within its original
deadline. Close/Disconnect is correlated to the original native lifetime;
stale detach cannot mutate its replacement, and temporary lease/grace remains
host-owned. Protected reopen/settlement and seventeen-Ended slot regressions
remain distinct from actual-vault/device cold-start/GUI/accessibility/usability.
The host-created native End observation never applies to imported/private local
bindings: those retain their original frontend, owner-controlled End and
independent lifetime even when an imported record is Absent.

HOST-02/HOST-03 also permit separate default-No **local Forget** review for one
exact retained Create/Ensure or End under the current protected owner/account,
privacy and request context. It abandons local retry history only, never remote
End, absence, replacement or retry. Native-vault work is bounded/background;
changed records, busy/stale contexts and failed or cancelled completions do not
discard memory history. The 16+16/64KiB bounds and automatic Ended-only retirement
remain; native-vault/device/usability acceptance is still required.

HOST-06 currently has the independently testable
[helper authenticity boundary](host-release-artifacts.md) and separate
[private executable-publication component](native-host-services.md):
signed exact-target metadata, immutable verified bytes and bounded archive
allowlists. HOST-05/HOST-06 additionally have a GUI-free
[official schema-2 acquisition seam](host-release-artifacts.md#official-host-bundle-acquisition):
trusted current-build/native-target policy, fixed HTTPS release URLs,
allowlisted bounded public-asset redirects, proxy/auth off, bounded streamed
manifest/signature/archive and cancellation/deadline-fenced authenticated owned
bytes. Controlled six-target synthetic signatures and negative fixtures are
source-only; 404/missing assets block without latest/older/schema-1 fallback.
The acquisition seam itself has no effects; Desktop's explicit primary Setup
composition delegates to the existing protected native/controller boundary.
Genuine release availability, trusted first-verifier delivery and native
publisher/installed qualification remain gates. The seam does not
implement service switching, rollback or migration; the legacy Linux script
path is not promoted to authenticated setup.
[Owned migration](owned-installation-migration.md) now authenticates
explicitly selected capability-enabled current daemons, installs/releases a
persistent watch in place, and routes exact retained roots through existing
shared authorization/adoption. Separate owner approval and switch do not enable
the disabled installation. Its CLI never acquires a frontend or launches/stops a
daemon; older helpers defer. Observed source/claim revocation cannot be resumed
into an active grant. Generation keys have creation-owner-only normal/failed-start
cleanup; live release retains the key and released receipt tombstones. An ordinary
shell exit permits release/claims rollback only with authoritative exact-generation
absence; Busy/corrupt/unknown outcomes remain pending, not failed-I/O-as-absence.
The reused actual-binding fixture selects both pre-existing Local and Remote
frontends; the Local proof is not the earlier reservation-only fixture.
Dead-key cleanup uses one retained exclusive lifetime-lease acquisition, not a
recursive Windows lock. Actual ordinary-exit caller regressions fence cleanup
and exact record removal/retention with the registry lock against a concurrent
pruner, while releasing the live lease before that lock; failed-start process
waiting remains outside it. Native Windows lock execution remains a gate.
Controlled live fixtures are not service switching/rollback,
installed/old-release or complete migration acceptance; the legacy Linux script
path is not promoted to authenticated setup.

HOST-02/03 HostUi recovery fixtures isolate atomic foreign-account batch
rejection, late account/selected-context results including empty old-store
batches, and Create/End before explicit protected reopen. Valid memory-backed
receipts, framed original Ends and positive scope/consent controls establish
prerequisites; exact refusal and no worker/new issuance are the admission oracle.
Persisted review matching uses provider and numeric account ID within the
already protected context. Same-account profile recreation, login rename and
credential-reference rotation retain the original operation/target; mixed
account batches remain atomic refusals. Live completions still require the
exact full account snapshot.
These are not native-vault, physical lifecycle or Android runtime evidence.
The separate protected-original/runtime native composition case passes1/0/0 at
`c803e619`, after its retained nonnumeric-account pre-wire setup failure.
Actual control-role SSH/helper/PTY execution preserves the original Create
ticket/epoch through protected-memory-store reopen/fresh handshake without a
duplicate PTY. Uncertain End, wrong-generation Stale and missing-lease Unknown
retain originals; the same original End ID/exact target after authoritative
absence and exact-lease restoration returns Ended and prunes only its matching
creation/End pair. End has no issuance-epoch field. This adds bounded bridge/
runtime evidence, not mobile GUI, terminal frontend adoption, live vault,
higher-host-epoch native, physical cold-start or Android runtime acceptance.

Android HOST-02/03 has a bounded reserved-create implementation, not runtime
acceptance. Its foreground worker receives the opaque native-current-app root
through the secret-store facade; portable ancestry checks remain unchanged.
Native namespace admission/lease covers reads, create, update and delete.
Base/backup/new/reserved material cannot become absence or be overwritten by
create-new; uncertain stages remain retained. One host wrapper/23 JVM cases
exercise the actual namespace and metadata predicates, not Android JNI/
Keystore. Extended native smoke remains unrun and Android target compilation
is a separate qualification. Permanent incomplete anchors and the 16-original
cap remain honest blockers; neither recovery nor retention is redesigned.

HOST-02/03 Android native qualification additionally requires actual invocation
of Rust's current-app root factory, not just linked symbols or direct Java calls.
The focused debug-only existing JNI-validation pattern accepts no path/UID/FD,
requires two validated current roots and exact fixed-child creation/reopen, and
returns only scalar success/failure. First-campaign API35 publication/Keyguard
proof is preserved. The focused case passes at `495f700f` on fresh
API35/enforcing/untrusted-app runtime with target36 packaging: both real Rust
factory calls and exact fixed-child create/reopen execute before scalar success.
Fresh full-source gates and evidence approval remain required; no physical
device, TEE, API36 runtime or complete protected-original HOST claim follows.

The normal `e6e4b8a2` + `b05bc1c0` composition preserves both typed local Forget
and native pinned-index recovery. Review/confirmation retain the same store;
no raw path, newly acquired root or pending-reservation repair substitutes for
its namespace or checkpoint snapshot. The new portable
`protected_original_forget_retains_namespace_and_snapshot_across_index_reopen`
case checks shared-index reopen, distinct-namespace refusal, changed-snapshot
refusal and preservation of unrelated history. It and all composed-head
execution/source gates remain unrun at source freeze. Earlier API35 native
campaigns and helper/PTY fixtures keep their original source attribution.
Desktop explicit Forget is not full Android capacity/reopen/Forget acceptance.

Subsequent **exact `d454e7a7` execution** passes secret-store 17/0/0, portable
bridge 101/0/0 and mobile 229/0/4, including all eight prior Forget tests and the
new namespace/reopen/snapshot case. Three affected host all-target strict
profiles, Android production cfg/type and strict checks, fmt and actual-base
`6614c990` trace311/diff pass. The four mobile ignores are unchanged screenshot
captures, not waived failures. These results belong to d454, not the later
normal exact-`856702af` source-only diagnostic merge. That joint source retains
identical production Rust/manifests/locks and exact incoming host_control test
bytes; fresh joint source gates, HC28 and matching-helper/native execution
remain pending. No new native-vault/Android workflow acceptance follows.

HOST-02/03 integrated session regressions additionally require the exact native
launch journal, not matching metadata alone, and observe attachment only after
recovery adoption/writer activation; abandoned candidates are not Attached.
These remain local automated evidence, not endpoint or native-platform acceptance.
The composed `9bc9ef4c` additionally executes distinct before-pending and
after-pending non-takeover refusal orderings plus authenticated original End
against fresh owned helper/PTY images: 3/0/0, 8.11s. Neither takeover oracle
replaces the other; private/imported bindings still cannot acquire native End
authority. Full [per-harness attribution](milestone-progress.md#composing-the-adr-0084-desktop-vertical-slice)
does not promote inherited ordinary-private 6.00s or native-vault/GUI acceptance.
The later `7ad13c6d` required Ubuntu selection retained 18/1 at the first
original-End OutcomeUncertain assertion without printing its actual outcome.
Test-only diagnostics distinguish typed failure from exact/other-target Ended
at that initial completion, without logging target IDs or changing the oracle.
The unprinted result remains unknown; source analysis is not native execution.
At exact diagnostic child `15e768ad`, a new private offline jobs1 target and
fresh byte-copied helper pair pass the diagnostic unit **1/0/0** and the one
exact native End case **1/0/0, 1.63s** on macOS. Initial OutcomeUncertain and
later same-original exact Ended are assertion-verified. Affected bridge strict
checks, direct rustfmt and traceability against actual PR base `6614c990` pass.
This is neither Ubuntu cause/acceptance nor full 19-case native qualification.
The later published `e6e4b8a2` required macOS job separately passes actual
native19 **19/0/0, 175.03s**, including End, revocation and both adoption cases.
Its Ubuntu job instead stops in host_control27 (**26/1/0, 45.53s**) at the
initial denied-ensure assertion; its returned variant is unprinted and native19
is not reached. A source-only followup retains fixed failure-stage/result tags
at that exact call, the historically Busy live-resume ensure and the historically
Busy initial owner inventory. It changes no call, admission callback or predicate,
and does not turn the older Busy observations into this new failure's cause.
The runtime/session union also passes the actual two-daemon signed-SSH
input-isolation, independent attached inventory and persistent-detach route;
additional actual signed-SSH cases pass for original-issued creation/end,
creation-disabled resume versus denied virgin execution, adoption-gated takeover,
and per-frame key/host/session revocation preserving persistent/local shells.
A real 65-second active temporary terminal and subsequent 60-second transport-loss
grace prove the bridge's 20-second heartbeat and daemon-owned expiry. This does
not qualify physical mobile suspension, native credentials or installed services.

HOST-06's separately authorized default-false public Windows PKI dispatch
prepares only the existing signed-fixture/unsigned-rejection check. It never
executes the fixed legacy binary; source contracts are not Windows evidence,
and future hosted PKI evidence is not ordinary-user VM, task/runtime/daemon,
GUI or new-host/whole-bundle acceptance.

Historical exact-`3030` PKI run `42881664804`/attempt 1 passed 25 source/owned
PowerShell preflight tests without skips and verified the pinned acquisition,
but its one genuine signed-positive test started / completed 0 / aborted 1 on
an unaligned timestamp `ftTime` read (exit `3221226505`). Unsigned rejection
was not reached. The source-only SDK raw-field copy and deterministic alignment
regression are compiled x64-facade evidence, not an executed fix or PKI pass.
HOST-06 stays partial/native-blocked; no graph authority or acceptance expands.
See [native evidence and ABI limits](native-host-services.md).

The component's macOS admission pins the release Developer ID team/runtime;
Windows promotion implements the owner-approved Artifact Signing subject/profile/
Microsoft chain, trusted RFC3161 and online-enabled fail-closed revocation.
Windows registration/start require the compiled runtime watcher; stop observes
protected revocation, run-lease release and exact native task quiescence without
Scheduler Stop. The x64 MSVC check/strict Clippy compile only the
`festerm-windows-security --features host-service` facade, not the Windows
host-setup integration (broader attempts failed on missing SDK `assert.h`).
See [exact qualification](milestone-progress.md#windows-native-admission-without-destructive-stop).
Pure fixtures and facade cross-compilation do not qualify actual Windows
PKI/COM/runtime/daemon behavior or enable desktop controls. The portable
supervision test proves serving shutdown/run-lease release, not daemon survival.

The persistent-host local unticketed attach fixture observes recovery adoption
before Local activation and preserves the exact shell after detach; a Unix
lease regression still refuses temporary unticketed admission/commit.
The native binary bridge fixture batches its 96 pending input lines and verifies
all echoes before adoption and all ordered deltas afterward, rather than spending
the unchanged adoption deadline on serialized ConPTY round trips. Deterministic
unit coverage, not native PTY chunking, proves the more-than-64-chunk boundary.
Both observed native buffers require all 96 child-output markers exactly once in
increasing byte order, then the final marker exactly once; matcher fixtures reject
reordering, duplicates/replay and missing chunks or final marker.
Primary-CI fixture controls prove initial nonblocking Busy preserves exact
temporary lease/issued-operation state before retrying the same attachment,
without creating another generation. RSD-01/02 invalid-snapshot evidence waits
for a real original-writer round trip, not merely snapshot delivery/queued
ADOPTED; a deferred-adoption control distinguishes pre-payload bridge refusal
from malformed recovery decoding. All invalid-reason/no-adoption and live-writer
assertions remain. The `9d521174` x64 bridge CI passed both native cases, but
new primary failures and native/installed-service acceptance remain separate.
HOST-02/03 local-retirement contention coverage distinguishes deny-only protected
ownership observation from effect authority: foreign/missing owners stay Denied,
matching-owner journal/start Busy and unavailable-native-registry Unknown cannot
establish absence. Controlled refusals preserve exact PID/generation/issued state;
successful retirement still fences every captured old scope.
HOST-02/03 native routing fixtures distinguish held-lease precommit Busy from
durable exact-generation stop intent before reply publication. A real old-writer
I/O barrier and an unadopted takeover reservation establish the competing
attachment's Busy state; its one refusal preserves the entire lease/journal.
Only subsequent adoption may advance the exact writer epoch once, retaining
native PID/generation/grant and all stale/no-input-replay assertions.
The committed-creation publication fixture separately proves original-operation
replay Busy under the exact generation lease, unchanged complete checkpoints,
and mandatory same-generation/original-result success after contention using
the original deadline. Unexpected replies are printed, not accepted. Unix
fixture roots also bind the maximum PID/HOST-generation socket pathname with
exclusive private creation; this is not native Windows or installed-service
acceptance. The distinct Linux `920715a5` CI reply remains unprinted/unknown.

HOST-02/03 exact local observation remains nonblocking: global journal and
generation-lease contention can return Busy while daemon polling or authenticated
stream cleanup runs. Client stream closure does not join those actors. The
bounded corrective fixture boundary waits only on observational Busy using the
existing eight-second/10ms prior art; persistent Busy and every other error still
fail. Only an authoritative exact-target Running observation can precede the
unchanged revoked/local-resume/no-input and independent-daemon oracles. This
source-only correction does not infer the precise lock owner or production leak,
and is not new native or vault acceptance.
The paused-clock fixtures cover Busy-to-exact-result preservation, immediate
failure for all twelve non-Busy errors both directly and after Busy, and
eight-second persistent-Busy exhaustion. Their source is not executed evidence.
The original live-policy native case retains every later revocation, local
adoption/input, generation and cleanup assertion, with explicit exact-target
Running checks added at the observation boundary.

Subsequent controlled macOS execution at exact `da7f23c2` passes all three
paused-clock contracts (**3/0/0, 0.01s**) and the changed live-policy native
case once (**1/0/0, 9.16s**), including all key/host/session branches. The
eight-second exhaustion assertion is executed; its timeout remains cooperative,
not a hard interruption of a blocking observation. Host-routing/relay-enabled
all-target strict, fmt, actual-full-base6614 trace311 and diff pass.
Helpers are explicitly source2b-compiled immutable `bf05c05b`/`4994e4fc` images
reused through exclusive byte copies with equivalent production inputs and
compiler hashes, not freshly compiled at da7. The eighteen native passes and
original Busy failure remain2b-only; no full19 or cross-platform/vault/GUI
acceptance is inferred. Partial classification and required CI/parent
docs-continuity gates remain unchanged.

HOST-02/03 temporary-cancellation diagnosis preserves the exact final takeover
success oracle and original request. Test-only fixed boundary/error labels must
cover this formerly silent takeover path. Protected-file unwind tests retain
the old temporary owner/epoch/deadline and foreign/committed ticket fences;
Busy/Unknown/OutcomeUncertain never establish absence. The `4898f407` macOS
native18/1 producer is unknown; no retry/sleep/policy change or new native
acceptance is implied.


HOST-04/HOST-05/HOST-06 Windows Desktop managed revision6 binds the existing
GUI-subsystem worker as the native execution role, while the signed HOST entry
remains bundle authority. Shared runtime admission requires that exact running
worker; console/default Headless and legacy2–5 behavior remain unchanged. Queries
and pending adoption preserve old raw receipts; only supported stopped
replacement selects the new role. Signed no-console, revocation/restart and
durable PID/generation acceptance remain native gates.
HOST-01/02 native OFF matrix evidence additionally requires an authenticated
stopped-shared-profile `EnsureProfile` denial with exact unchanged catalog
revision and no session/uncertain target before or after. The opt-in campaign
emits a separate negative marker only when this check runs; its wrapper refuses
an OFF success using only the older ordinary marker. This is test evidence, not
a new GUI action or creation permission. Generic OFF uses server-routed Ensure
and a no-session/no-uncertainty postcondition.
HOST-04/HOST-06 Desktop updates use the existing typed Review/Confirm worker
and Desktop Store. Recorded old version is metadata only; the existing updater
reauthenticates signed old/new complete bundles, binds the exact reviewed
Snapshot and retains its original replacement intent. Rendering/Refresh never
acquires or starts a host. Current-version launch verification and Headless CLI
origin remain unchanged. Disabled/newer gating, stale scope/metadata rejection,
review, cancellation/drain and recorded-version rendering have deterministic
coverage; genuine signed native Desktop old→new acceptance remains required.
HOST-01/HOST-02 selected-host privacy preparation failures remain available in
Diagnostics after cancellation discards the authority result. Fixed unavailable,
timeout and cleanup-unresolved outcomes are scoped to the current account and
request generation. They neither revive admission nor admit late success;
ordinary user cancellation is not classified as an OS preparation failure. Windows may
also retain a first fixed native stage, numeric OS code and closed service state
in that same disclosure; a confirmed non-running service names the prerequisite
without service/RDP/permission changes. Unknown evidence cannot identify a cause.

### Host shell account defaults (HOST-02 / HOST-03)

Fresh generic creation and Start & Connect resolve omitted cwd on the server
to its account home, using ordinary local-shell/PATH/startup defaults. Explicit
launch fields remain exact; reconnect uses the already-issued generation. This
changes launch defaults on the existing edges, not discovery or authority.
Fresh generic Unix account-shell `-l` defaults apply login startup in the real
shell once; they skip only the preparatory login probe. Explicit launch fields,
frozen effective recipes, existing generations and Windows paths stay unchanged.
See ADR-0025/0084 and the manual fresh-shell HOME/PATH scenario; native managed
qualification remains separate from deterministic launch fixtures.


HOST-03 / MOB-06 ordinary termination: running session card → **Terminate…** →
named Cancel-default confirmation → protected original checkpoint → exact End.
The independently reviewed HOST-01/02 `allow_session_termination` setting defaults
off and is unrelated to creation. Fresh advertised permission and current
account/host/epoch/session selection are required. Cancel/back/lock/selection
change before issuance sends no End. A matching authoritative Ended result removes
only its generation; uncertain results retain the original operation without
automatic retry. Stopped profiles and imported local-bound generations cannot be
terminated through this ordinary flow. Close retains its separate local detach
edge; retirement diagnostics do not appear as normal Profiles notices.


HOST-04 / DIAG-01 first-Enable diagnostics distinguish an early Transitioning
final-fence read, the observation scope callback, and exhaustion of the existing
fence-read budget. These error-only stages preserve the first error and normal
recovery edges; they add no read/retry, manager command, deadline or authority.
An old `final_fence` Busy plus Listening remains ambiguous and is not a repaired
first-result qualification.


HOST-04 **Review interrupted setup…** is a separate explicit local discard
review for a cancelled, retained-bound Enable. Show the committed host/account,
keep access off, and clear only a fully proven current pending intent to
StopRequested at the same revoked epoch. Full snapshot/cloud-byte CAS, cloud
operation exclusion and a one-use review refuse stale, unbound, missing or
foreign facts without credential/provider/native actions. Preserve all retained
resource/receipt/settings/identity/archive facts. Normal Disable still needs
exact native-stop proof; fresh Enable/sign-in is a later separate review.
Uncertain publication remains an error requiring fresh observation and review;
there is no rollback, replay, automatic Start, new cloud resource or session end.

HOST-04/06 Update host review: the header action reveals the existing review once
and focuses Not now. Enter cancels; ordinary scrolling remains free while it is
pending, and cancel/reopen reveals again. No acquisition or worker starts from
revealing/focusing; the existing explicit confirmation and protected gates remain.
Enable shares this once-per-open presentation behavior for initial setup and
disabled-host reconfiguration. Its unchanged consent summary may exceed the
viewport, so the action footer is revealed and Not now is focused; no setup,
authorization or policy mutation follows without explicit confirmation.



HOST-04 non-Mac ordinary Enable retains the existing service-operation ownership
and absolute deadline through the final protected-scope read. Only WouldBlock
may wait for a fresh full-Snapshot match; cancel, fatal errors or changed scope
refuse without another Start or credential action. Native acceptance is pending.

HOST-04 / DIAG-01 Mac Enable checks the original protected scope after an
authenticated Start reply. Only a contended parent snapshot may wait, within
the same absolute deadline used by the child transport. The first Busy remains
diagnostic evidence. Successful completion requires current full scope before
the deadline and an active operation. The read loop has no Start or setup
action. Corrected signed Mac first-result qualification remains pending.


HOST-03 / MOB-06 Terminate confirmation keeps one stop mutation and the original
request deadline through exact-generation completion observation. Ended requires
observed absence plus fresh permission; pending/Busy may wait, while cancellation,
revocation, replacement or fatal observation remains uncertain without replay.
Close/Cancel and the separate default-off termination grant are unchanged.


HOST-04 / DIAG-01 successful Enable → one best-effort current report observation
after operation guards drop → existing completion presentation. Only same full
scope and uncancelled observations update runtime history; unavailable reads
preserve process/setup success. No Refresh, readiness polling or Start replay is
added, and the existing cancellation fence still runs after completion.

HOST-04 / DT-08 automatic maintenance consumes a same-request, exact-scope
ProviderOwner Enable start-completion witness before considering another Start.
Missing or stale ancillary runtime history cannot cause a second Start after
that completed effect. The witness is neither persisted nor a Listening claim;
failed observation, cancellation, changed scope and unsettled maintenance retain
their existing failure gates. An independent explicit Start remains available.

HOST-02/03 mobile presentation: running and not-started cards use one bounded
name-left/status-right row and equal full-width primary actions. The upper-right
semantic overflow owns full identity, Save as profile and capability-gated
Terminate; unknown-target refusals are unchanged. Takeover uses a fixed short
heading, session/host context and one consequence sentence. Default Cancel,
Escape/outside dismissal, exact reviewed scope and explicit confirmation remain.
Headless 280/320/390 pt geometry is automated; native visual/accessibility review
remains under MOB-06. No automatic takeover or new authority is introduced.
