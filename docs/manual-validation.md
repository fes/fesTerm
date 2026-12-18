# Manual and Usability Validation Registry

## Host rename and incomplete legacy profile cleanup

Automated HOST-02/HOST-04 fixtures cover repeated reviewed host renames on an
exact stopped registration, including Windows historical failure, with unchanged
native definition, signed helper location, host identity, permissions and durable
session/catalog bytes. Running, queued, foreign, stale-owner/snapshot and cancelled
work refuses without changing the receipt. Local profile startup retains its
catalog and launch history while reporting incomplete settings application.
TUNNEL-16 fixtures retire a never-bound legacy consent only after installer
exclusion and worker shutdown proof; target/cloud uncertainty, stale consent and
corrupt installation evidence remain refused.

Native DT-05/usability: in an isolated signed Windows/macOS/Linux installation,
apply a friendly-name edit through Remote access settings and verify the
automatic restore completes, saved profiles still open and existing persistent
shell generations survive. Exercise the never-installed legacy cleanup case
without deleting any receipts by hand, and verify uncertain cases retain their
records with the specific explanation. Model/native-manager fixtures do not
qualify installed publisher/vault/cloud behavior or this native scenario.

## Mobile Files viewport and account spacing

Automated: `files_viewport_keeps_transfers_and_toolbars_fixed_while_each_list_scrolls`
checks populated phone, landscape and tablet layouts with reserved header/bottom
safe area and keyboard-sized occlusion, independent list scrolling, stationary controls and an actionable
Transfers control. Short-body cases exercise both focused panes and filtered
Markdown selection/Open. `files_local_filter_keeps_focus_and_transfer_actions_through_keyboard_occlusion`
opens and focuses the actual Local filter, changes the visible body bounds, types
into that same field and checks the transfer actions at extreme short heights.
The full-app saved-profile test also checks Transfers remains
inside the phone viewport. `tunnel_account_buttons_have_card_insets_and_separate_touch_targets`
checks two-account card insets, button gaps, touch sizes and account-specific
reauthentication dispatch. `capture_files_viewport_review` provides an opt-in
actual-widget review of normal and filtered Files layouts with synthetic data.

Manual/usability: on iOS and Android, swipe populated lists and near their
boundaries, rotate, open/close a filter and open Transfers. Confirm fixed chrome,
fully visible Transfers above the native bottom safe area, and platform touch
scrolling. Inspect Dev Tunnels settings with multiple accounts. Headless
geometry/rendering does not qualify native touch physics or OS safe-area reports.
These are focused MOB-01/MOB-11 checks, not a rerun of the terminal matrix or
a new physical-phone gate for the previously accepted item25 scope.

## UI review screenshot refresh

**Automated reviewer inputs:** [desktop gallery](state-of-the-ui.md),
[per-image desktop entry/exit/source map](ui-review-route-map.md), and
[experimental iOS/Android catalog](state-of-mobile-ui.md). These render real
production widgets with deterministic repository-owned fixtures and isolated
profiles. Manifests record source fingerprints and image hashes. A populated
gallery does not pass VIS-01, establish native composition, or qualify a live
provider/device workflow.

**Manual/native, not captured by headless tests:** macOS/Windows/Linux native
window composition and menus, system file/permission/browser/biometric sheets,
mobile platform keyboards and service/provider UI. Capture these only in an
authorized ordinary-user session with a fresh isolated application profile,
the appropriate signed/trusted build and genuine capabilities. No personal
profile or permission/security repair is permitted. Capability-specific
omissions and prerequisites remain explicit in the experimental route catalog
and mobile catalog; synthetic refusal pictures are not successful authority.

The 2026-11-13 refresh published 479 desktop and 342 mobile headless
captures taken after the host-based Dev Tunnel redesign (#738). A subsequent
mobile refresh publishes 366 captures, adding synthetic HOST owner, recovery
and default-No confirmation views without qualifying native-vault or live HOST
operations. An earlier
2026-11-12 native pass took 29 macOS, 18 Linux and 27 Windows
keyboard-reachable frames from clean Parallels lab VMs (host-side
`prlctl send-key-event` input, `prlctl capture` frames, a fresh 0700 private
profile per run), because this macOS host lacks Accessibility and Screen
Recording authorization. Those frames predate the redesign, are retained only
as local lab evidence and are not published. A native refresh of the
redesigned Dev Tunnel host picker, session dropdown and Remote access
surfaces remains manual. iOS Simulator (screenshot hangs while the app is
foreground), Android emulator (HVF unavailable) and mouse-only routes remain
uncaptured natively.

**Validation limits for this refresh:** formatter, strict Clippy, the
desktop gallery tests, the mobile HOST-feature library tests, the Python
script tests and traceability checks pass. Tests that require trusted private
storage, including mobile host-client captures, ran from a copy on a private
0700 volume because the shared external-storage ancestor is group-writable.
No permission repair, security-policy bypass or test suppression was used.

**Usability:** send the source-bound catalogs and screenshots to an independent
reviewer using the eight-question rubric, including icon-only versus text
action presentation. Findings and any follow-up usability study remain
separate work. These screenshots do not upgrade milestone acceptance.

## Existing-window macOS evidence scroll

The operator-only `--scroll-existing` path in the existing macOS OS-input runner
has automated invalid-argument/zero-event refusal and no-Cargo/no-GUI-launch
routing coverage (`scripts/tests/test_macos_evidence_scroll.py`). Native trust,
foreground/topmost point validation and actual scroll delivery remain
**manual/native**. Use the adapter README procedure, verify the exact existing
supervised PID, and preserve before/after screenshots; `status=sent` is not a
scroll-success or product acceptance result. Missing Accessibility/event-posting
trust is blocked without a permission prompt. This tooling change adds no GUI
workflow edge, relay payload mode, product authority or milestone acceptance.

## HOST relay recovery

HOSTSETUP-01 / HOST-02/03: new-HOST in-process relay recovery has focused
source-specific deterministic coverage; affected delta review and separately
authorized native qualification remain required.
On each native platform eventually prove old-listener/client retirement,
15-second cancellable delay, fresh same-account scoped-token/current signed
bundle/native-owner admission, identical run/host identity and daemon PID/
generation, and no input replay. A failed client's cleanup must not interrupt
unrelated live clients or new admission; once retiring, its earlier drain
uncertainty must still refuse replacement and a repeated close. Revoke/disable,
changed epoch, locked vault,
denial and unknown failure must stop without sign-in/provisioning or daemon
control. That in-process slice kept manager definitions/receipt bytes unchanged;
the separate #730 source slice below adds new-registration crash policy.
Legacy #729 is rejected unmerged, not as fully replaced. New HOST-scoped process-crash
recovery is separately approved and tracked under
[#730](https://github.com/fes/fesTerm/issues/730), not implemented or qualified
by the #692 evidence candidate `114015f9` alone. This composition retains the
separately reviewed #730 implementation and all unrun native qualifiers below.
Existing native gates remain under
[#681](https://github.com/fes/fesTerm/issues/681): native manager
and older-helper compatibility, sign-in/status/recovery/uninstall and actual
vault/cloud/service/DT-05 session/lease/daemon-survival evidence remain open. See
`native-host-services.md#in-process-host-relay-recovery`.

The real shared serving path must retain an authenticated production
`VerifiedHost` despite its refusal of the optional server port notification:
log the disposition, retain the owned session/permit and prove bidirectional
direct-TCP bytes beyond the two-second disconnect budget. Keep all existing
live isolation/new-admission/sticky-retirement/second-close/permit oracles using
that same unmodified peer. Earlier accepting-peer unit passes did not cover
production-client availability; the peer/vendor extension is removed rather
than enabling production forwarding. No listener, authentication relaxation or
new protocol capability is added. The platform/provider/vault/service
scenarios above remain open. The
[progress record](milestone-progress.md#designing-bounded-in-process-multi-session-host-recovery)
separates source-specific execution from acceptance.

## Native HOST-process recovery (#730)

Separate the new native-process policy from the in-process relay evidence
above. Source tests cover versioned policy, exact retained 2/3 definitions,
missing-file restoration, 4→5 replacement, private Manual launchd paths,
typed durable refusal/failure, lease ownership and fail-closed CLI entries.
They do **not** qualify native restart or independent shell survival.

A separate source regression reproduces lifecycle-lock contention before managed
runtime entry: the CLI's `Store::open` and recovery-registration preflight can
return typed Busy before a Starting record exists. Managed verbs now share one
fixed two-second, cancellable wait budget after typed Busy in these bootstrap
reads. Each phase always attempts its first read; successful or non-Busy results
are preserved even after the deadline, and exhausted contention returns its
original Busy error. Each retry reopens current state, and registration checks
reject full snapshot changes once captured. A held service-operation lease alone does not block this
preflight. The existing later initial-admission budget remains a separate two
seconds for service-lease contention and current bundle/owner checks. Neither
budget retries a native manager Start, completed runtime invocation or history
write. Reservation, first runtime persistence and final bookkeeping remain
outside bootstrap retry and can still fail on contention; no broad runtime
retry is implied.

The deterministic lifecycle-lease failure and corrected source checks do not
identify the cause of the preserved Linux signed-0.17.3 second-Start failure
(runtime history remained at stopped epoch 7 after creation-policy reenable).
That native failure remains unresolved as an observed event, with no new native
Start or signed-helper qualification attributed to this source candidate.
Existing epoch, origin, registration, owner, vault and platform restrictions
remain required, including ordinary-user native Windows admission.

On each separately authorized ordinary-user platform with genuine current
signed helpers, test Manual and UserSignIn, Desktop and Headless:

1. A fresh registration uses version 4 / managed argv; retained versions 2/3
   and their missing definitions do not silently acquire restart authority.
   An older helper must reject the new policy, not reinterpret it.
2. During explicit native Start, exercise a child scheduled while its parent
   still owns the service-operation lease. Only initial child admission may wait
   up to two seconds for contention, with fresh original-snapshot/current-owner
   checks each time; there must be one manager Start and no relay before success.
   Permanent Busy, cancellation, changed settings/binding/epoch and owner reduction
   must refuse or stop without using cached authority. This retry window does not
   preempt a synchronous native publisher/vault call. Observe one HOST and a
   separately owned persistent sessiond/shell. Induce
   failure of **only that HOST**, then observe native recovery bounds and
   fresh bundle/native-owner/account/receipt/scoped-token admission, unchanged
   host identity and daemon PID/generation, and no frontend/input replay.
3. Stop/Disable/revoke while running and during pending recovery. No new
   hosting may outlive revocation. Returned permanent refusal and operational
   uncertainty must remain `Refused`/`Failed`, `product_success=false`, visible
   in origin-correct history even when native exit0 suppresses retries.
   Report-write failure must not translate to a successful managed stop.
4. Prove Manual macOS installation is outside LaunchAgents discovery, inert
   across login until explicit Start, and booted out by Stop. KeepAlive's
   implied RunAtLoad must not become an automatic-login loophole.
5. Prove Linux eligible-login loss/return and native restart limits, including
   explicit Starts counting against Manual's 3-start/300-second limit and a
   potentially delayed subsequent Start. Linux sign-in and macOS's 60-second
   launch throttle are not finite attempt limits. For Windows, retain exact
   task XML/ACL and separately exercise:
   - unmet start conditions/action-launch failure;
   - genuine crash and unexpected nonzero termination **after proving the
     actual HOST process has started and entered its running phase**, not
     merely an action-launch failure or managed refusal/native0;
   - explicit native task Stop as a negative crash control, never the product's
     graceful-stop implementation.
   Observe each case under a declared bounded deadline, recording actual
   replacement launches, intervals, configured one-minute/three-retry
   exhaustion, product Stop/Disable suppression and whether any replacement
   follows explicit Scheduler Stop. That Stop must not simulate or be classified
   as a crash. Microsoft describes different failure
   boundaries in the [Win32 schema](https://learn.microsoft.com/en-us/windows/win32/taskschd/taskschedulerschema-restartonfailure-settingstype-element)
   and [MS-TSCH §2.5.4.2](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-tsch/2ff4aa5a-7bc4-449f-bbb1-27475645867f);
   post-start crash/nonzero applicability is natively **UNQUALIFIED**, not
   declared unsupported; no Windows crash-recovery claim precedes that native case.
   Only a process-terminating panic exercises native crash behavior; a spawned
   task panic can instead become managed Failed/native0. Restart exhaustion
   and native running state are not Ready or product success.

These scenarios are **UNRUN** for #730. Current signed/native release
prerequisites block positive execution qualification, not source implementation.
No native manager, provider, vault, device or VM acceptance is inferred from
portable tests; see `native-host-services.md#native-host-process-recovery`.

**Status:** Active registry

### Historical ADR 0084 VM evidence and retained delivery scope

The closed November 10–11 campaign qualifies only its exact historical sources,
not current main. Product `be8bd06b` ran one real Linux Logind positive under
Cargo/rustc 1.97.1, UID1001: **1 passed /0 failed /0 ignored /119 filtered,
0.07s**. Both the SSH observer (`user/tty/active`) and baseline
(`user/x11/active`) were eligible, so negative Cargo remained zero and the
aggregate was **PARTIAL, exit2**. The preserved local
`7f3db948-linux-positive-evidence-sha256.json` index has digest
`c5a680f90ad55b46e7b856dbaf308baf07303bec7fa1c6f4637f46a1d5a1afe9`.
Earlier a98 stopped at its harness-only `x11` lexer defect with zero Cargo;
4ba retained registration101 for missing offline `tree-sitter`, zero native.
Those first outcomes and the Mac compound-prerequisite UNKNOWN are not
reclassified by later successes.

The separate exact `6ad4d1df` Linux acquisition/replay window built sessiond
and its PTY child, registered and ran the three retained selectors once:
**3 passed /0 failed /0 ignored /127 filtered, 4.44s**, with actual ARM64
Cargo/rustc 1.97.1. The held-lease control and two original cases passed; this
does not identify the original Ensure Busy holder or prove a production fix.
Its local `4bd89a87-linux-replay-actual-evidence-sha256.json` index has digest
`cf99baf1035417435e1b782a236013c13e52c9a12ab13214889c1f1506bf0c91`.
Both campaigns retained normal stop, subsequent same-baseline rollback,
unchanged nine-VM inventory/three snapshot sets/configs and released ownership.
No execution grant remains. Review residuals on the replay run remain:
stop/rollback lacked separate time bounds, helper hashes were not rechecked
after execution, and detached helpers were detected before baseline cleanup.

The rebased evidence delivery keeps useful Windows build-environment and
private Running Sessions runtime fixes. Frozen source-specific operators,
duplicated embedded runners/vendor helpers and their campaign-only modes stay
in historical source `62b1a47b`, not the current adapter allowlist; they cannot
qualify today's main or authorize another campaign. HOST-01–HOST-06, DT-08 and
the native service/vault/provider/GUI gates retain their existing classifications.
No logon/logout, hosting, signed release or whole-ADR acceptance follows from
these selected daemon/Logind observations or portable runner contracts.

The normal source child of169b corrects pending local cleanup's mistaken
publisher-authentication prerequisite. New portable controls exercise the
production cleanup entrypoint with untrusted test-key provenance and tampered
or missing old/new executables after protected revocation, exact-resource lost
Remove recovery, and refusal without Remove for XML/ACL substitution,
submitted-unobserved absence, query uncertainty and nonquiescence. After the
priority campaign released the slot, affected services passed **54/0/1,
53.88s**, with all **15** named Windows model cases actually passing. Minimal
runtime refusal passed **1/0/0, 1.07s**. Both matching lib/tests strict profiles,
fmt, actual-base6614 trace (311 edges) and diff passed. All seven command PIDs
were wait-reaped/absent, the private target lock was free and measured memory
remained48–50%. No native helper or guest campaign ran. Fixture trust refusal
is not actual native signer/TSA revocation or offline PKI acceptance.

ADR0084 Windows stopped replacement has a bounded portable two-resource
scheduler model under `festerm-host-setup` with `native-services,cloud,host-runtime`.
The source preserves the embedded updater key and compiled publisher verifier;
test-key bundles and fake task observations are not native PKI evidence.
Windows v3 canonical XML/ACL/submission/snapshot recovery, exact retry/cleanup,
epoch fences and protected runtime-release contention are automated model
boundaries. Feature-minimal registration/update retains its runtime-watcher
refusal; default headless Windows stop uses cooperative protected revocation.
Historical169b local macOS evidence: affected services **52 passed /0 failed /1
existing native case ignored**, including all13 named new model cases;
minimal-feature exact Windows recovery/refusal **1/0/0**. Both affected
lib/tests strict profiles, default headless check, fmt and actual-base trace/
diff pass. These are not Windows compilation or native acceptance results.

Still required under separate authorization: Windows compilation of the full
host-setup/headless composition; genuine owner-approved old/new signed whole
bundles and fresh signer/TSA revocation; ordinary-user Task Scheduler canonical
XML/owner+SYSTEM ACL registration/retirement and interrupted recovery; protected
runtime release with both exact tasks; and persistent sessiond PID/generation/
endpoint, old helper bytes and existing writer preservation. No guest, native
PKI, signing, SDK, provider or OS changes were performed for the portable models.

**Temporary-cancellation diagnostic slice:** exact `4898f407` macOS native19
fails18/1 in174.87s: final takeover establish returns OutcomeUncertain before
SNAPSHOT (`host_terminal_tests.rs:467`). Five cleanup Busy lines do not identify
its producer; post-panic NotFound is not an established cause. Test-only
boundary labels and protected-file unwind regressions do not fix production or
prove that200ms sleeps caused it. Sleeps, deadlines and all ownership/lease
oracles remain unchanged. At the diagnostic source freeze, new native execution
was **UNRUN**, separately gated; original raw failure and earlier source-specific
results remain preserved.

After separate review and authorization, exact `79ab03a` ran the changed
temporary-cancellation native case once: **1/0/0, 2.30s**, test command exit0,
with freshly built sessiond/PTY images and exclusive immutable byte-copy
staging. Cargo reported the helper build successful, but an observer failure
lost its numerical OS exit and interrupted continuous memory monitoring;
neither missing witness is inferred. The case emitted16 cleanup Busy labels
then Stale without a final-takeover failure. The original `4898f407` producer
remains **UNKNOWN**; this is not a production fix or clean whole-campaign proof.
The source-freeze UNRUN descriptions elsewhere retain their historical scope.

This normal Windows-correction/diagnostic composition preserves both reviewed
Rust slices unchanged. Composed portable checks and independent composition
gates are pending at this source freeze. No composed native execution,
Windows/native signer or whole-ADR acceptance is claimed; existing platform,
vault, provider and required-three-OS-CI prerequisites remain open.

The composed ADR 0084 Desktop source keeps two native lifetime domains
separate: imported/ordinary-private Bind/Switch/Resume/Release/rollback never
authorizes native End of the original local shell, including an already-Absent
record. Only an exact host-created generation may receive the freshly
authorized, lease-fenced Ended observation. During eventual installed/native
acceptance, exercise both domains alongside protected original-operation
reopen, correlated detach, replacement-generation refusal and occupied
persistent-writer adoption. The composition now has bounded controlled native
evidence, not actual-vault/provider/device or GUI acceptance.

Attachment-kind discovery must continue to publish/retry while an admitted
client is not draining output, and before accepting another client. The
controlled backpressure regression preserves the live writer and output order;
it does not make the registry takeover authority. Current macOS/Linux/Windows
qualification must still require exact Local/Remote displacement attribution.
The original #815 Ubuntu stale-Remote result and separate START registration
timeout remain retained; the deterministic starvation correction does not
establish either original cause. A failed controlled native START now projects
only the existing bounded, typed startup journal (or unavailable evidence),
alongside its original error; its registration deadline remains unchanged.

The controlled native attachment-outcome regression now forces actual daemon
lease contention after frontend adoption, then requires the same original
adoption to complete with one writer-epoch advance and real terminal I/O. Only
the read-only outcome observation repeats, within the original route deadline
and authority/cancellation checks; uncertain adoption, input and lease writes do
not replay. Its matching Busy/EOF shape does not establish the historical
Ubuntu failure's exact call site. This is owned-fixture evidence, not an
installed client or hosted-service qualification.

Persistent takeover has two distinct controlled native oracles: an active
writer must refuse a second non-takeover request before any pending takeover
exists; an already-pending takeover must independently retain its ticket and
old writer through a refused competing request. Both then require adoption
before writer replacement and prohibit input replay. Both execute on integrated
`9bc9ef4c`, alongside authenticated original exact-generation End: **3/0/0,
8.11s** with freshly built owned sessiond/PTY-child execution images. The first
case explicitly proves the original ordering; the second retains b7 coverage
and does not substitute for it. Current macOS host-control integration additionally
passes **27/0/0, 135.70s**, including the revoked-generation case reported failing
on Ubuntu; this is not Linux proof. Existing `76b9` ordinary-private native
6.00s remains separately attributed. Windows current CI and installed/native
platform acceptance remain required.

## Desktop pane qualification

| ID | Scenario | Evidence / status |
| --- | --- | --- |
| PN-01 | Desktop 2/4-pane geometry and keyboard/accessibility workflow | Pending Windows/macOS/Linux: integrated chrome, 1x/1.25x/1.5x/2x dividers/intersection, terminal padding on every edge, focus, narrow windows, long names, mixed surfaces and unread; compare to reviewed split-pane mockups |
| PN-02 | Live pane lifecycle and workspace recovery | Pending controlled native PTY/SSH/serial/SFTP continuity, shared dirty documents across windows, cancellation, secondary/primary close, all-window restore and corrupt/save-failure recovery; do not infer acceptance from headless tests |

PN-01 also requires default-off/explicitly-enabled hover handles, explicit Rearrange with
hover off, high-contrast pane focus, long names, unchanged terminal padding/grid,
keyboard destination selection, Above/Left/Swap/Right/Below, a safe owned
chip-strip detach target and menus across display scales. Check input before
and after first reveal/press, document selection/editing quarantine, layered
Escape, focus loss and stale/outside drops. PN-02 must exercise live
standalone↔group/group↔group swaps and dirty-document/session Close drops;
trailing native release/drag-end must leave the exact-source confirmation open.
Production-renderer and browser synthesized-DragEvent evidence is not native
OS dragging or cross-platform accessibility qualification.

Headless production four-pane and pinned-details/unread captures are available
through the existing optional UI-state gallery (`scripts/capture-ui-state.sh`;
scene IDs `desktop-panes-four,desktop-panes-details`). The same gallery includes
`desktop-panes-single`, `desktop-panes-equal`, `desktop-panes-unequal` (2:1
width), `desktop-panes-three` (two beside one), `desktop-panes-layout`, and
`desktop-panes-hover-{equal,unequal,three}`. Hover captures exercise real pointer
hover and assert that the details are not pinned. Pixel assertions cover
passive-pane opacity, not native platform or assistive-technology acceptance.

PAL-01 through PAL-04 additionally require native keyboard, IME and screen-reader
review of the larger grouped palette: category sidebar at wide sizes, dropdown
at narrow sizes, short-window scrolling, scoped multiword search, page navigation,
category Enter/popup Escape ownership, and unchanged terminal/document input after
dismissal. Responsive geometry, selected-ID stability, category filtering and
contextual pane-command inventory have deterministic headless coverage.
Production-renderer gallery captures are not native accessibility acceptance.

**GitHub tracker:** [#43 — Manual and usability verification inventory](https://github.com/fes/fesTerm/issues/43)

This document is the canonical inventory of behavior that still requires a
person, a native desktop, or a usability judgment. GitHub issues track
execution, ownership, and discovered defects; they do not replace the stable
scenario and evidence contract recorded here.

Prefer deterministic automation whenever a stable oracle exists. Keep a check
manual only when it depends on native platform integration, assistive
technology, visual judgment, reference-application screen semantics, or a real
usability question. A reproducible failure should become the smallest suitable
fixture, interaction test, snapshot, native smoke, or focused defect issue.

## ADR 0084 mobile HOST execution

After ordinary browser sign-in or an idle lock/suspend/account change, open
Find & connect before issuing any HOST action: no cancelled-work error should
appear. Existing diagnostics remain visible, while protected approval and
inventory are cleared. Repeat with an active discovery job and an active
control worker: both must still cancel and report cancellation without replay.
Deterministic tests cover these distinctions; native lifecycle acceptance
remains separate.

In HOSTSETUP-01 Settings, verify enabled access shows only the current installation
and epoch’s last reported starting/listening/stopped/failed state, labelled as
recorded status rather than a current connection test. Use **Check host process…**
through its existing review and confirm the observed process state appears. Refresh
must discard an older process observation, and disabled access must not display an
enabled status from obsolete runtime history.

Within HOST-03 / MOB-06 / TUNNEL-11, attach the retained styled 119×16 native
screen whose JSON exceeds 512 KiB; verify full recovered content, styles and modes
before activation, with no replacement shell or history truncation. Keep the first
terminal live while attaching a second authorized terminal. Capacity saturation
must return Busy; incompatible/oversized recovery must return Incompatible before
SNAPSHOT. Cancellation during recovery/adoption must retain admission until actual
work/buffers finish. Portable budget/codec tests cover these bounds; this does not
claim the newly built signed/native route has passed until separately observed.

HOST-03 / MOB-06 / TUNNEL-11 attachment failure: keep the viewer open after a
controlled connection failure. Check the short plain Connection closed guidance
and paused input. Open the existing terminal menu to read finite
stage/category/I/O-kind and unknown/original-action diagnostics without navigating
Back. Bottom Reconnect retries only the exact retained session; Close retires
only this local attachment. A generic failure must not invent an app-background
cause. After normal background/foreground, an adopted Running ordinary HOST tab
reattaches once only when unlocked and visible in the active terminal, without
host-chooser navigation. Verify exact host/account/logical/generation continuity,
no Ensure/Create, takeover or input replay, and history retained until authenticated
snapshot adoption. A failure remains in the terminal with explicit Reconnect and
Close; repeated foreground frames must not loop. Lock/background/close/sign-out,
changed tab/screen or stale attempt must discard late completion. Missing native
key, changed host identity/policy or absent/changed generation refuses inline.
Physical iOS/Android foreground recovery is separate native evidence. Exercise relay/authentication, snapshot/activation and
live-stream failures without exposing raw transport text, headers or credentials.
For a successful shared-profile connection, verify its advertised name labels the
tab while the exact target/generation and creation-OFF policy remain unchanged.
Framed portable failure tests do not complete Simulator/device/native acceptance.
For synchronous HOST input/first-viewport refusal, read the existing diagnostics
before reviewing/reconnecting: confirm input versus viewport-resize and the finite
`full`/`closed`/`too-large` category. Closed shows an available prior finite HOST
cause or unknown; invalid dimensions are distinguished. No command text, secret,
input length or queue capacity should appear. Refusal must still retire the
attachment and reject continuation without replay; earlier accepted input may
have executed. Portable tests exercise these categories and cancellation, not
the actual native queue-saturation cause or successful long-command delivery.


Within existing HOST-03 / MOB-06 / TUNNEL-11, discover an owned host and verify
its friendly description (or name/locator fallback), then open **Connect this
device**. Focus and edit the fingerprint using normal hardware and software
keyboard routes; paste multiline host connection details and verify exact target
field and line preservation. Switch account/host/recipe while an edit is pending:
old native input must not populate the new review. Editing either verification
field must clear consent and inventory, require independent verification again,
and issue no HOST operation. Exercise the same native input route for local
profile/session names. CPU field-document/consent regressions do not qualify
native keyboard, clipboard, owner approval or terminal I/O; record actual iOS
Simulator/device and Android emulator/device results separately.

The opt-in shared `host-clients` application now executes selected HOST inventory,
exact attachment and explicitly confirmed Create/Ensure through the bounded
shared worker and actual `HostSession` frontend adopter. Android forwards the
same optional boundary; the offline fixture and legacy live-SSH defaults do not
change. Host tests exercise inert save/import, stale account/recipe rejection,
bounded original-action retention, direct native-callback cancellation and
framed snapshot-before-activation/no-replay behavior. The separately selected
native helper fixture exercises signed SSH, independent real PTYs, exact
original issuance and actual stored/presented output. These are not device,
native-vault or GUI acceptance. Fixed combined source `c5f2d024` passes all
sixteen actual-helper routes, individually selected once with freshly built
private helper copies measured before/after each command. The new mobile
adoption route and both frontend/collector oracles pass; the original a13a
2-pass/14-fail receipt remains retained. The combined Simulator executable
links but was not launched. Exact source/tool/helper attribution and remaining
gates are in [the qualification receipt](milestone-progress.md#qualifying-the-combined-executable-mobile-host-client).

The native mobile adoption fixture keeps post-cancellation Capabilities and
inventory observations within one existing deadline. Only these read-only
observations may be repeated after typed Busy or OutcomeUncertain; uncertainty
never proves a persistent target absent or permits mutation replay. The retained
macOS CI handshake refusal does not identify the inner contention boundary.

The lifecycle child adds explicit, separate End confirmation from authorized
inventory or the adopted HOST tab menu. Exact protected owner/account/endpoint,
logical/native generation, original operation and native/request epochs are
revalidated; native PID/namespace stay private to the host journal. Closing or
Disconnect routes the old attachment through bounded background correlated
retirement, not End. Focused framed tests prove late detach cannot touch a new
frontend and lock still emits no detach/replay. Two individually selected
controlled native SSH/PTY cases prove original End cannot stop a replacement,
persistent detach survives/re-adopts actual output, and only the owning temporary
lease ends. Native End still returns **OutcomeUncertain** after StopRequested.
A separate exact-generation observation can now return Ended only for a
previously bound generation authoritatively reconciled absent under fresh End
permission. One new isolated real SSH/native-helper case confirms the original
End operation; ordinary Lookup absence, missing records, replaced generations
and retired or never-bound records do not authorize that reply. The existing
End/replacement case is unchanged. This does not requalify the older
sixteen-case matrix or establish physical lifecycle/vault behavior.

At exact integrated `7ad13c6d91a6fa517adaa5acb203ef698b256a1f`, required Ubuntu
run `42957155359`, job `130314852211`, retained **18 passed/1 failed/0 ignored**
in 174.15 seconds. The failure was the first OutcomeUncertain assertion in
`native_authenticated_runtime_end_confirms_original_exact_gone_generation`;
its actual worker outcome was not printed. The raw SHA-256 is
`5c8a711c4117b77134114f211092067250a551dcf9a1942921bb56aef12f11eb`.
The minimal followup adds only content-free test outcome/stage diagnostics and
a deterministic label fixture; it is not a proven runtime correction or Ubuntu
acceptance. The initial OutcomeUncertain, later exact Ended, unresolved/
resolved state and original-operation assertions remain strict and unchanged.
The separate `0bc` host-control failures do not establish this failure's cause.

After explicit secondary-slot activation, exact diagnostic child
`15e768ada48cbe4563490f476cee6669e12881eb` passes its new diagnostic unit
**1/0/0, 0.01s**, and one execution of
`native_authenticated_runtime_end_confirms_original_exact_gone_generation`
**1/0/0, 1.63s** on macOS. Its original assertions verify initial
`Failed(Control(Refused(OutcomeUncertain)))`, unresolved issued state, subsequent
authoritative absence and exact-original Ended without changing the operation.
The single new-source Mac case does not explain the retained Ubuntu failure,
replace its missing actual outcome or qualify the complete 19-case selection.
Affected bridge `--features host-routing --lib --tests` strict Clippy, direct
edition-2021 rustfmt, traceability against actual PR base `6614c990` (311 edges)
and diff checks all exit zero. The empty private target was built offline with
jobs1/debug0/incremental0; both helpers were newly built and byte-copied into
owned `target/ne`, with identical pre/post source, executable and compiler maps.
The immediate free-memory probe was 46%; live guarded samples stayed at least
49%, without a pause. The target lock was free and owned processes absent at
closure. First nonfatal toolchain `rust-objcopy`/missing-LLVM stripping warnings
are retained in raw logs; no SDK, installation or OS repair was attempted.

Published exact `e6e4b8a2b03cf17c7b9dc9cb28b991956f45a162` has a distinct
required macOS CI native19 result: **19/0/0, 175.03s**, including exact End,
revocation and both adoption oracles. Its raw SHA-256 is
`9048b9e2a41312ced042bf16cce897dc14ccf30a7f474947b670473876dceb06`.
This is neither the local15e single-case result above nor qualification of a
future Android-composed source.

The same e6 required Ubuntu run `42972036126`, job `130362499594`, instead
fails host_control27 **26/1/0, 45.53s** at
`absence_denial_revocation_cancellation_and_generations_remain_distinct`,
`tests/host_control.rs:1195`: the initial ensure must return exactly Denied,
but the actual result is not printed. The retained journal is empty version2,
issuance epoch1, generation0, with no sessions or operations. Raw SHA-256:
`e3d47ed2c7553ac709f88a77ac63b57a48af71caf94ec470a989b5450358893c`.
Ubuntu native19 is **not reached**, so the historical7ad End result is still
unknown. Controlled diagnostic panic fixtures that pass are not this failure.

The bounded source-only followup instruments that exact failed assertion plus
the two distinct historical0bc sites: live-resume ensure (macOS, typed Busy at
line1929) and initial owner inventory (Ubuntu, typed Busy at line2073).
It emits only a fixed call-stage and exhaustive control-error tag on failure;
successful payloads are opaque. The co-located deterministic renderer test
covers all13 errors plus opaque/no-Debug success, but has not been executed.
Original callbacks, issued operations, success/denial predicates, deadlines and
all later authority/generation assertions are unchanged. No production fix,
common cause, fresh native acceptance or retry is claimed. Cargo/native checks
remain pending the parent's combined-source qualification and source gates.

At exact normal `2b151c0ce143181687bfa37d73c1548791de5e43`, the fresh
matching-helper execution separately passes host_control28 **28/0/0, 69.66s**
but fails controlled native19 **18/1/0, 203.44s**. The failure is
`native_authenticated_runtime_live_policy_fences_actions_without_stopping_shells`,
`host_runtime/tests.rs:2322`: immediate exact `observe_local(...).unwrap()`
returns typed Busy. Raw SHA-256:
`58faa106a73fac858fcbecb07d7340a98fe4338a17a0295d98331d6b95b4f53d`.
Exact End, both adoption/takeover and isolation cases pass at that source;
neither the native selection nor the failed case was retried.

The sealed before-abort snapshot retains an exact Running record with identity,
revoked grant, connected=false, pending=None, stopped=false and persistent
lifetime. Journal and generation try-locks are intentionally nonblocking;
generation polling/disconnect bookkeeping continues in the independent daemon,
and client EOF does not join authenticated server cleanup. The exact contending
owner and duration were not captured: attachment authority/cleanup Busy logs
are not identification of the `observe_local` producer, and no production
lock leak is established.

The initial source-only `da7f23c2` correction waits only for local observational Busy using the
existing eight-second/10ms fixture prior art. It retains the exact target and
observation fields, requires Running at this live-shell boundary, returns all
other errors immediately and leaves exhaustion as Err(Busy). Three new
paused-clock tests were **unrun at that source freeze**. Every original revoked/local-resume/no-input,
generation, independent-process and cleanup oracle remains strict; no creation,
admission or End retry is introduced. Qualification initially awaited source gates and a
fresh matching-helper execution grant. The owned failed-process SIGTERM after
evidence copies is cleanup, not ExactEnd or authoritative absence. The fixture's
MemorySecretStore/protected owner policy/private native journal do not qualify
file-vault, native OS vault, provider, installed-service or GUI acceptance.

**Subsequent exact-`da7f23c2` local macOS execution:** the three paused-clock
`local_observation_wait_` tests pass **3/0/0, 0.01s**, including exact eight-second
Busy exhaustion, unchanged successful fields and immediate refusal of every
non-Busy error. The changed ignored live-policy case passes **1/0/0, 9.16s**,
once with repository host-routing/relay features and intended serial selection;
all key/host/session revocation, exact Running target, local adoption/no-input,
independent-daemon and cleanup oracles execute. This is not a full19 rerun:
the eighteen earlier passes and original Busy failure remain **2b-only**.

Sessiond/PTY images are exclusive byte copies of the immutable **2b-compiled**
pair (`bf05c05b`/`4994e4fc`), not rebuilt at da7. All production inputs,
manifests/locks and compiler hashes are equivalent; the changed bridge test
binary is compiled from da7. Matching host-routing/relay all-target strict,
fmt, actual-full-base6614 trace311 and diff checks pass on pre-existing
Rust1.99.1. Seven command triples retain identical2,063-source before/after maps
and helper/tool hashes. The timeout is cooperative, not a hard interruption
of blocking work. Sampled PID/listener closure and native fixture lifecycle
checks are not an exhaustive trace of every short-lived process/port.
Full required CI/workspace/release/1.98, Linux/Windows/cloud/mobile/GUI and
native OS/file-vault acceptance remain open. The following docs-only child
requires parent continuity gates/final proof before any promotion.

In an explicitly owned iOS/Android native window, still verify:

- jetsam/disk-full receipt preparation: deterministic non-relay fixtures now
  prove staged atomic no-replace publication, write/rename cleanup, inert
  abandoned staging and exactly-one-key recovery, but actual native
  filesystem/quota/jetsam and vault execution remain unrun; malformed final
  metadata must remain Storage rather than being repaired or treated absent;
- opening/importing/saving while offline performs no discovery, sign-in or
  trust/enrollment; only explicit Find/refresh uses the chosen signed-in account;
  service omissions are not session absence;
- native sandbox receipt privacy/backup policy and native vault
  locked/unavailable/missing behavior, exact independently confirmed fingerprint,
  host-local owner approval and imported-recipe first-execution consent;
- exact host/principal/logical/generation/launch/lifetime selection, visible
  fresh capability and creation/temporary permission, and truthful Busy,
  unknown, denied, revoked, offline and lost-reply states;
- active and parked terminals under real app-lock, foreground loss, suspend,
  account removal and credential rotation: immediate input gating, no replay,
  no automatic reconnect, no false detach; independently observe the daemon's
  60-second generation/heartbeat-fenced grace and stale replacement immunity;
- actual mobile terminal snapshot/output isolation, phone/tablet scrolling,
  software-keyboard/safe-area behavior, accessibility labels/focus and actionable
  approval/uncertainty errors.
- explicit End confirmation versus Close/Disconnect on persistent and temporary
  sessions; cancel and stale account/tab/generation/lock confirmations; late
  detach/End replies while another foreground tab is installed; independently
  observe native process lifetime without mistaking StopRequested for Ended.

The protected mobile restart slice captures original Create/Ensure/End before
effectful writes and explicitly reopens the same native-vault set. Deterministic
tests cover a fresh subprocess with an injected **synthetic memory-vault
snapshot**, old UUID/epoch/body on a newer handshake, exactly one request,
before-write failure, ambiguous after-write failure, cancellation, lock,
missing/corrupt/scope-changed data, bounded unresolved originals and exact Ended
settlement. This is not a native vault or physical process-lifecycle oracle.
The seventeen-exact-Ended UI fixture also proves confirmed Ends cannot exhaust
the sixteen-original lifetime cap after discarded UI completions.
Three focused Unix HostUi cases additionally prove all-or-nothing rejection of a
foreign-account recovered batch, stale account/selected-context result fencing
including a valid empty old-store batch, and no Create/End issuance or worker
before explicit protected reopen. They use actual memory-backed private receipts,
framed uncertain original Ends and positive valid-scope/consent controls, not
invalid metadata prerequisites. They do not qualify native vault or GUI behavior.
The explicitly selected
`native_protected_original_end_reopens_and_settles_exact_generation` composition
case passes1/0/0 at immutable `c803e619` with its fixed owned helpers and
`testing` feature. The first nonnumeric synthetic-account failure remains
preserved separately: it reached only protected receipt setup, not SSH/Create.
The corrected-source execution reaches real control-role SSH proof, runtime,
native adapter, helper and independent PTY. A fresh protected-memory-store
reopen/handshake retains the original Create ticket/epoch without a duplicate
PTY. Another reopen retains the uncertain End ID/exact target; wrong-generation
Stale and missing-lease Unknown retain originals. Only exact Ended after
authoritative native absence and restored exact lease prunes its creation/End
pair, leaving the wrong-generation original. End has no issuance-epoch field.
This does not qualify terminal-role frontend adoption, mobile GUI/lifecycle,
live NativeVault, changed host issuance epoch or physical-device behavior.

Native acceptance must additionally kill/reopen the owned app before a send,
after a lost reply and between private-marker/native-payload acknowledgements;
explicitly reopen with fresh current account, protected key, native privacy
epoch, capabilities and fresh launch/End consent. Observe the identical original
on the host, no duplicate generation, no automatic network/sign-in/retry and no
input replay. Exercise quota/jetsam, locked/revoked vault, missing pending payload,
corrupt final/index, owner/account/endpoint change and stale selected original.
An unmatched pending marker remains uncertainty, never empty state or a new ID.
Check native backup/privacy policy: only opaque references/commit marker belong
in the private index; no tickets/credentials belong in profiles/workspaces.
Pre-checkpoint-version lost originals cannot be recovered retroactively.
Ordinary mobile recovery must use the exact discovery-retained index/vault even
when the profile path differs; cancellation and changed issuer still refuse.
Portable production-composition fixtures preserve an unrelated profile root and
original issuance across epoch changes. iOS native first-Create/reopen remains
pending: its first generic checkpoint refusal does not identify an I/O cause.

Native cold-start qualification must also cover the same authenticated
provider/account after credential rotation, login rename and local account
profile recreation: reopen the original operation/target without rewriting its
protected review or sending automatically. A changed account and a late
completion under the old full credential snapshot must still refuse. The
deterministic memory-vault fixture is not native account/vault evidence.

Creation and End each remain bounded to sixteen protected originals and 64KiB
total; only exact terminal Ended automatically retires originals, never native StopRequested.
The separate default-No local Forget review must name one exact original and
the current host/account/privacy/request context. Confirm that cancel, lock,
account/context/selection drift, concurrent work and failed/unconfirmed native
updates retain UI history; only a correlated successful local completion drops
the selected entry, preserving other operations/epochs/targets and bounds.
For both purposes, fill sixteen slots, observe the seventeenth refusal, then
explicitly Forget one and verify capacity returns without automatic execution.
AlreadyMissing refers only to the selected record in a successfully validated
native payload, not a missing vault or a remote absence. Keep the remote session
running and verify no End/detach/retry/replacement or other-client revocation.
Deterministic memory-vault/action tests do not qualify these native/device flows.

Android reserved creation has a source implementation and the isolated native
evidence below, not full HOST/device-workflow acceptance. The owner-approved
boundary was documented before coding:
`NativeAppPrivateRoot::current` obtains an opaque, pinned current-application
root through the secret-store facade. Java anchors the current Context's
private data directory before validating its exact native storage child; the
fixed receipt directory retains its existing `getFilesDir()/festerm` location.
The portable ancestor policy is unchanged. Android foreground receipt/reopen
workers use the capability; `OriginalStore` retains that index rather than
reconstructing path authority. There is no public raw-root constructor,
bridge-to-JNI dependency or file-vault fallback.

**Historical composed source freeze (`e6e4b8a2` + `b05bc1c0`):** the native pinned index and
typed local Forget reviews coexist without reconstructing path authority.
At that freeze the new portable cloned-index/Forget regression and composed-head
tests/strict/cfg/fmt/trace checks were unrun; three composed source gates were
also pending. The minimum execution was secret-store library, portable bridge
`--no-default-features --features testing --lib`, and mobile
`--features host-clients --lib`, plus matching all-target strict and Android
target checks. Record actual selected counts and per-command source maps,
logs and exits before claiming qualification. Existing eight Forget bodies and
both native takeover orderings must remain intact.
On Android, separately exercise native cold-start recovery followed by review,
cancel, snapshot/context drift, lock and exact local Forget confirmation in the
same pinned namespace. Preserve unrelated originals and interrupted markers.
Explicit Desktop Forget is a capacity mitigation, not Android full-workflow
acceptance or permission to repair pending native material. Historical factory
and publication campaigns below do not qualify this composed source.

**Bounded native-index increment (executed at exact `ad219ad7`):**
`smoke-android.py --native-index-validation --serial <new-owned-emulator>`
selects only the registered `NativeIndexForgetSmoke`, requiring a debug
`build-android.py --offline --recording-validation` APK. The packager explicitly
enables Rust debug assertions and verifies both root and index JNI exports;
a debuggable APK alone is not evidence that Rust compiled the hooks.
`smoke-android.py --build-only --sdk <existing-private-sdk>` compiles and signs
the instrumentation APK without querying ADB, installing or running any case.
After three source gates and separate coordinator guest GO, this fixed case
used real native receipt/key/payload storage, separate production root/index
reopen with positively identified native same-namespace identity, an uncertain
in-memory injected peer, review-only no-op, changed-record BindingMismatch
without deletion, retained-store fixture-only confirmation and byte-exact
preservation of the unrelated End original. Only scalar success/failure may
cross JNI or enter test output. No path/FD/context input, memory fallback,
namespace rotation, remote authentication or production consent is permitted.
`FESTERM_ANDROID_NATIVE_INDEX_VALIDATION=1` selects it in the optional runner
only with an explicitly selected emulator. Host memory-oracle tests and Android
compilation do not execute this case.

Actual frozen-APK execution uses direct installed instrumentation, not a rebuild
or the optional wrapper's replace-install path. The first fresh guest's case
passed once in **9.863s**, but its collector campaign remains **exit1/missing
post-enforcing**, because it required an invented instrumentation marker.
Fourteen offline parser/control-flow tests qualified a NEW private collector;
no production fix or APK change occurred. Its separate fresh API35/target36
guest passes **1/0/0, 16.386s**, ADB/campaign exit0, actual untrusted-app domain
and Enforcing before/after. Post attempt/result/completion are independently
recorded before cleanup. Scalar0 follows Java's PASS-only-on-zero assertion,
not a separate scalar print. All installed APK/native/both-Dex bytes match;
the 89-entry seal includes 51 numeric command receipts plus four setup zeros.
All 67 observed PIDs depart, 12 recorded listeners close, three owned guest/auth
directories are destroyed and two target locks are free. Synthetic leftovers
remain until that destruction; no store pruning or namespace rotation occurs.
The [canonical evidence/hashes](adr/0084-host-based-dev-tunnels.md#android-native-indexforget-runtime-evidence)
retain the first failure and all prior campaigns unchanged.

Different-native-namespace refusal, full HOST/provider recovery, native-vault
authentication, GUI/default-No/privacy/account/pending fences, app-lock/
cold-start composition, API36 runtime, physical devices, TEE and ADR completion
remain unproved. Deliberate sixteen-per-purpose/64KiB bounds and existing
explicit local Forget are unchanged, not an absent source mitigation.
This successor is docs/trace-only; its required CI is UNRUN, not inherited from
the earlier `406ca499` green head. No Cargo suite, rebuild or additional native
execution is attributed to the docs child.

**Subsequent portable qualification at exact `d454e7a7`:** secret-store
17/0/0 (0.02s), portable bridge 101/0/0 (8.27s), mobile 229/0/4 (15.54s).
All eight existing Forget cases and the new cloned-index namespace/snapshot
case execute successfully. Three matching affected host all-target Clippy
profiles pass with `-D warnings`. Actual Rust 1.99.1 `aarch64-linux-android`
type and strict checks pass for the five production libraries, including
live-SSH, HOST clients and the debug native-factory validation hook; no APK,
JNI invocation, guest, Keystore or device execution is attributed to these checks.
Fmt, traceability against actual base `6614c990` (311 edges) and diff checks pass.
All twelve command receipts retain identical 2,063-source before/after maps
and tool hashes; jobs1/debug0/incremental0/offline/locked, minimum sampled free
memory 52%. All 324 observed PIDs are absent and both owned target locks are
independently free. Four existing actual-widget/gallery screenshot captures
remain ignored; vendor/dependency and optional debug-stripping warnings remain
visible, not suppressed or repaired.

The following exact-`856702af` normal diagnostic composition is **source-only**.
Its host_control test bytes are exactly that qualified child; all other Rust,
production manifests and lockfile remain d454. Portable results are not a new
joint-head run. Fresh joint source gates and explicit authorization precede
new matching helpers, HC28 (including the 13-error/opaque-success unit) and
native19 or the bounded relevant selection. Keep the two takeover orderings
and exact-original End distinct. Actual e6 macOS native19 remains e6-only;
e6 required Windows also succeeds, while Ubuntu's initial denied-ensure result
and historical7ad End variant remain unknown. No common cause or fix is inferred.

The native namespace uses bounded same-process admission plus a cross-process
file lease for all reads/writes/deletes. Create-new refuses base, `.bak`, `.new`
or `.reserved` collisions. A private empty `.reserved` marker and directory are
synced before exclusive `CREATE_NEW`/no-follow base creation. The complete base
is forced and its directory synced before marker deletion and final directory
sync/acknowledgement. No hard link or replace-capable rename is used. A retained
marker refuses reads, updates and deletes even for an empty/partial/full base.
Every failure remains explicit, including deletion/final-sync uncertainty
after a complete base is durable. Existing native AES-GCM/reference AAD is unchanged.

**Host automated evidence:** the corrected host selection covers production
namespace faults at marker/base creation, partial write, force, publication,
marker removal and final sync, plus owner/scope and real concurrent processes:
five Python tests including 35 actual JVM cases pass at frozen `d89fc146`.
Production Java and extended smoke compile against existing API35; inputs and
full tracked-source maps stay identical during both commands. Historical `e462c59b` had
23 host JVM passes but is reliability-blocked by the Android SELinux hard-link
denial; those passes never establish Android compatibility. These tests are not
Android `Os`, JNI, Keystore or device execution. Inherited frozen Rust qualification passes
337 tests (mobile 224, secret-store 17, portable bridge 96), with four existing
mobile ignores; Rust source equality, not a Cargo rerun, carries that evidence. Affected
all-target strict checks pass on Rust 1.98.0/1.99.1.
Existing protected-record tests retain foreign-account/key/installation/
principal refusal; the generic store gains no account bypass.

**Native prerequisite:** run the extended Android `PlatformSmoke` on an owned
emulator/device. The first frozen `e135da90` campaign now supplies API35 enforcing
untrusted-app Java/native publication, descriptor, Keyguard and privacy evidence,
but **not Rust-factory invocation**. A separate opt-in root-factory case must call
the debug-only, no-argument scalar native-validation hook, which uses the real
`NativeAppPrivateRoot::current()` and validates identical roots and fixed-child
creation/reopen. Missing/refused hooks fail; symbols alone do not qualify. Record
the fresh target36 APK, source maps and actual API35 invocation separately;
physical devices, TEE and full HOST recovery remain unqualified.
The focused case now passes once at implementation freeze `495f700f` on a fresh
API35/enforcing/untrusted-app guest. Its no-argument debug JNI entry calls the
actual Rust factory twice and requires validated root/fixed-child identity;
missing/refused hooks cannot report success. The target36 APK, immutable library,
scalar native result, process-domain attribution and identical 2,037-source maps
are retained separately from the unchanged first campaign. Package, affected
Android Rust 1.99.1 strict, five focused host tests, fmt and trace311 pass. The
existing Rust 1.98 toolchain lacks Android std, so no Rust 1.98 Android strict is claimed.
Fresh source gates and evidence approval remain pending; this is not full
native-vault/protected-original HOST or physical-device acceptance.
The focused commands are `build-android.py --recording-validation` followed by
`smoke-android.py --serial <owned-emulator> --root-factory-validation`, with the
same explicit private SDK/ADB environment. The existing POSIX optional runner
selects this case instead of whole PlatformSmoke when
`FESTERM_ANDROID_ROOT_FACTORY_VALIDATION=1` and the explicitly isolated emulator
serial are supplied; global optional-validation consent is still required.

The original publication case requires an owned
emulator/device: validate native root owner/location, encrypted create/read/
update/no-replace/tamper/delete, and preserved backup/new/reserved collision
artifacts with typed read/update/delete refusal. Both ordinary put and the
reserved-reference shared native path must acknowledge creation with no marker,
reject a second create with different bytes, and preserve the original value.
This actual Android SELinux/JNI/Keystore/device smoke is required **before
consumption**, even after corrected host and compilation gates pass.
Historical Android Rust mobile checking passes with the
existing NDK 27, and production Java plus smoke compile against existing API 35.
That historical checkpoint was compilation only and lacked API36 tools.
Separate disposable-emulator authorization installed only the missing API36
platform/build-tools in a session-local SDK for the first campaign; the global
SDK remains unchanged. The new focused continuation reuses that existing private
SDK and records actual target36 APK/dex/linking with API35 runtime, not API36
runtime. Locked native storage remains unavailable,
never an empty store.
No incomplete-anchor repair, retained-original cap change or automatic
retirement is included: existing permanently incomplete anchors and the
16-original bound still block the affected flow rather than lose originals.
Mobile sharing, physical restart/End/detach/lifecycle, live cloud/device/vault
evidence and usability remain open. Desktop local Settings/Remote Access and local sharing are a
separately owned HOST-03–05 slice, not implemented or claimed by this increment.

## Host-based Dev Tunnel UI redesign evidence

For the approved account → host → sessions browser, capture Desktop wide and
narrow layouts and iOS/Android host list/detail navigation. Verify consistent
padding, separated controls and one existing-session Connect row when the same
logical session is also advertised by a shared recipe. Same-name sessions with
different identities must stay distinct. For duplicate discovered host display
names, verify full wrapped locators are visible at phone widths and accessibility
can choose each exact host. Rendering must not connect or imply online status;
selecting one row must target only its locator. The rendered phone regression
covers long common-prefix locators and duplicate descriptions; native Android/iOS
selection and screen-reader qualification remain separate. Refresh hosts acts on the selected
account; Refresh sessions and New host shell act on the selected host.
Save as profile belongs to an exact session; a saved shortcut is labelled locally
and does not rename or alter the remote shell. Exercise the new-shell form with
and without optional local saving, failed saves, cancelled creation, uncertain
creation and explicit original-action recovery. No shortcut may precede confirmed
creation, and retries must not create a replacement. Creation OFF preserves
authorized existing-session connection but cannot start an absent/stopped shared
shell. These current-source native/layout checks remain open until exercised;
synthetic screenshots and portable tests do not establish cloud/vault acceptance.

The follow-up workflow repair removes automatic new-profile discovery, keeps
create-if-missing explicit and editable, consolidates ordinary local sharing on
the protected profile catalog, and renders shared profiles on mobile. Public
metadata may be deliberately retargeted for future connections; protected
receipts, live attachments and already-issued operations retain their original
binding. Host-side GUI approval remains separate from discovery and sign-in.
The iOS builders expose an explicit `--host-clients` mode and TestFlight selects
the HOST client graph; build receipts are not device execution evidence.

Within the existing HOST-01 / HOST-04 Settings scenario, review normal Enable
and Check host process at native narrow and normal window widths. Confirm task
headings/buttons and selected account, friendly host name, creation/startup and
signed-component disclosures are legible. Keep account-based shell/file/command
access warnings. Normal review must not show operation enums, installation epochs
or release-fetch instructions; those remain reachable in Advanced / Recovery.
Not now must dismiss without work; Confirm must retain the originally reviewed
operation and fail closed after changed scope/settings. A process check must not
start/stop the host or claim a working endpoint. Fresh native screenshots and
usability review remain pending for this copy change; prior source/ec87 captures
are historical evidence of the finding, not validation of the candidate.

The opt-in `dev-tunnel-workflow` VM adapter mode exercises real GitHub and Dev
Tunnels service/client integration for the controlled `fes-festerm1` account.
See [the operator procedure](dev-tunnel-workflow-lab.md). Missing native sign-in,
protected owner receipt, isolated fixture or host approval is **blocked**, not
passed. Creation-off/on phases use stable owned logical IDs and exact detach;
there is no account signup, password login, global cleanup or anonymous access.
The password record remains local-only outside the repository. Native GUI
setup/approval, clipboard/browser delivery, host-disable behavior and physical
iOS acceptance remain separate checks; this runner cannot qualify them.

The November 2026 desktop/iOS redesign requires synthetic normal/error captures
for accounts, sign-in, host settings, eligible local sharing, discovery,
authorized sessions, named durable creation and profile connection. Capture
desktop wide/narrow layouts and mobile safe-area/text-scaling states; measure
padding, containment and action targets before visual acceptance.

Deterministic tests cover public recipe compatibility, explicit command
boundaries, session-name validation and stale publication. These do not prove
native clipboard/browser success, Keychain/vault behavior, signed-host readiness,
separate owner approval or actual private Bind/Switch. Exercise those on an
owned qualified host with real protected storage, including expired account,
changed account/pin, denied creation with an existing session, uncertain create
retry, disable preserving durable processes, and cancellation preserving drafts.
Keyboard/focus, screen-reader announcements and iOS touch targets remain native
or usability evidence. Shared Android regressions are required when mobile
shared code changes; Android-specific redesign is not added here. Light mode
is explicitly deferred.

Synthetic evidence includes seven Desktop wide/narrow/off/requested surface
captures and twelve phone/tablet host discovery/session/create/profile captures.
The host-enabled mobile library passes 259 tests and compiles for the iOS
Simulator target; neither result is a real-service or native-runtime acceptance.
Synthetic captures and earlier UI reviews provide partial layout evidence, not
current native visual acceptance. Require the normal title `Find & Connect` to
center across the whole content width, with balanced space opposite Done, on
phone and tablet. The geometry regression covers both normal and profile-edit
titles, non-overlap and the 44-point Done target. Native header alignment, text
scaling, truncation, touch targets, the centered tablet column, disclosures and
creation-action visibility still require visual and usability checks.
Source and regression checks also require
explicit review of imported custom launch/lifetime settings before creation and
preserve logical-resume policy when renaming a profile with inventory loaded.
Account-status presentation is source-reviewed, not visually qualified.
Remaining full-chrome, transient interaction, keyboard/focus, native vault,
clipboard/browser delivery and physical-device evidence is still required.
Inherited app-wide primary-action text contrast (3.92:1) and subtle control
boundary contrast remain design-system debt; changing shared theme tokens and
their unrelated baselines is outside this dark-theme-preserving workflow slice.

## Normal account-based remoting correction (ADR 0086)

The required normal path is GitHub sign-in, automatic host listing, then host
expansion to authorized sessions/profiles and permitted creation actions. No
manual fingerprint, OwnerBinding JSON, verification checkbox or per-device host
approval belongs in that path. Explicit advanced owner administration remains a
separate workflow. The manual path exercised in the earlier lab campaign is
historical diagnostic evidence, not normal-workflow acceptance.

For Desktop `HOST-01`, enter **New Session → Dev Tunnel** with no account, one
account and two stored accounts. The first view must be **Find & Connect** with
the account/host sidebar and right-side sign-in, loading, empty or error state;
it must not first show the old stacked host list. Confirm one automatic directory
request for the selected account, explicit Refresh after failure, scoped Sign in
again after expiry, and no host inventory/key/terminal action before host selection.
Switch accounts while discovery is pending and reject its late old-account result.
Select a host to enter its session workspace inline in the same tab, without a
second Find & Connect modal. Its title and page insets must match the directory.
At 752×516, load seven authorized sessions and scroll
the whole workspace to reach every session and its action; account/host controls
must not consume a fixed header above an unusable session viewport. Check Escape
returns to the directory. Escape in About or another blocking confirmation must
close only that overlay and retain the selected host. The profile editor’s
host/session picker remains a modal owned by that draft. Also check narrow reflow and separately collapsed
Advanced legacy form. Focused CPU regressions cover the
route and request witnesses; native visual/keyboard/real-provider checks remain
required and are not established by those regressions. Hover duplicate friendly-name rows and verify each
public Dev Tunnel locator is distinct and readable without selecting or refreshing.
Check both the normal host sidebar and profile host picker; native hover/DPI and
accessibility delivery remain manual.

Automatic directory and denied-by-default route/proof primitives have portable
regressions. Ordinary server/client and host-expansion integration have focused
tests, controlled native-helper coverage, workspace compilation and strict lint
checks. Fresh three-platform CI and native acceptance remain open. Qualify fresh
Desktop/iOS/Android clients against
all three server OSs with creation OFF and ON, private targets excluded from both
inventory and direct operations, exact existing-session reuse, and paired native
screenshots. Keep fresh matched-grid Copilot initial-screen checks under DT-02.
Legacy installations retain OwnerOnly until an explicit reviewed migration while
disabled; verify that the existing daemon/shell/catalog survive. Test fresh
ProviderOwner installations with no administrative owner keys. Sign-out, bound
credential replacement and privacy lock cancel affected connections without
terminating durable shells; choosing another stored account for new discovery
must not retarget independently bound live tabs. Neither UI tests nor a valid
signature alone establishes ordinary authority or native acceptance.

In Desktop Enable review, verify the account-connection choice and the notice
that a shared shell runs with the host user's OS permissions. Refreshing an
existing OwnerOnly installation must keep that mode, and editing either access
or creation policy must invalidate the review. With creation ON, explicitly
create a generic durable shell as well as ensuring a shared profile; with
creation OFF, both generic creation and ensuring a stopped shared profile must
refuse, while the current running shared generation remains attachable. No
temporary-session or End authority follows from normal account access. Preserve
the original action after an uncertain creation result.
Verify fresh ProviderOwner Enable starts the listener through the shared native
Start path with zero administrative keys, without opening Advanced recovery.
This must not enable automatic OS sign-in startup. Cancellation or a changed
scope must refuse/retain uncertainty without silently issuing a new setup.

Connect the same opted-in local profile on the server and remotely. Both must
identify the same logical session and exact daemon generation; local Connect
must not create a sibling in the legacy session-name namespace. An explicit
local Connect may start its catalog shell while remote creation is OFF, without
starting the HOST listener. Workspace restoration may only reuse an already
running generation and must not prompt for credentials or update policy merely
to restore a tab. After unsharing or editing a disabled profile, local Connect
must retain that namespace and the current recipe without re-enabling remote
access. Missing, corrupt or foreign catalog state must refuse rather than
silently starting a fallback shell. Verify genuine legacy profiles separately.
Changing a running profile's launch command must report a recipe conflict and
preserve that generation; applying the new command requires an explicit restart.

Stopped-profile restoration has deterministic tab/controller and rendered
overlay coverage: it shows **Stopped** and **Connect**, accepts no shell input,
preserves tab identity/name on completion, reports asynchronous launch failures
in that tab's Diagnostics, and refuses stale success/failure publication after
navigation, closure, content replacement or profile removal. Native Windows,
macOS and Linux qualification still needs a stopped catalog profile restored
alongside a running sibling: verify no automatic shell creation, then explicitly
Connect and verify the same tab attaches to its catalog generation without
starting the HOST listener or creating a legacy sibling.

For Desktop ordinary connections, qualify native lock/suspend cutoff both
during bootstrap and after terminal attachment, without waiting for a UI frame.
The session monitor reuses the existing platform privacy boundary (Linux logind,
macOS notifications, Windows shared monitor); recording's additional Linux
capture restrictions remain separate. After unlocking, an explicit new host
selection must obtain a fresh privacy context while old connections stay
cancelled. Monitor installation failure blocks the connection with an actionable
message. Portable cancellation tests do not qualify native event delivery.

After an advanced administrative owner-policy revision, confirm old ordinary
channels revoke and new attempts request a host policy refresh. The host's
diagnostic must identify the required Disable → Enable without credentials or
provider response content. That reviewed lifecycle refresh must preserve durable
sessions and allow a still-authorized, non-denied client to reconnect. Repeat for
an expired ready provider identity. This initial explicit-refresh limitation is
separate from ordinary account sign-in and requires no manual client pairing.

For the macOS server, use the preserved default Application Support HOST root,
not a shortened test override. Qualify generic creation, shared attach, detach,
reconnect and daemon survival through ADR 0087's overflow socket location. Record
the actual socket path byte length, exact generation and original durable roots.
Confirm a valid older endpoint still works, a foreign `/s` cannot become native
generation evidence, and updated helpers reject replaced/nonempty socket
directories without removing unrelated entries. After exact owned shutdown,
confirm only that socket and its empty child directory are removed. Source
fixtures and the successful short-root control do not qualify this default-path
case or older-binary native correlation.

## ADR 0084 client-local recipe foundation (HOST-01/HOST-02)

Issue [#681](https://github.com/fes/fesTerm/issues/681) has automated public
recipe serialization/validation, duplicate identity policy, metadata-only
desktop save/failure and mobile persistence/quarantine coverage. A vault
adapter that panics on access verifies that mobile recipe commands do not
touch credentials. Explicit browser request tests cover cancellation, account
switches, supersession and obsolete browser instances. These are logic/state
tests, not native UI or real-service evidence.

Typed expired/account-changed HOST discovery or resolution failures offer an inline
**Sign in again** action through the existing account reauthentication command.
CPU regressions cover the original account and credential witness, current
request/generation/tab, replacement/removal/switch refusal and cancellation.
Opening the normal host browser with a saved account now starts one directory
read automatically; successful sign-in resumes it only for the open foreground
browser. Errors wait for explicit Refresh, while local profile editing/saving
remains offline and painting never launches a browser or inventories every host.
Manual/native validation remains required: expire an owned test account, use the
inline action, complete normal GitHub consent and observe automatic host listing;
verify one retained account and unchanged profiles. A switched account, replaced
credential, changed editor or closed tab must not retarget a pending action.

Recovery regressions load mixed valid/invalid/duplicate/overflow recipes,
check skipped-entry reporting/quarantine and retain valid entries after an
unrelated save. Adapter and desktop-command tests preserve typed failures and
distinguish export from saving. The desktop regression includes `dev_tunnel`
in its name so the existing experimental CI selector runs its no-tunnel/browser
assertions with the feature enabled; this does not replace native network evidence.

The experimental desktop **Profiles → Host/session recipes** panel has
deterministic interaction coverage for network-free navigation, typed editing,
import preview/inspection before save, content-free validation errors, fresh
versus exact-target copies, export and confirmed deletion (initial Cancel focus,
Escape cancellation and changed-record refusal). All five GUI regressions use
the existing experimental CI `dev_tunnel` selector. Identified request
tests retain failed drafts and refuse stale results; the actual application
save regression covers the identified handler with unavailable credential storage
and no tunnel/browser start. No new snapshots or native screenshots are claimed.
Signed Windows/macOS/Linux checks remain **manual/native and usability**:
keyboard/focus traversal and screen-reader labels at narrow sizes, clipboard
export, explicit error recovery and network/service/vault instrumentation while
opening, editing, saving, copying, importing and deleting. Confirm legacy account
selection, generation pins and manual-migration UI remain unchanged. Metadata editing/import must not itself enable execution or trust. The distinct
protected foreground execution path is described in the current HOST procedure
below; it does not change offline metadata-command behavior.

Before future stage 6 execution is exposed, qualify explicit first-execution
review/reconfirmation of imported shell/argv/cwd, lifetime and resume/create
behavior against verified host/account/principal identity. Import, save or a
portable approval field must not authorize execution; cancelling review must
not execute. These UI/executor checks remain deferred under #681.

Additional config/mobile regressions preserve legacy account, hosting/consent
references and exact-generation destination metadata across recipe commands.
They do not access protected grant storage or operate a live legacy shell.
The future migration qualification must separately verify preserved protected
state/account binding, a default-No stop confirmation for the exact generation,
Cancel/stale-generation refusal and manual deferral. Setup/sharing approval
must not authorize restart. This remains deferred under #681/ADR 0084 section
11; no dialog or live migration acceptance is claimed here.

The new live host card/launcher, verified-principal/trust binding, authorized
inventory, resume-or-create/always-new execution and temporary leases remain
**deferred behind the reviewed host endpoint and UI wiring**, not passed.
Extend DT-05/DT-07/DT-08, CP-11 and MOB-03/MOB-06 once those prerequisites
land: capture network-free opening/render/save on signed Windows/macOS/Linux
and native iOS/Android, explicit find/single-host refresh, sign-in/trust errors,
authoritative absence versus denial/offline, reboot/recreation notices,
shell-preserving profile deletion and physical-device disconnect/lease cases.
Existing signed installation, lifecycle, keyboard/accessibility, usability
and real-service checks remain required and unchanged. No cloud resources,
native credentials, installed service or UI snapshots were changed by this
foundation.

Desktop New session choices use Local Shell, SSH, Dev Tunnel, Serial, SFTP,
Dev Tunnels Files, then Markdown. Dev Tunnels entries use their plain names in
Launcher, profile editing, tabs and Inspector. The existing launcher layout test
checks that order at wide and wrapped widths. Mobile New profile already uses
SSH, Dev Tunnel, SFTP, then Files (Dev Tunnel Files); this change does not alter
its session list. Native capture/accessibility review keeps its existing scope.

## Experimental direct Dev Tunnels bridge (DT-01 through DT-08)

DT-02's fresh Copilot visual comparison is active across the existing 24-case
Desktop/iOS/Android lab matrix, with mobile terminal interaction also covered
by MOB-06. Each case needs a fresh local reference and actual Dev Tunnels run at
matched terminal grid size, recorded logical/physical pixel geometry and scale,
pinned CLI version/initial state/cwd/theme/font, selected terminal/locale
environment and actual bounded query replies without duplicates. Preserve screenshots on both
server and client. The [lab procedure](dev-tunnel-workflow-lab.md#fresh-copilot-visual-parity-in-every-case)
separates CPU resize ordering regressions from native PTY and visual acceptance.
The owner requires only the initial Copilot screen, including the unauthenticated
welcome/sign-in screen; neither controlled account has Copilot enabled. Copilot
sign-in, plan activation and model requests are outside this check. Dev Tunnels
authentication and actual terminal capability observations remain required.
Comparisons without an attributed native record remain unqualified; existing
shell I/O or recovered screens do not establish a fresh Copilot result. Mobile must flush its pending
viewport before input or explicitly report input not sent and disconnect on
persistent resize refusal, preserving the existing no-replay policy.

For DT-05 controlled SDK checks, package-smoke can retain a Linux ARM64
release test executable without running it. Compilation, artifact collection
and source/hash provenance do not qualify account readiness or host policy.
Before native use, verify the exact artifact and use the existing private
fixture, explicit consent and bounded campaign runner. A static blocked marker
reports only its source callsite, never error details or credentials.
Shell roundtrip proof uses the existing terminal parser and requires the exact
random marker on a completed, unwrapped screen row. ConPTY cursor redraws need
not contain a standalone raw marker line. Echoed input, partial rows and
prefixed/suffixed markers cannot satisfy the proof; output remains bounded.

Within DT-02 / DT-05, Windows HOST runtime provenance requires a fresh approved
daemon from a signed bundle carrying the complete architecture-matched pinned
ConPTY pair, with actual loaded-module evidence rather than staged files alone.
The [0.17.14 native runtime qualification](../validation/dev-tunnels/windows-conpty-0.17.14.json)
records ten single replies, matching six environment fields and root-reviewed
normal Copilot initial screens at 74×19 and 79×20 against the server-local
reference. This qualifies the runtime packaging fix, not the full item-8 policy/
SDK matrix or physical-pixel identity. Old inbox-backed daemons remain unchanged;
the prior missing-reply evidence is retained separately.

The [Linux-client/Windows-server native record](../validation/dev-tunnels/linux-client-windows-native.json)
retains the accepted pinned creation-OFF 0.17.14 and creation-ON 0.17.15
cohorts. The latter includes
SDK creation/idempotency, normal saved AttachOnly reconnect before and after
real Copilot/resize, and fresh 74×19 / 79×20 query, environment and semantic
visual pairs. These are separately pinned composed cohorts; combined-release
qualification remains pending. The original DSR cursor fixture mismatch and
changed CLS control are retained, as are the open #800 recovery and #795 credential-persistence limits.
The #803 reporting correction is merged as #805; its original precise read
boundary remains unproved. No final-release status is inferred. The matrix now
has all twenty-four pinned functional cases accepted (desktop 12/12, Android6/6,
iOS6/6), with no partial or unstarted cases after the separately attributed
Android and iOS records below. Historical
Android 11-point text variance remains open. The earlier iOS ON tall-navigation
description was corrected by reviewing its exact originals; these counts do not establish identical overall TUI output. The [Mac-client/Windows-server creation-ON record](../validation/dev-tunnels/mac-client-windows-native.json)
adds one named persistent shell, a saved generation-pinned AttachOnly shortcut,
normal reconnect and two fresh74×20/70×19 Copilot/query/environment pairs.
It composes MacGUI19, Windows localGUI19 and signed WindowsHOST/daemon15; all
original actors remain plus the intended new three. The second Mac grid is an
actual PTY resize on a fresh attachment to the same generation. Unsuccessful
edge-drag commands are retained and do not qualify Mac edge-drag resizing.

The [Mac-client/Windows-server creation-OFF record](../validation/dev-tunnels/mac-client-windows-native-off.json)
completes the desktop cases: normal account discovery, disabled generic/stopped
creation, private-profile exclusion, retained and saved same-generation I/O,
and fresh 74×20 / 70×19 Copilot/query comparisons. Signed GUI/HOST21, retained
native15 daemon, historical local19 references and supporting SDK777 are
separately attributed. The first SDK account-confirmation failure remains
recorded; a distinct authorized run after ordinary GUI account readiness passed.
Only two existing-session resume records were added; no actors were created.
Public screenshots are lossless app-window crops with pixel provenance. This
adds no HOME/PATH, termination, Files, mobile or combined-release qualification.

The [Linux-client/Mac-server creation-OFF record](../validation/dev-tunnels/linux-client-mac-native.json)
adds normal exact-locator selection, Running/Not-started shared-profile inventory,
disabled Start, private-profile exclusion, same-generation I/O/reconnection and
fresh 74×20 / 70×19 Copilot/query pairs. The current controlled SDK requires exact
typed generic Ensure and stopped-profile EnsureProfile Denied; its private-target
assertion accepts Denied or Stale, not exclusively Denied. Normal host-side UI
publication/unsharing allocated the actual fixture identities without starting
shells. The successful SDK added only two same-generation resume records; all
original actors, sessions and records survived and owned processes drained.
The old SDK's rejected snapshot is retained separately: its decoder differs from
the working current GUI/SDK, but the rejected field was not captured. Visual,
selector, local-reference and SDK sources are explicitly composed; no combined
current-release, creation-ON or mobile completion is implied.

The [Mac-client/Linux-server creation-ON record](../validation/dev-tunnels/mac-client-linux-native.json)
adds one named persistent shell, a generation-pinned saved shortcut, normal
detach/reconnect and fresh 74×20 / 70×19 Copilot/query pairs. The signed Mac GUI
uses current-source test packages; the server and local-reference GUI are
separately pinned. A fresh current SDK service check targets the same Linux
HOST19/epoch39: private exclusion/refusal, existing shared resume, one additional
generic create/resume and round trips pass. That same-OS SDK route is supporting
service evidence, not another matrix row. All original sixteen Linux actors
survive plus the intended GUI and SDK pairs; final twenty actors remain after
owned GUI/CLI/SDK processes drain. The first comparison's failed cleanup check
and mistakenly routed restore text are retained; the unauthenticated CLI refused
that text locally, and subsequent normal exit/restoration passed. Initial visual
captures precede the mistake; the second comparison uses corrected fail-closed
sequencing. No creation-OFF, mobile or combined-release completion is implied.

The [Mac-client/Linux creation-OFF record](../validation/dev-tunnels/mac-client-linux-native-off.json)
qualifies normal selection/OFF affordances, exact generic and stopped-profile
denial, same-generation saved reconnect and fresh74×20/70×19 comparisons.
This is the eighth pinned functional case, with mixed cohorts and original
local-reference attribution retained. The preceding first Enable observation
warning remains separate from functional-case acceptance.


The [Linux-client/Mac creation-ON record](../validation/dev-tunnels/linux-client-mac-native-on.json)
is the ninth pinned case: normal exact-host discovery, one named persistent
shell and local AttachOnly save, same-generation A/B/C reconnect, and one stopped
shared-profile Start & Connect pass. Both 74×20 and 70×19 raw reports match the
local reference except case/time; normal Copilot initial screens match layout
and responsive wrapping. The first comparison retained a default LANG mismatch:
the local launcher injects it. Changed-precondition runs explicitly set matching
LANG and LC_ALL on both test children; no result normalization or permanent
shell/environment change is made. Default native locale parity remains unqualified.
A current SDK777 check against Mac13 proves actual private-profile Denied-or-Stale,
shared/generic idempotence, I/O and survival. All old actors and records survive
plus six intended Mac actors; normal GUI/SDK cleanup passes. Mixed GUI78/HOST566/
SDK777/local-reference cohorts and native DPI limits are explicit. Neither mobile,
Mac owner-first-result nor combined-release acceptance follows from this row.

The [Windows-client/Mac creation-ON record](../validation/dev-tunnels/windows-client-mac-native-on.json)
and [creation-OFF record](../validation/dev-tunnels/windows-client-mac-native-off.json)
are the tenth and eleventh pinned functional cases. Signed Windows GUI20/sourcec0f
with seven retained client support files reaches genuine Mac HOST20/sourcec0f.
ON adds one named persistent session, saved AttachOnly A/B/C reconnect, a fresh
stopped shared-profile Start and separately attributed SDK create/resume proof.
OFF shows creation disabled, stopped shared Start unavailable and private
exclusion; retained-session I/O/detach/saved reconnect and both74×20/70×19 raw
query/environment/Copilot pairs pass. Its SDK proves exact stopped/generic
Denied, private Denied-or-Stale and two same-generation shared resume receipts;
all old16 operations survive, with no new session/generation/durable actor.

The OFF phaseA native functional result and normal drain passed, while the first
Mac carried disk-threshold guard failed after a whole-volume decline whose cause
remains unproved. State-only preservation is not a full guard pass. Later phases
used the explicitly reviewed original8GiB operational reserve and prospective
Windows admission policy; all continuing floors, intentional-data/output caps,
actor/catalog guards and lease cutoffs remained enforced. No cleanup or
retroactive first-guard PASS is claimed. Original screenshots/raw files remain
unchanged; earlier Mac local R22 images are referenced rather than republished.
The later Mac first Disable15→16, initial unpublished-online-bundle Enable
refusal, explicit authenticated manual Enable17 and postcycle existing I/O are
separate component evidence. Temporary Windows Manual TermService use was
explicitly authorized and exactly restored to Stopped/Manual/PID0 with RDPdeny1;
default-Stopped remote admission remains unqualified. No combined-current-release
or mobile matrix acceptance follows. The remaining desktop case is macOS→Windows
OFF, blocked on stopped Windows HOST20 verification after Disable39 and a separate
reviewed Enable-OFF; all27 actors are preserved, no update/start success claimed.

The [iOS-client/Windows 44×34 record](../validation/dev-tunnels/ios-client-windows-44x34/record.json)
qualifies one scoped DT-02 capability/environment and fresh normal Copilot pair
with original screenshots and raw reports. All ten query families each received
one reply; every field except role label and elapsed time matched. Both normal
prompts have matching layout/wrapping at the measured grid. Native font/DPI
differences, mixed source versions, forced remote CLI cleanup and the remaining
Large-text test preference are explicit. All 21 server actors and protected
records survived. This does not close the full iOS workflow case, in-place
Copilot resize, touchscreen input, accessibility or combined-release gates.

DT-05 also requires long-lived ordinary readiness renewal in the same protected
run without disconnecting a healthy relay. Verify unchanged creation policy,
binding and durable generations; replacement must refuse changed/revoked scope,
cancelled work and failed native credential persistence. No keychain prompts or
interactive fallback are permitted. Retain the original error before Refresh;
an expired prepared observer may refuse admission briefly until replacement.
The Windows HOST 0.17.30 run in [#795](https://github.com/fes/fesTerm/issues/795)
recorded a terminal renewal error without a specific cause. A later source
regression verifies that an actual held private lease records a protected
preflight failure and that renewal remains terminal. The bounded history keeps
the generic renewal event and adds a fixed failure stage. #795 already records
a separately attributed successful Windows 0.17.15 renewal. The new stage
diagnostics and current combined-build qualification remain pending.

DT-02 / RSD-02 also retain native recovery checks with a wide character at a
screen or configured right margin, including wrap retained in an inactive
alternate buffer. The core regression tests automate acceptance of these valid
states and rejection of forged interior pending wrap. Actual local/remote
reattachment with newly built daemons remains native validation; source tests
do not qualify old running helpers or establish the cause of #800. Preserve
that original failing session rather than replacing it to claim recovery.

The opt-in [Windows console collector](native-terminal-capability-probe.md#windows-console-collector)
adds bounded application-visible query observations, selected environment and
actual grid capture. Parser/dispatch tests and cross-compilation are automated;
actual Windows reply-record encoding, deadline cancellation, exact console-mode
restoration/private output and paired local/remote Copilot captures remain native
gates. Conhost-mediated replies must not be described as direct client answers.

DT-02 also checks the first attached viewport without requiring a second window
resize: the actual PTY grid must match the client before the fresh program starts.
Portable bound framed-stream regressions now hold HOST activation after snapshot
adoption, retain only the latest Starting resize, and require it on the wire before
Running permits fresh input. Early input remains refused without replay; cancelled,
failed and stopped attachments discard the size, and exhausted activation budgets
fail closed. These automated results do not qualify the native fix: the recorded
Mac-to-retained-Linux attachment initially showed 119×16 over an 80×24 PTY, while
a subsequent ordinary zoom produced a matching 128×18 grid. Repeat that initial
attachment and paired visual check with the candidate on supported clients.

DT-08 also requires signed native qualification of ADR 0085: start with legacy
inherited product/runtime permissions and an attached session; verify no ACL or
registry repair, no automatic termination, retained unrelated/script-hosted
sessions, durable deferral across app restart/Retry, explicit manual completion,
existing-only restoration and ordinary local use when a
portable profile lacks its host-local grant. Verify local `festerm-open` still
addresses frontend IPC from the hosted shell. Check the exposure box before
Save and verify immediate GitHub account selection, browser Cancel, compatible
current-account reuse, refusal to switch with known desktop/default-script
bindings, warning about undiscoverable custom-state script hosts, recovery account
conflicts, unknown inventory, receipt expiry and changed-editor refusal. Re-save a
Prepared grant after interrupted commit; an unreferenced Prepared grant is
available for explicit protected cleanup, not automatic deletion. These remain
native/real-service/usability checks; the isolated ACL, restart, inventory,
account and UI regressions do not qualify live servicing or browser delivery.
With a local or remote client attached, verify an ordinary hosted open does not
disconnect it. Check the separate profile-editor and Running Sessions takeover
confirmations default to Cancel and target the displayed generation, and that
later hosted reconnects do not silently take over again. Verify selected
generations on older daemons are refused without disconnecting a client and
remain accessible or endable with their compatible fesTerm version.

HOST-06's [authenticated helper foundation](host-release-artifacts.md) has
synthetic-key rejection/allowlist tests and Python manifest/recovery fixtures.
Cross-language tests verify both archive families on all six targets through
actual Python producers; legacy installer fixtures consume the unchanged
producer allowlist and exercise the real archive admission code. Real Cargo
metadata validates the host notice closure, including the app-owned package;
the Linux normal-CI signer check uses pinned cargo-packager 0.11.8 and a
generated throwaway key, not the protected release identity.
DT-05/DT-08 still require protected real-release signatures, independently
trusted first-verifier delivery and clean-machine verification/rejection on all
six native targets. Schema-2 host CLI inclusion and acquisition-only bounded
HTTP behavior have synthetic fixtures; these are not installed service
switching/rollback, native publisher qualification or legacy-migration evidence.
Legacy Linux installers still lack this new independent publisher verification;
integration remains tracked in [#681](https://github.com/fes/fesTerm/issues/681).

Installer command integrity is automated: shell subprocess regressions exercise
matching, modified and empty responses, download failures, argument quoting and
Unix temporary-file cleanup. PowerShell additionally rejects newline-rewritten
bytes. These use local download fixtures and never provision a tunnel; real
release downloads and clean-machine setup remain native DT-01/#432 evidence.
The expected SHA-256 is derived from the app's embedded installer, not fetched
with the download.

The standard Dev Tunnel cards, shared code/action buttons and distinct tunnel
mark have structural/geometry regressions. The Name/Tunnel profile editor also
has deterministic structural coverage for its cleanup: the **Back** control,
the single action row ordered **Save**, **Save and Connect**, **Cancel** with
**Advanced** above it, removal of the duplicate bottom row and both transient
"Connect once" affordances, Back/Cancel returning to the list without
saving/connecting, **Save** emitting `SaveDevTunnelProfile` and closing to the
list only on a reported persistence success while retaining the exact draft and
an actionable error on failure, **Save and Connect** preserving the
save/authenticate/connect command, the legacy Advanced **Store token** state,
and header/control bounds at narrow width. Themed fixture-only render artifacts
(default and narrow) accompany this as visual-alignment aids. These do not
promote native theming/scale/accessibility acceptance; native dark/light and
1x/2x visual comparison, including selected/disabled rows, keyboard focus and
accessibility, plus live sign-in/persistence, remain manual DT-01/07 evidence,
not an accepted result of those tests.

Windows managed-host qualification must exercise servicing-owned system
ancestors and refuse foreign directory-delete, child-delete and ACL/owner
mutation permissions without repairing existing ACLs. The exact
TrustedInstaller SID is admitted only for ancestors; final private objects stay
current-user-only. Hosted policy/fixture tests are not clean-machine installer,
native-service or credential-lifecycle acceptance under #432.

Rooted host filesystem support (ADR 0067) has deterministic wire-level transfer
and legacy-discovery coverage plus native isolated filesystem tests. DT-05 must
still qualify signed-host enable/read-only/write/disable changes on an existing
host, in-flight stream closure, unchanged tunnel/key/shell identity, directory
pagination, large/empty transfers, disk-full/disconnect/crash cleanup, concurrent
publication conflicts and symlink/reparse refusal on Windows/Linux/macOS.
Force-killed staging/recovery files require deliberate operator handling; no
crash-resumption claim is made. DT-07 desktop/physical-iOS browsing, recursive
transfer, cancellation and overwrite-confirmation evidence is deferred behind
the separate client implementation. No live installation was changed by these
isolated tests.

Explicit managed dead-session repair (ADR 0071) has deterministic consent,
policy-preservation, live-target refusal and journaled single-generation
reconciliation coverage. DT-05 still requires signed-host Windows/Linux/macOS
repair of an uninstrumented dead daemon, unchanged tunnel/key/grants, interrupted
launch refusal, refreshed connection JSON and explicit client reconnection.
Development-host repair is native operational evidence only, not a promotion
of signed-release, cross-platform or physical-iOS acceptance.
The 2026-11-05 Windows development-host exercise restored a fresh daemon with
the official signed 0.15.0 hosting bundle and preserved the tunnel, account,
host fingerprint, grants and disabled automatic-restart policy. The repair
launcher ran through a temporary user task outside the test tool's
non-breakaway job; daemon and relay liveness were checked after that task
completed. Refreshed-profile reconnection from a physical client remains open.

Read-only observation (ADR 0070/#584) is independent of the transfer grant.
Automated coverage targets strict negotiation, bounded root/page/read/watch
admission, same-handle identity/revision checks and explicit change/rescan/ended
results, plus managed consent preservation/revocation and daemon generation
correlation without terminal admission. These are not signed-host or external
controller acceptance. DT-05 must qualify enabling/replacing/revoking roots on
an existing signed host while preserving its tunnel/key/shell, real filesystem
watch coverage/loss and link/reparse refusal on each desktop OS. DT-07 must
qualify scoped-token expiry while a relay remains connected, disconnect/restart
retirement and an actual controller tailing a growing/replaced/truncated log.
The daemon marker requires a newly created shell generation; upgrading a host
does not inject it into old shells or match existing Copilot folders.
Desktop exact-caller/tab/root native approval, late-completion fencing, lock,
revocation and JavaScript-disabled MCP operation belong to the stacked AUTO
integration gates. Physical-iOS observation UI/usability remains deferred
behind a separately implemented mobile client; this adds no mobile UI or
implicit SSH/SFTP fallback. No live host was enabled or restarted by this work.
Windows isolated native identity/watch tests passed; Linux/macOS remain
unqualified locally. macOS currently advertises polling-only stat/list/read
with native watch unavailable, pending a safe retained-directory watch adapter.
Root IDs are service-incarnation scoped, while provider/grant authority and
revisions/cursors/subscriptions retire on reconnect even when a root ID repeats.

Windows task-file encoding has a deterministic Unicode regression and an
opt-in Scheduler validation-only check in the optional Windows runner.
A controlled native import rejected the old UTF-8 declaration, silently
corrupted Unicode when the declaration was omitted, and preserved it with
the corrected UTF-16LE/BOM file. Only uniquely named disabled probe tasks were
registered, never run, and all were deleted. Complete installer/service
recovery remains unqualified. Also exercise setup from a constrained terminal
job: a daemon breakaway warning is a separate lifetime limitation, not fixed
by successful task registration; do not claim shell survival without testing it.

Windows host setup now uses the daemon's shared PowerShell-preferring shell
discovery instead of a separate CMD override. Deterministic coverage verifies
PowerShell discovery, fallback, and default-shell working-directory parsing.
The opt-in `native_windows_default_shell_stays_interactive_in_the_requested_directory`
test runs through the optional Windows runner and verifies actual interactive
output and the requested working directory in an isolated registry. The local
native regression passed with installed PowerShell 7. Isolated 0.14.0
helper probes reproduced immediate clean shell/daemon exit with
`System32/cmd.exe`, while `System32\cmd.exe` stayed interactive under the same
constrained job. These local probes create no cloud tunnels or tasks and do not
qualify survival after a containing job closes; full native setup remains
DT-01/#432 evidence.

Windows PTY regressions also cover ordinary drive cwd spelling without changing
canonical profiles, preservation of verbatim-only names, and a controlled
ConPTY child reporting its actual cwd. This does not measure mapped-drive
latency: signed-package performance on the reported `Q:\src` environment
remains native qualification under [#733](https://github.com/fes/fesTerm/issues/733).

The required Windows `native_windows_wmi_starter_survives_calling_job_with_same_generation_io`
fixture additionally exercises the persistence daemon with actual `cmd.exe`, a
space- and Unicode-bearing canonical cwd, and `%CD%` expansion after caller-Job
exit. The expected directory is not typed into the command; canonical registry
cwd, spawn fingerprint and generation remain pinned. This regression covers the
daemon spawn route that bypassed local-PTY cwd spelling; it does not qualify a
new signed helper or alter existing running shells. Native qualification must
use a fresh explicitly created session from the updated authenticated helper.

Starter readiness also requires the exact requested name, PID, generation,
current protocol/schema and canonical generation endpoint with its held
lifetime lease. A retained registry row after failed cleanup is not readiness,
even while its PID remains alive. Deterministic tests cover that tombstone,
identity drift, lease release and refusal of a legacy named endpoint for a new
start; existing legacy discovery remains unchanged. Native signed-helper
startup and failure-cleanup qualification remain required. This predicate does
not repair an existing failed profile or establish its failure cause.

The [0.17.13 native cwd qualification](../validation/dev-tunnels/windows-cwd-0.17.13.json)
records the genuine stopped HOST update and one fresh signed-daemon `cmd.exe`
session on Windows ARM64, with an unchanged selected cwd, no manual `cd` or UNC
warning, and fresh I/O. This qualifies the `HOST-02`/`HOST-03` fix; final cleanup,
lifetime and full `DT-02` OFF/ON/Copilot qualification remain separate.

Windows background hosting has deterministic task-action/legacy-upgrade
coverage and native, task-free console probes:
`windows_worker_is_windowless_and_preserves_owned_setup_arguments_and_exit_status`
checks the actual GUI-subsystem launcher and a console child with
`GetConsoleWindow() == 0`, exact Unicode/space-bearing arguments and exit status;
`background_commands_do_not_allocate_a_console` checks the same property for
noninteractive children. Both passed locally. The ordinary setup executable's
asInvoker/help regression still verifies interactive output. Bundle checks
require the new Windows-only helper, and release signing/installer verification
include it. A live signed upgrade under DT-05 must still prove that the window
disappears while the tunnel, host fingerprint and exact daemon generation stay
unchanged; no existing live installation was upgraded by these local tests.
This does not qualify daemon survival after the originating job closes.

Required Windows x64 CI at `9d521174` (run `42793362331`, job `129752154452`)
failed the setup console probe and the read-only native argv/CIM creation-time
fixtures. The console probe now self-executes a repository-owned child and calls
the same native `GetConsoleWindow`, without starting PowerShell/C# merely to
query console absence. The other fixtures retain native argv decoding, exact
ownership and microsecond-precision assertions; bounded test-only capture now
distinguishes timeout, exit failure and output overflow and preserves escaped
stdout/stderr. Their original opaque errors do not establish which phase failed.
The combined session/Windows-fixture source passed the portable bounded-evidence
case once on macOS, with zero failures or ignored tests, plus affected strict
Clippy; that verifies capture behavior, not Windows console/ownership outcomes.
Fresh execution of all three exact selectors in
[the progress record](milestone-progress.md#retaining-evidence-for-legacy-windows-setup-ci-failures)
remains required; source checks, macOS runs or a Windows ARM64 diagnostic do not
establish corrected required-Windows-x64 CI or live-service acceptance.

Opt-in daemon replacement (ADR 0066) adds deterministic journal, persistent
crash-budget, exact-generation reconciliation, watchdog-lease and honest iOS
refusal coverage. DT-05 still requires signed-host tests for abrupt daemon
termination with a healthy relay, initial Windows job containment, intentional
shell exit (including nonzero), operator kill, supervisor interruption,
crash-loop refusal and policy revocation on Windows/Linux/macOS. DT-07 retains
physical iOS confirmation that automatic recovery refuses a replacement
generation and explicit reconnect opens a fresh shell without replay. Legacy
uninstrumented generations must refuse automatic replacement. These are native
qualification checks, not evidence that the disappeared shell was recovered.

Isolated Windows native probes also passed for PowerShell 7 startup with the
requested generation and a retained readiness journal, and for ordinary shell
exit with a retained exit-code marker that refuses replacement. Windows native
fixtures use user temporary storage so journal validation retains the same
trusted-parent policy as production, rather than weakening it for a workspace
drive. These task-free probes do not qualify signed service supervision.

Publication and broader qualification remain gated on clarification of
standalone fesTerm usage rights, as recorded in ADR 0053. The owner subsequently
authorized the bounded service-application tests and integration below; the current service terms
and Microsoft's clarification of Visual Studio-family use are not resolved
by the SDK's MIT license or by successful scoped-token tests.

A subsequent isolated comparison used the same fresh fesTerm-owned OAuth-app credential:
GitHub account verification succeeded before and after, but both ordinary
`github <token>` and `github client_id=<fesTerm-public-id> <token>`
authorization received HTTP 401 with `invalid_token` on user limits and the
selected tunnel. This rules out the missing client ID as a sufficient fix,
not every possible application/token-eligibility issue. Credentials were held
only in memory and discarded; no reusable credential has been created.

The owner then authorized a separate fresh, memory-only diagnostic using the
SDK-published Dev Tunnels GitHub App `Iv1.e7b89e013f801f03`, with no OAuth-app
permission scopes. GitHub account verification passed before and after;
account limits and existing tunnel metadata each returned HTTP 200 with both
ordinary and client-ID-qualified authorization. This establishes an accepted
service-application credential path, not production fesTerm integration.
No connect token was requested, no response body or credential was persisted,
and the probe exited successfully. A refresh credential was available, but
refresh was not exercised. Three unit tests, strict Clippy and build passed.
[Status/correlation evidence](https://github.com/fes/fesTerm/issues/429#issuecomment-6527525291)
alone does not qualify product consent, native vault persistence,
connect-token/host discovery, expiry/revocation, two-account behavior or
standalone usage rights.

The subsequent integrated macOS desktop test on 2026-10-30 passed native
service-application sign-in, one-click clipboard/browser delivery, account/host
approval and scoped connect-token/pinned-host discovery against a dedicated
private Debian 13 ARM64 Pi bridge. The owner confirmed actual GUI input/output;
the screenshot records `hostname` returning `fes-rp5`. After closing the
isolated app, a task-private checker acquired that saved profile's identity
lease, loaded V2 credentials from the native store, verified the account,
performed real secretless refresh, saved/reloaded the renewed pair, reverified
the account and minted a fresh scoped connect token with the saved host binding
unchanged. No credential values were logged or exported. The owner confirmed
the restarted GUI reconnected using the saved profile without another GitHub
sign-in, then closed the test window. The installed app, canonical checkout
and original Pi service/tunnel remained unchanged. This narrows DT-01/03/07,
not actual expiry/revocation, two-account or broad platform/usability gates.

For DT-07, activate the displayed device-code button by pointer and keyboard,
paste into the GitHub device page, and verify exact code delivery with no
automatic account approval. The standard **Copy code and open GitHub** button
must produce exactly one clipboard copy and one fixed device-page browser open
on activation, never on display. The tooltip and button must remain
usable in narrow windows and with a screen reader. Headless normal/narrow
regressions prove explicit clipboard output and unchanged waiting state, not
native clipboard delivery, keyboard traversal or accessibility usability.

On 2026-10-30 an isolated macOS PR-427 build connected to an explicitly owned
private Debian 13 ARM64 Pi bridge. A pinned encrypted probe executed shell
input/output; after fixing the full app's dual-provider Rustls startup panic,
the owner confirmed actual GUI terminal input/output. The installed app and
original port-1313 service stayed unchanged. This is partial DT-01/02 scoped-token
evidence, not native OAuth, clean-machine installer or broad platform acceptance.
The native flow passed GitHub `/user` verification but management lookup logged
`stage=tunnel-lookup-http`, `http_status=401`; root cause is not established.
Standalone helper release bundles/installers were published in v0.13.0;
broader native acceptance remains open. Before the next release, qualify native
signing/notarization and clean-machine GitHub
login/runtime/credential storage, foreground Ctrl+C/shell retention and
existing-service preservation on all six platform/architecture combinations.
Mock archive/process tests do not establish these native gates.

The owner subsequently approved idempotent reruns, public-JSON profile import
and a dedicated per-user auto-start service. Qualify Linux systemd user,
macOS LaunchAgent and Windows least-privileged logon-task creation/collision/
restart/logoff behavior with unrelated sentinel services left unchanged.
Repeat setup while the exact shell is occupied: the existing healthy service,
host key, tunnel and profile JSON must stay unchanged, with no second login
or takeover. Stopped service recovery may resume only its recorded live
generation; missing/replaced daemons, changed CLI account, corrupt/permissive
identity and uncertain partial cloud provisioning must refuse without creating
replacement resources. Verify key files/DACLs, missing-key refusal, clipboard
paste preview/fingerprint, explicit new-profile save, restart persistence and
separate authentication. Reboot does not preserve the old daemon shell;
auto-start must not silently create another. Protected signing, actual native
credential storage, clean-machine setup and physical import usability remain
native acceptance gates.

The released v0.13.0 Linux ARM64 fixture on 2026-11-01 reached a retained
`configured` journal but refused group-writable systemd-user directory
ancestors. After explicit operator approval, only group-write on the three
registration directories was removed; setup resumed the same tunnel and daemon
generation, with the dedicated service enabled/running and the original service
unchanged. Lingering was already enabled; no reboot was performed or qualified.
Linux/macOS preflight and refusal diagnostics now have owned-directory coverage;
a native Linux managed subprocess passed unsafe-directory, unwritable-directory
and unavailable-manager refusal before CLI/auth/provisioning. Manager preflight
also checks macOS's GUI launchd domain and Windows Scheduler connection without
registering a probe task.
Before release, test genuine standard/non-elevated admin Windows accounts,
macOS GUI-login/LaunchAgent permissions and Linux user-systemd/Secret Service
prerequisites, including unavailable/denied service managers. Default setup must
never request elevation. Only explicit Linux dependency installation may invoke
sudo for package-manager commands; test denied/missing sudo without proceeding
to authentication. Native prerequisite installation remains distinct from the
unelevated tunnel setup and from mock installer tests.

On 2026-11-01/02, isolated Parallels Linux/Windows ARM64 clones used the existing
ordinary lab accounts, not Parallels' default SYSTEM execution. Linux bridge
and Unix-security package tests, strict Clippy, manager preflight and installer/
bundle fixtures passed; published v0.13.0 helper entry points and the pinned
official ARM64 CLI also ran without installing runtime packages or signing in.
An extracted Linux checkout initially inherited group-write and correctly
failed private-storage fixtures; only the disposable checkout directories were
tightened before the committed-source rerun passed, without weakening policy.
Windows-native parser/protected-DACL/download-refusal fixtures passed; two
bundle symlink subcases explicitly skipped because the standard user lacks
symbolic-link creation privilege. Real current-SID `InteractiveToken`/
`LeastPrivilege` task registration and exact cleanup passed without a task run
or saved password. Saved harness files were initially blocked by Restricted
policy; the owner explicitly approved RemoteSigned for only the disposable
test user, with no machine-policy or original-VM change.

The published Windows setup helper exposed another release blocker:
`festerm-tunnel-setup.exe` had no execution-level manifest and could not launch
from the standard-user SSH context (interactive-window-station error), while
a byte-identical renamed diagnostic copy ran `--help`. Signed sessiond/bridge
entry points did run. The source now embeds explicit `asInvoker`, failing the
build if embedding fails. The committed-source original-name launch regression,
complete bridge package tests, targeted private-storage/DACL regressions,
read-only Scheduler preflight and strict Clippy passed as a genuine
medium-integrity user outside Administrators. The pinned, signed official x64
CLI also ran under Windows ARM64 emulation. The diagnostic rename is not an
installation workaround, and no corrected signed release has been produced.

The expanded Windows-security library run separately recorded 37 passes and
four failures because the standard user lacks `SeSecurityPrivilege`; those
unchanged security-metadata tests were not weakened, silently skipped or run
elevated. That initial run did not qualify the complete library suite under
that account, even though the applicable private-storage/DACL tests passed.
The follow-up separates those privilege-required assertions from ordinary-user
creation/publication and adds a child-process regression that removes the audit
privilege and checks explicit refusal without file/DACL mutation or residual
thread impersonation. The four privileged tests are required separately by
Windows CI; a missing privilege fails that lane rather than silently skipping.
On the isolated Windows ARM64 clone, the complete default security suite passed
as the genuine standard user (39 passed, four explicitly privilege-required).
The same built test executable separately passed all four privileged tests in
the clone's SYSTEM context; the privilege-removal child regression also passed
there. Strict native Clippy and PowerShell parsing passed. This used SYSTEM
only for the security-metadata tests, never the installer; no account privilege,
machine execution policy or production behavior changed.
Unix installer/bundle fixtures recorded 36 passes and three explicit
platform/tool skips; Windows recorded three installer and 15 bundle passes,
19 Unix-only skips and the two symlink-privilege skips above. None of these
checks qualifies OAuth, interactive logon, reboot, other CPU architectures or
an unelevated administrator-member account.

An explicitly gated macOS LaunchAgent smoke passed with an isolated dummy
worker, including repeat/start/foreign-definition checks, service-stop child
shutdown and exact owned-resource cleanup. It used no cloud credentials or
real daemon. This narrows the local registration/lifetime uncertainty, not
signing, logon/reboot, clean-machine or end-to-end tunnel acceptance. Remaining
native installer/service/import evidence is tracked in
[#432](https://github.com/fes/fesTerm/issues/432).

These are remaining real-service/native obligations for
[ADR 0053](adr/0053-separate-dev-tunnels-session-bridge.md). The default-included experimental
[implementation](dev-tunnels-experiment.md) has deterministic evidence,
not completed native qualification.
The owner's explicit default-enablement request changes availability only;
the initial failed relay-lifetime attempts remain failed evidence. After the
anonymous outer MAC/`NEWKEYS` fix (`3ae9bdf2`), a private GitHub-provisioned
Windows fixture passed held-host and real Session qualification: recovery
adoption, executed shell input/output, file snapshot SHA-256, bounds/namespace
refusals, changed pins/generations, and explicit detach/reopen preserving the
same shell state. Independent source reviews through that fix found no
high-confidence vulnerabilities. This partial DT-01/02/03/06 evidence does not
qualify physical GUI behavior beyond the separately recorded Pi fixture, actual two-account operation,
bridge restart, expiry/revocation or native usability.
Use dedicated, explicitly authorized test tunnels/sessions; never alter or
terminate unrelated shells. Keep all failed attempts as failed evidence.

| ID | Scenario | Evidence class | Prerequisite / current result |
| --- | --- | --- | --- |
| DT-01 | Use GitHub-first official CLI provisioning for private dedicated tunnels and scoped host/connect tokens. Exercise peer profile/editor/launcher/Inspector routing, separate profiles/accounts and simultaneous sessions, transient/native-store isolation and replacement without live retargeting. Verify host binding, denied/wrong/expired credentials, secret redaction, service policy and cleanup ownership. | Real-service functional + security/policy | Partial: deterministic profile/routing/rotation tests, independent source review, the private GitHub/Windows scoped-token fixture and native macOS/Pi credential-store refresh/reload passed. Expired/revoked credentials, other native stores and actual two-account qualification remain pending. Native Entra/MFA/Conditional Access is separate future scope. |
| DT-02 | Attach a supported exact remote session; exercise PowerShell/cmd on native Windows and shells/TUIs on Linux/macOS, Unicode, keyboard/mouse modes, Ctrl+C, resize and output/backpressure. In every one of the 24 Desktop/iOS/Android campaign cases, compare fresh actual Copilot against the server-local fesTerm shell at the same terminal columns/rows, with recorded pixel geometry, pinned CLI/initial-state/theme/font/scale and actual PTY environment/query replies; retain paired server/client screenshots. | Real-service functional + native visual/usability | Partial: controlled Windows recovery adoption and executed PowerShell input/output passed. Client CPU regressions separately cover first viewport before input, resize backpressure and latest-size replacement; mobile sustained refusal explicitly reports input not sent and disconnects without replay. Fresh native Copilot parity, actual PTY/query observations and broader shell/TUI/physical-input/rendering/accessibility judgments remain open. Follow [the paired comparison procedure](dev-tunnel-workflow-lab.md#fresh-copilot-visual-parity-in-every-case); build/replay/controller tests cannot complete it. |
| DT-03 | Disconnect/restart client and bridge; verify same daemon-owned process and ordered recovery without duplicate replies or stale input; refuse changed identities and unconfirmed takeover. | Controlled lifecycle automation + native functional | Partial: explicit client detach/reopen preserved the Windows shell's state and recovered prior output; changed host pins/generations refused. Manually restarting a stopped Windows host after relay loss restored iOS discovery and attachment with the same tunnel, host fingerprint and daemon generation. Native macOS/Pi reconnect after desktop exit and saved-identity refresh passed without another GitHub sign-in. Automatic bridge recovery on new signed helpers and broader native lifecycle evidence remain open. |
| DT-04 | Exercise only advertised inventory/create/terminate operations; reject stale generations, preserve occupied/replacement sessions and verify Cancel defaults and uncertain-result handling. | Deterministic/headless automation + native usability | Deferred: implemented operation subset and command routing. Missing operations are unsupported, not passed by omission. |
| DT-05 | Rotate/reject/revoke credentials, lose the relay, restart/upgrade the bridge and separately test logoff/reboot/daemon termination boundaries. After a HOST failure, explicitly Refresh local status and inspect historical runtime evidence in Remote access and About: primary serve/outer observations and cleanup outcome remain distinct; unavailable logs do not change status, and history never authorizes retry. | Real-service/platform lifecycle + usability | Partial: deterministic Windows worker tests cover delayed transient retry, clean stop, permanent refusal, cancellation and bounded attempt cleanup. Manual Windows worker restart restored iOS discovery/attachment without changing the existing shell or host identity; automatic recovery after a real relay drop on new signed helpers remains pending. DT-01/03 prerequisites and observed established-stream revocation behavior remain open. Explicit installer `--upgrade`/`-Upgrade` has deterministic journal/definition/installer tests; signed native upgrade on each platform remains pending. No daemon hot-upgrade or reboot-survival claim. |
| DT-06 | From SSH/SFTP and Dev Tunnel sessions, deliberately open detected and OSC 8 remote Windows/POSIX text/Markdown paths, including source-relative file:///localhost, misleading labels, absent capability, foreign authorities, oversized/non-text content and stale/disconnected/changed bindings. Verify independent profiles/accounts and no client-local, OS-handler or shell-command fallback. | Deterministic routing/security + native real-service usability | Partial: shared capability/resolver, bounded bridge read RPC and snapshot identity implemented. Native Windows/Linux/macOS and real two-account qualification remain pending. |
| DT-07 | Using the explicitly selected and consented service GitHub App, exercise Name/Tunnel editor and Launcher, one-click code-copy/browser open, native device flow, actual account confirmation, connect-token mint, labeled-port/pinned-host discovery, changed-host Cancel default, expiry/refresh/revocation, independent accounts and stale/cancelled saves. Verify no CLI dependency, secret leakage or mutation of live sessions. | Deterministic auth/discovery/UI + real-service/native security/usability | Partial: SDK-published service application, terse standard dialog, exact device/refresh contracts, application/account-bound V2 vault encoding, legacy/cross-app refusal and stale/cancelled publication have automated coverage. Native macOS/Pi sign-in, one-click clipboard/browser delivery, approved pinned attachment and actual shell input/output passed. A private checker passed real secretless refresh, native-store save/reload, account reverification and fresh scoped-token discovery with unchanged host binding; the owner confirmed saved-profile reconnect after desktop restart without another sign-in. Remaining [#429](https://github.com/fes/fesTerm/issues/429) gates include actual expiry/revocation, two accounts, other native platforms and keyboard/accessibility. Ordinary mobile HOST Find/Resolve and expansion now share the serialized one-use refresh fence with legacy clients; offline fixtures cover verified persistence, cancellation, stale snapshots and uncertain publication. On a physical device, let a saved account expire, then Find/Connect without signing in again; verify the same account/host, native replacement readback, sibling isolation and lock/cancel refusal. Provider expiry/refresh/revocation and native Keychain recovery remain unqualified; no reset or credential substitution is implied. iOS runtime/Keychain/mobile GUI and standalone usage rights retain their separate acceptance gates. |
| DT-08 | In a complete signed desktop install, enable a native persistent Local profile and Save without a tab; verify exact command/argv/cwd/name, explicit foreground browser sign-in/account selection, takeover, independent app-close lifetime and verified copy details. Upgrade fesTerm while hosting and preserve shell/tunnel/key/policies; exercise disabled Save, failed config write, provider removal, profile rename/duplicate/delete and locally owned cloud-browser deletion. Cancel sign-in, lose network/auth, interrupt create/upgrade/remove, restart app and retry cleanup after deleting the profile; separately confirm fresh shell and CloudMissing recreation. For a separately installed script host, exercise list/exact-delete/confirmed delete-all, native signed helper selection, offline retry, explicit legacy full-ID confirmation, tools-only bootstrap, completed-only archive/fresh setup and persistent-shell preservation. | Deterministic consent/native-provider/editor/package automation + native signed servicing/security/usability | Partial under [#618](https://github.com/fes/fesTerm/issues/618): isolated tests cover non-attaching one-shot launch, argv/name pinning, consent/revocation/late creation, failed-save draft retention, rename and ownership validation. Standalone script-namespace fixtures cover unknown inventory refusal, malformed/foreign exclusion, confirmation, forwarding/bootstrap without provisioning, exact legacy/account/incarnation checks, completed no-replace archive, interrupted upgrade/cleanup and offline receipt retention; desktop removal remains GUI consent-aware. A read-only real-0.15 metadata-shape/Windows-CLI-pin check is not live teardown qualification. Native signed Windows/macOS/Linux provisioning, browser delivery, helper servicing, physical-client reconnect, narrow keyboard/accessibility and real-service crash/offline teardown remain unqualified. No live installation was changed by these fixtures. |

## Offline Mermaid (CP-06, CP-15)

Automated coverage renders flowcharts, sequences and representative chart/UML
families offline; checks malformed and excessive inputs, inert generated links,
retained textures, source toggle, Find and exact fenced Copy. Native visual,
readability and screen-reader qualification remains pending: review diagrams
in standalone remote Preview and local Preview/Split at native scales, using
source/Find/Copy. This does not qualify every Mermaid.js syntax feature or
interactive diagram nodes; previews remain inert images under ADR 0050's
conservative limits.

## Local file OSC 8 links (TI-10, TI-17)

Remote/serial refusal in the local-file checks means refusal of client-local
authority. Source-bound SSH/SFTP and Dev Tunnel remote-file reads are a separate
positive path under `DT-06`; they never inherit local no-follow read/save authority.

Automated parser, UI and application tests cover strict decoding, exact
modifier/context intent, decoded destination Copy, source-generation changes,
remote/serial refusal, bounded text loading, no-follow file/parent traversal,
Windows junction refusal and reuse of unsaved documents. Post-admission tests
also replace files/parents, exercise the production background-check executor
and explicit refresh/reload/conflict reads, and preserve the policy after saves
and buffer reuse; regular-file replacement still reloads or presents a dirty
conflict. Native/manual
qualification remains pending on Windows, macOS and Linux: emit a file link
from Copilot and a controlled local producer; hover, Ctrl/Cmd-click and
Shift+right-click Open/Copy; verify the internal Markdown/text surface,
clipboard-native path, history/frozen-copy behavior and screen-reader preview.
Repeat with symlink/junction, foreign-host and remote/serial targets, including
parent substitution after a successful open and subsequent automatic/explicit
refresh, confirming
honest refusal and no browser/file-association launch. This does not certify
all producer renderers or OS-mounted filesystem locality.

## Status vocabulary

- **Automated:** a repository-owned test provides the acceptance evidence.
- **Manual pending:** the capability exists but qualifying human/native evidence
  has not been recorded for every required platform.
- **Usability pending:** behavior is implemented provisionally and needs an
  observed human-use judgment rather than a binary correctness check.
- **Blocked:** the required environment or prerequisite capability is not
  currently available; the blocker must be named.
- **Deferred:** the product capability does not exist yet. Deferred is not a
  failed or skipped test.
- **Pass / Fail / Not run:** result for one specific platform and commit. Not run
  always includes a reason and never counts as pass.
### Document-local scrolling (CP-06, CP-15)

An automated local Markdown switching regression verifies new-at-top and
restoration of each open document's independent scroll position. Native
qualification remains pending: switch between differently scrolled documents,
including standalone remote Preview/Source and local Preview/Split with an
outline, and verify that new documents start at the top without resetting
existing documents on every frame.


### Downloadable terminal fonts (TYPE-02 / NP-05)

**Automated:** pinned catalog and release staging, production embed exclusion,
exact-size/hash and interrupted-read rejection, atomic publication/corruption
repair, concurrent installation, stale completion cancellation, cached offline
reconciliation, restored preference activation, failure/retry, and supplied
renderer faces/generation are deterministic tests. They do not prove the live
release endpoint, native proxy handling, or subjective typography quality.

**Native/manual pending (Windows, macOS, Linux):** upgrade an installation
whose settings select each optional family with no font cache; confirm
automatic acquisition without reselection, responsive sessions, temporary
fallback disclosure, and subsequent preferred metrics/styles/ligatures and
emoji/selection/cursor alignment. Restart offline with verified cache.
Remove/corrupt one face; test offline, interrupted/proxied downloads, read-only
and full stores, explicit Retry after repair, and a changed preference while
work is pending. Exercise two processes/windows requesting the same family,
then different families; no duplicate partial publication or stale activation.
Confirm a superseded completion shows Retry rather than downloaded success and
does not retry by itself. Confirm About shows complete embedded notices for
bundled JetBrains Mono and Noto Emoji plus all three optional families while
offline, with versions matching their manifests, and that default-only
operation sends no font requests.

**Prerequisite:** a published matching-version release with all twelve pinned
font assets. The three separately published license assets mirror notices
already embedded in the application and are not a runtime prerequisite.
Existing v0.10.4 assets are not retroactively changed; live-endpoint upgrade
evidence is blocked until the next normal release. Native DPI/appearance/
usability review remains NP-05, not a unit-test acceptance claim.

### Small Markdown navigation campaign (MD-04 / EDIT-09 / CP-18)

The ignored `profile_small_preview_navigation` prepares matched small prose,
5/15/30-row table, plain/Rust 20/100/300-line fence and mixed fixtures.
It measures stationary construction plus real wheel, page-unit wheel and
heading navigation through the shared production Preview pane, including
actual scroll-offset changes and completed offscreen DX12 CPU/WARP replay.
The [campaign protocol](../validation/windows-warp/README.md#small-preview-navigation-campaign)
requires independently source-bound release test binaries and balanced runs.
The 2026-10-27 source-bound campaign completed twenty balanced process runs;
the linked record retains per-case gains, adverse controls and unchanged
scroll offsets. This is measured offscreen component evidence, not proof of
physical input-to-display latency. It does not exercise keyboard PageDown,
native windows, OS clipboard, multi-window/DPI transitions, hardware or
device loss. Those native/usability checks and CP-18 remain pending. A
document-coordinate retention design remains behind CP-18 native
retained-scroll qualification and an architecture review/ADR.

### ADR 0046 document-frame experiment (CP-18)

#### ADR 0051 native scrolling: bounded matched evidence

Automated prefix/suffix pixel and resource tests cover exact ordered
composition, fractional clips, translucent overlap, callback preparation,
immutable queued images, managed-texture invalidation, idle upgrade and
copy-only targets. These are deterministic rendering checks, not native
performance or usability acceptance.

The opt-in native gate is `scripts\check-windows-markdown-scrolling.ps1`;
`scripts\run-optional-validation.ps1 -MarkdownScrollingOnly` dispatches it
without running unrelated suites/builds. It requires staged release/source
receipts, fresh owned output, an active desktop, actual WARP/geometry/offset
proof and normal owned-process exit. Real cursor movement requires a separate
explicit opt-in; intervening desktop interaction aborts the probe.

Native baseline pilots cover prose, Rust fences of 20/300 lines and a 30-row
table. They qualify the observed bottleneck only. A later source-matched
comparison completed twenty balanced control/candidate/candidate/control
observations across those four cases and plain Edit, all with actual offsets,
normal exit, cursor restoration and identity revalidation. Aggregate process
CPU fell 32.5-53.5% on that WARP machine; host timing is not physical latency.
Two earlier prose settle-timeout rejections remain recorded. The owner accepted
ADR 0051's renderer-wide policy on 2026-10-28, not general native acceptance.
See the [source-bound record and rerun procedure](../validation/windows-warp/README.md#native-prefix-navigation-2026-10-28).
CP-18's remaining native interaction, hardware, mixed-DPI, multi-window,
device-loss, resource and physical-latency qualifications remain unchanged.

The current recipe additionally opens a bounded 300-line `.rs` fixture in
plain Edit mode. It requires Edit-specific numeric diagnostics and rejects
Markdown diagnostics for that case, providing a representative non-Markdown
complete-frame surface. This new case does not retroactively extend the
historical four-case control pilots.

#### Existing document-frame evidence

The WARP document-frame implementation adds an automated exact-pixel
oracle for actual 200-line Edit, Markdown Preview and Split at 100%, 125% and
200%, with screenshot equivalence, exact input/resource invalidation, unsafe
target/callback fallback, bounded signatures, and queued-image immutability.
Those tests do not automate desktop interaction or prove the original freeze
is repaired.

`retained_hits_do_not_capture_owned_signatures` additionally exercises the live
GPU path and requires 32 exact hits to leave the actual owned-capture counter
unchanged, with new captures after geometry changes and explicit cache clearing.
Borrowed exact comparisons preserve the same ownership, budgets and pixel
oracle. This is deterministic preparation-work evidence, not a new process-CPU
or native-latency measurement; the CP-18 residuals below remain open.

`retained_mesh_uploads_skip_hits_and_preserve_rebuild_and_refusal_pixels`
requires zero actual vertex/index staging bytes on complete-frame hits, exact
current geometry bytes on rebuild/refusal, live callback preparation and exact
ordinary pixels. The same real-path regression also requires zero owned
signature captures on warm hits and one full-geometry capture on admitted
misses, preserving borrowed exact matching alongside deferred staging.
The real terminal-prefix controls additionally require zero
uploads on hits and screenshot targets while native terminal pixels keep
changing. Preparation without an acquired surface preserves all prepare calls
before all finish_prepare calls; the legacy ordinary buffer API remains live.
This is automated work-count evidence, not timing or native acceptance.
CP-18's resource, mixed-DPI, hardware, multi-window and device-loss residuals
remain open.

Native evidence must compare `FESTERM_WARP_RETAIN_DOCUMENT_FRAMES=0` and `1`
using the same frozen executable, owned fixture, physical viewport, DPI and
adapter, in balanced order without concurrent builds/tests. Record process
CPU, elapsed time, GUI/host paint count, actual complete-frame hit/rebuild
counters, normal cleanup and adverse/rejected observations. Exercise Edit,
Preview/Split, scrolling, selection, focused caret/typing, Save As recovery,
resize/focus, and unknown/mutable callback fallback. This is experimental
CP-18 evidence, not general acceptance; hardware, multi-window, device-loss,
OS clipboard, sustained drag and physical-latency qualification remain pending.

#### Windows WARP bounded execution, 2026-10-10

The frozen optimized source was
`ac56bb491dfa808a72cbf97d6d3d9a70bf0442af`, executable SHA-256
`E755C711433B98CD0E4DC3611EA8253F8A134688A60BA48F25B12104EDF10B38`.
The Windows x64 Microsoft Basic Render Driver/DX12 CPU route used a
1504 x 1032 physical viewport at 200% scale on a 16-logical-CPU machine.
Each sample followed five seconds of warmup and an initial inspected capture.
No builds/tests ran during CPU sampling. Paired cases used identical fixture
content, but different evidence paths/header text; whole-window control
pixels were not identical.

| Case | Surface | Gate | Process CPU seconds | Elapsed seconds | Total-machine CPU |
| --- | --- | --- | --- | --- | --- |
| 55 | 200-line Edit | 0 | 44.921875 | 30.009145 | 9.3559% |
| 56 | 200-line Edit | 1 | 1.906250 | 30.002561 | 0.3971% |
| 59 | 200-line Edit | 1 | 1.484375 | 30.014328 | 0.3091% |
| 60 | 200-line Edit | 0 | 46.906250 | 30.013772 | 9.7677% |
| 57 | Eight-section Preview | 0 | 36.296875 | 30.001359 | 7.5615% |
| 58 | Eight-section Preview | 1 | 1.234375 | 30.001100 | 0.2572% |
| 61 | Eight-section Preview | 1 | 1.031250 | 30.008266 | 0.2148% |
| 62 | Eight-section Preview | 0 | 36.031250 | 30.014994 | 7.5028% |

All eight cases painted 41 frames and exited normally. Enabled cases each
recorded 41 measured complete-frame hits, zero measured rebuilds and
6,208,512 image bytes; exact signatures were 233,648 bytes for Edit and
154,072 for Preview. Mean off/on CPU was 9.562%/0.353% for Edit and
7.532%/0.236% for Preview. Host return remained roughly 1-2 ms and is not
GPU/display completion. This is a **Pass for bounded static-idle CPU
reduction**, not general responsiveness or rollout acceptance.

Fresh interaction cases used the same frozen source:

- Case 63 completed eleven observations before its pointer drag failed the
  exact-cursor guard. The rejection was preserved and the owned process was
  independently confirmed absent; drag and Save As were not completed.
- Cases 64/65 (Edit on/off) completed seventeen actions each; cases 66/67
  (Markdown on/off) completed twenty-four each. Captures confirmed reversible
  typing/undo, keyboard selection/caret, scrolling, actual Preview/Split and
  Save As Cancel/reopen/Escape with subsequent editor movement. All four
  exited normally. The outline click showed source/preview section mismatch
  in both Markdown controls: it is not precise section-navigation acceptance.
- Case 68 used actual owned PTY output and the terminal-history editor command.
  All thirty-two observations completed, including Save As directory/Up,
  Cancel/reopen/Escape and fresh publication. The published file had exactly
  200 nonempty rows / 10,600 LF bytes, SHA-256
  `D95BEE4339720CD25439DF65CD237B032125C69A19693202D6678E390903C324`.
  The Saved capture was inspected, but window close required forced cleanup;
  the final capture shows the expected Quit confirmation for the live PTY,
  which the harness did not confirm. Both owned application and child were
  subsequently absent. Publication passes this bounded oracle; confirmed
  clean shutdown was not exercised. This is not a reproduced stuck dialog.

Changing frames remain expensive, and capture-inclusive observations do not
qualify input-to-display latency. No indefinite near-zero-CPU freeze was
reproduced. Retain **Manual pending / Usability pending** for the broader
matrix, including native mutable-callback/device recovery, hardware/multi-window,
OS clipboard and sustained pointer dragging. ADR 0046 accepts only the bounded
qualified-route architecture; these broader CP-18 gates remain open.

#### Supported-route rollout regression qualification

The owner requested regression checks followed by default enablement. Native
controls used the same frozen executable/adapter/viewport as above. Active
ABBA cases had sixteen ordinary inputs at 750-ms cadence and a four-second
drain. No captures, WM_NULL checks or builds/tests occurred inside that CPU
interval. Every case exited normally; disk fixture bytes were unchanged.
Typing controls settled editor focus before CtrlHome and their captures
confirmed restored text. All sixteen wheels reached the native input adapter.

| Cases (off/on/on/off) | Workload | Mean CPU seconds, off / on | Change |
| --- | --- | --- | --- |
| 81/82/83/84 | 200-line Edit, typing/undo | 126.758 / 64.289 | -49.3% |
| 73/74/75/76 | Eight-section Preview, scroll | 121.227 / 95.719 | -21.0% |

These approximately 16-second intervals include drain/repaints. The active
12-second portions also used less CPU (95.352 / 54.852 seconds for Edit,
117.234 / 95.531 for Preview). Cases 69-72 are excluded because initial
CtrlHome preceded focus in case 69; they are not a matched starting-caret
control. No physical display-latency or maximum-rate typing claim is made.

Cases 77/78 (Edit off/on) and 80/79 (Preview off/on) each completed eight
resize/minimize/restore/scroll observations and normal shutdown. The client
resized from 1504 x 1032 to 1344 x 912 and back at 200% scale. All sixteen
paired document-content/status captures below physical y=250 matched exactly;
the path-bearing header/toolbar was excluded, not claimed identical.
This qualifies the bounded single-window resize/focus/restore control, not
mixed-DPI, device-loss or multi-window behavior.

The repository-owned optional
`profile_document_retention_changing_frames` control compares completed WARP
draws of actual Edit, Preview and Split meshes at 200% scale. It alternates
clear color to force every signature to miss, uses 32 measured frames per
ABBA case, preserves pixel equivalence and checks a 10% mean CPU and
completed-render regression ceiling. Setup, readback and fresh output ownership
are outside measurement. This removes idle-hit savings from the overhead
control; it does not simulate asynchronous native presentation.

Run it with `FESTERM_RUN_OPTIONAL_VALIDATION=1` and a fresh absolute
`FESTERM_DOCUMENT_RETENTION_PROFILE_OUT`:
`cargo test --release -p festerm --bin festerm profile_document_retention_changing_frames -- --ignored --nocapture --test-threads=1`.
The same explicit gate is aggregated by `scripts\run-optional-validation.ps1`
when `FESTERM_RUN_DOCUMENT_RETENTION_PROFILE=1`. The release control passed
for all three fixtures; paired mean CPU/completed-render ratios were
0.9962 / 1.0089 for Edit, 0.9255 / 0.9673 for Preview and 1.0065 / 1.0250
for Split. These small all-miss differences are bounded-regression evidence,
not improvement claims. This is opt-in measured qualification, not a mandatory CI timing
budget or new hardware-wide performance claim.

**Fresh source-bound all-miss evidence:** the historical ratios above remain
reported results, not retroactively rebound measurements. On 2026-10-11 UTC,
isolated manual [Windows x64 run 38100443816](https://github.com/fes/fesTerm/actions/runs/38100443816)
built clean source `6e8fbff56de69717ed9c89d888178397b9a04caf`, tree
`71b10f44a9c25fb4344026446eeb5474d4d15cd8`. The actual release test executable
SHA-256 was `4C3AC686EEC2FBF19324A73DBBE0792FE79D5DF57669364D0E767EE854745956`,
unchanged after measurement; source remained clean throughout. Three
predeclared independent same-executable ABBA controls passed all three scenes,
with 32 measured frames per leg, zero hits and 32 rebuilds per enabled leg,
and ordinary-versus-retained exact final pixels.

| Scene | Control 1 CPU / completed-render ratio | Control 2 | Control 3 |
| --- | --- | --- | --- |
| Edit | 0.961857 / 1.025411 | 1.026016 / 1.016026 | 0.992754 / 1.017279 |
| Preview | 0.991713 / 1.018322 | 0.954416 / 0.963345 | 1.021277 / 1.019243 |
| Split | 1.064955 / 1.051981 | 1.023747 / 1.032884 | 0.973144 / 0.986543 |

Every independent CPU/render ratio is <=1.10. Full invocation, source/binary
identity, all 36 raw records, artifact file/log locations and SHA-256 checksums
are durably recorded in the [PR evidence receipt](https://github.com/fes/fesTerm/pull/373#issuecomment-6104134288).
The run artifact `pr373-warp-all-miss-38100443816-1` contains original
`provenance.json`, build logs and `control-N/measurement/profile.json`,
invocation, background samples and test logs (30-day artifact retention).
The four-logical-CPU hosted runner used Microsoft Basic Render Driver
CPU/DX12, driver `10.0.26100.33438`, at 1280 x 800 / 200%.
Background samples ranged from 0% to 29%; the noisier third control was
retained. This is not dedicated quiet hardware or a calibrated noise gate,
native presentation, active input or physical-latency acceptance.

Earlier run 38099812044 is retained as rejected orchestration: direct
PowerShell invocation did not wait for the GUI-subsystem release libtest
process and produced no accepted result. The controller-only repair waits
and captures output explicitly; it did not change candidate source or retry
a failing performance measurement. Fresh receipts resolve the all-miss
provenance prerequisite; final architectural merge approval remains separate.
Application executable hashes below identify different executables.

The application now defaults retention on only for the qualified Windows x64
DX12 CPU/BGRA route after native installation. `FESTERM_WARP_RETAIN_DOCUMENT_FRAMES=0`
opts out; unsupported routes and invalid values retain conservative fallback.
User authorization does not substitute for independent architectural review
or accept the remaining **Manual pending / Usability pending** matrix.

Default integration was exercised on frozen source
`b2f6c32b0fd6fa2eb96a653d4f44d75b14d0ebd8`, executable SHA-256
`2F14DC7F8B31814689E3916F74ED2F7C7834118104DAED5EBAED6901D36BA985`,
on the same owned Windows WARP route. Cases 94/95 recorded an actually absent
environment entry, enabled installation and complete-frame hits for Edit
and Markdown. Cases 93 (Edit) and 88 (Markdown) explicitly disabled retention.
The Edit controls completed seventeen observations each; Markdown completed
twenty-four each, including Edit/Preview/Split, reversible typing, keyboard
selection, Save As Cancel/reopen/Escape and subsequent scrolling. All four
exited normally with unchanged fixture bytes; inspected captures showed
restored Saved content and dismissed dialogs. These are bounded integration
controls, not another balanced CPU or physical-latency measurement.

Earlier default-labelled enabled cases 86/87/90 inherited an empty value
because the PowerShell/.NET null setter did not remove the environment entry;
they do not prove the unset default. Case 96 (explicit-off Markdown) was
rejected by the unchanged exact-cursor guard before outline/Save As completion.
Its owned process was confirmed absent; the rejection is not a completed
control or an attributed retention regression. No guard was relaxed.

## Evidence record

Every execution records:

- commit SHA and fesTerm version;
- operating system/version and architecture;
- desktop environment, compositor/window manager, and display protocol where
  relevant;
- display scale/DPI, monitor arrangement, and input method where relevant;
- exact scenario identifier and pass/fail/not-run result;
- a concise content-free observation and linked defect for every failure; and
- sanitized screenshots or video only when the scenario needs visual evidence.

Never retain terminal content, clipboard values, credentials, usernames,
hostnames, filesystem paths, SSH destinations, serial identifiers, or other
session secrets in validation artifacts.

## Active registry

The first two rows below are M6 blocking evidence under
[`m6-validation-gate.md`](m6-validation-gate.md): deterministic platform
evidence, one qualifying native desktop path per supported OS, and
representative application semantics. Hardware/architecture breadth,
multi-monitor and mixed-DPI matrices, performance and peripheral coverage,
broad accessibility comprehension, and subjective visual/usability judgment
remain active rolling qualification but do not independently keep M6 open.

| Area | Required environments | Manual or usability evidence | Status / tracking |
| --- | --- | --- | --- |
| M6 native-window foundation | Windows, macOS, Linux desktop environments named by the M6 gate | Real focus, renderer/window startup, resize continuity, PTY input/output, compositor behavior | Manual pending; umbrella implementation [#8](https://github.com/fes/fesTerm/issues/8), Linux focus [#21](https://github.com/fes/fesTerm/issues/21), environment findings #32–#36 |
| Reference terminal applications | Representative supported desktops; tool-specific platforms where applicable | Shell editing, `less`, Vim/Neovim, tmux, htop, GitHub Copilot CLI, `vttest`, selection and input semantics | M6 blocking evidence pending; [#26](https://github.com/fes/fesTerm/issues/26), checklist in `m6-compatibility-checklist.md`; Emacs remains useful rolling compatibility evidence and `tack` remains M10 work under [#27](https://github.com/fes/fesTerm/issues/27) |
| Custom title bar and window chrome | Windows, macOS, Linux/X11 and Linux/Wayland; multiple scale factors | Drag/double-click, minimize/maximize/restore/close, snap/system menu behavior, multi-monitor DPI, narrow layout, chip drag interaction, accessibility. Inspect all eight edge/corner cursor shapes after full-frame controls/terminal rendering, return to interior text/link/control cursors, and check maximized/fullscreen plus native macOS traffic-light overlap. Hover must not resize; real drags retain platform ownership. On macOS, focus another fixture window, then activate fesTerm by clicking its title bar and move through content without first leaving the window; the pointer must return to the appropriate content icon and retain correct edge feedback. Repeat by clicking directly into content, switching away before the deferred refresh, and closing the activated test window. This activation regression is pending native verification; earlier pinned hover observations do not qualify it. | Headless final PlatformOutput and overlapping-control regressions are automated. The [Windows, Mac27 and Linux24 native hover components](../validation/native-cursor-hover.json) are accepted on their separate pinned cohorts. The Linux caller postcondition failed after all ten observations; its correction is tracked separately. Actual drag, other DPI, broader control precedence and accessibility remain pending; [#29](https://github.com/fes/fesTerm/issues/29) |
| Native macOS application menu | Logged-in macOS desktop | Menu installation and conventions; shortcuts; dynamic Close and Inspector state; focus-aware Copy/Paste without PTY leakage; native Services/Hide/Quit/window actions | Manual pending; [#44](https://github.com/fes/fesTerm/issues/44) |
| Launcher and integrated chrome | Windows, macOS, Linux; narrow and scaled viewports | Visual comparison to approved mockups; keyboard-only launch flow; focused-chip-first compaction before overflow; fixed New Session placement; first/middle/last focus reveal; chip overflow/reorder/rename; stable vertical geometry and compactness | Usability pending; deterministic allocation/geometry regressions are automated, while native visual and interaction judgment remains in the umbrella |
| Session Inspector | Windows, macOS, Linux; narrow and scaled viewports; local and SSH sessions | Overlay geometry without terminal resize; focus restoration; first-click dismissal; selectable facts; failure/diagnostic comprehension; active-session switching | Automated structurally; native visual/usability pass pending in umbrella |
| Keyboard bindings and input recorder (#154) | Native macOS/Linux/Windows, non-US layouts, AltGr/Option/IME, terminal and widget focus | TI-12/TI-13 below; real selected fake-auth-URL Copy without submission, effective native menu mappings, reset/recovery and bounded redacted keyboard/mouse observations | Deterministic production dispatch/editor/config/mouse/privacy tests automated on all three guest platforms. Linux native controlled keyboard sample passed; full layout/menu/selection and usability matrix remains pending; macOS native driver blocked on Accessibility consent |
| Terminal and session-chip context menus | Windows, macOS, Linux; ordinary and TUI mouse-reporting modes | Native secondary-click/Shift-override conventions, popup placement at edges and DPI scales, bounded naturally spaced path/URL previews and complete display-safe tooltips/accessibility labels, Copy path/Copy URL clipboard delivery and Go browser launch, clipboard focus, terminal-history snapshot commands when no selection is active, menu keyboard traversal, inactive-chip targeting, and destructive-action clarity | Structural/layout, display escaping, exact action values and wide-character wrap/history detection automated; native visual/accessibility/usability pass pending in [#43](https://github.com/fes/fesTerm/issues/43) |
| Scrollback, reflow, and read-only history | Windows, macOS, Linux; `Disabled`, 16 MiB, 64 MiB, and 256 MiB limits; wheel and trackpad; narrow/wide resize; live, alternate-screen, and disconnected sessions | New sessions use the selected limit while already-open sessions retain theirs; smooth navigation near the 64 MiB default; follow suspension/resume and `Jump to latest`; stable viewed content and selection through output, eviction, chip switches, and resize; scrollbar discoverability; selection/Copy across wraps without synthetic soft-wrap newlines; no alternate-screen leakage; disconnected history remains scrollable/copyable without input; terminal-history snapshots export the retained text model honestly | Core bounds, limit configuration and future-session policy, selection and viewport remapping through primary reflow, initial wheel/keyboard follow-anchor routing, conditional Jump control, scrollbar geometry, track paging, terminal-history snapshot semantics, and TUI input isolation are automated; native wheel/trackpad and drag feel, high-contrast/accessibility sizing, near-limit performance, and the pending eviction/disconnected-history usability slices remain in [#43](https://github.com/fes/fesTerm/issues/43) |
| Icons | Windows, macOS, Linux at supported scale factors | 16/20 px legibility, alignment, state distinction, fallback behavior, and accessibility | Runtime integration is implemented; SVG/runtime geometry convergence and native review remain in [#30](https://github.com/fes/fesTerm/issues/30) |
| Application typography | Windows, macOS, Linux; supported DPI and representative fallback scripts | Four terminal families with ligatures off/on, Inter legibility and metrics in compact chrome, non-Latin fallback, hierarchy, truncation, and stable layout | Native four-family review pending; deterministic grapheme-width and color-emoji fallback are implemented under ADR 0026 with a reviewed Windows baseline, native macOS/Linux appearance review remains, see NP-05 |
| Accessibility and discoverability | Windows UIA, macOS Accessibility, Linux AT-SPI where supported | Keyboard-only traversal, focus order/restoration, screen-reader names/states, icon-only control comprehension, tooltip coverage | Manual pending; tooltip wording [#31](https://github.com/fes/fesTerm/issues/31); platform findings get focused issues |
| Paste confirmation and destructive actions | All supported platforms; bracketed and ordinary terminal modes | Threshold comprehension, exact preview at narrow widths, safe Enter behavior, cancellation after session/generation/state changes, active and inactive-session close confirmation, and consistent immediate close from every route when the preference is off | Implemented with portable policy coverage; native functional and usability evidence pending under scenarios AS-06–AS-07 and PS-01–PS-10 below and [#43](https://github.com/fes/fesTerm/issues/43) |
| SSH interaction workflows | All supported platforms with repository-owned fixture plus controlled native UI | Host-key comprehension, authentication focus and secrets, explicit saved-password/store-unavailable feedback, no automatic workspace connection, disconnect/history behavior, conditional reconnect, port-forward manager state, and error recovery | Stored-password transport and headless UI paths automated; native secure-store/platform usability pass pending in umbrella [#42](https://github.com/fes/fesTerm/issues/42) |
| Serial interaction workflows | Windows, macOS, Linux with representative adapters and permission states | Native discovery/open/close behavior, unavailable/busy devices, configuration clarity, exclusive ownership, disconnect/history/reopen, and permissions. Repository-owned automation now covers config validation, app-layer startup/failure paths, and the Linux `socat` loopback. | Manual pending; Windows/macOS real-adapter execution and permission-denied evidence remain open under CP-04 |
| Native local session persistence daemon | Windows, macOS, Linux using signed/packaged builds | Executable installation, detach/reattach replay, newest-client takeover, process independence and cleanup, owner-only local IPC, Windows current-user pipe isolation and Job Object breakaway, and update continuity across compatible helper releases, plus Windows verified-ConPTY parity between an in-process tab and a durable sessiond session and an in-place upgrade while a daemon generation is live | Implementation provisional under ADR-0025; native evidence pending under CP-11 |
| Running Sessions discovery and churn | Native Windows sessiond; macOS/Linux sessiond, tmux and GNU screen when installed | New Session refresh and provider counts, same-process continuity after GUI detach, stale-click diagnostics, attached annotations, large-inventory scrolling, unaffected unrelated sessions | Deterministic parser/worker/headless tests and isolated real-provider churn automated for #155 (follow-up to closed #70). Host-managed daemon-registry enumeration, attached exclusion, read-only absence and invalid-registry errors have isolated deterministic coverage; packaged GUI Reattach/termination after a saved-profile starting-folder change remains CP-12 native follow-up. Refreshed native GUI/usability evidence remains CP-12 / [#43](https://github.com/fes/fesTerm/issues/43). WSL is Linux evidence, not native Windows |
| Fixed native window title | Multiple simultaneous fesTerm windows; OS task switcher/overview | Whether fixed `fesTerm` identity remains understandable without dynamic session content | Usability pending in umbrella; create a focused issue only if evidence shows a concrete problem |
| Abrupt Windows test exit (#330, #351, #352) | Required Windows AMD64 CI, original parallel workspace workload | Causal reproduction of `festerm-ui-egui` or application test exit 2173 with root executable/source identity, concurrent-thread context and exit/exception/termination evidence | Runner calibration, bare/debugger heap-policy parity and metadata capture automated without GPU work; [diagnostic scope and limits](windows-test-diagnostics.md). A separate bounded, opt-in hosted sampler/mixed-renderer suite produced the same exception and module stack in its shared-instance sampler-only control while the other three controls passed. This narrows a reproduction route, not cause or acceptance. Required workspace concurrency, validation and #351's level-zero CI profiles remain unchanged; loaded module identities must qualify hosted/local comparisons. Local level-1 builds can supply symbols without uploading PDBs. The owner accepts the intermittent exit as an unresolved tracked residual rather than an indefinite blocker for unrelated exact-head-green changes; green reruns, passing controls and the separate Direct2D repair still are not causal evidence. |

The #350 picker diagnostic separates CPU preparation/submission, completion
waiting and readback on the same actual renderer, with submitted geometry and
temporary target/readback/image payloads. Every profiled frame retains the
unchanged renderer's pixel oracle. Explicit `PickerControls` selects the eight
normal/narrow picker controls; the default remains the complete surface matrix.
These diagnostics do not automate CP-16/CP-17 input, presentation, mixed-DPI,
native responsiveness or accessibility acceptance.

Accepted window/application teardown now has deterministic document-registry
evidence for CP-13/CP-15: releasing all remaining owned views, preserving a
sibling's unsaved text and undo/redo, avoiding double release after ordinary tab
close, and keeping a moved editor registered when its empty source window ends.
This automates ownership bookkeeping, not native close-dialog delivery,
cross-window pointer behavior, caret/focus, or usability acceptance.

## Synchronized terminal recording (ADR 0077)

| ID | Environment / scenario | Acceptance / evidence |
| --- | --- | --- |
| TR-01 | Desktop macOS, Windows and Linux; Android emulator and physical device; iOS Simulator and physical device | Select and reselect an export folder; save and relaunch with naming, pacing, appearance and retention changes. Confirm validation errors, accessible controls and naming preview, unavailable fonts, expired/revoked grants, interrupted settings writes and platform backup handling. On an Android emulator, the native picker suspended the SSH session; the one-recording folder and include-new choice survived reconnect and one reopening, while saved settings remained unchanged. Broader settings/picker usability, native authorization persistence and iOS bookmark/coordination remain unqualified. |
| TR-02 | Desktop macOS, Windows and Linux; Android and iOS on emulator/Simulator and physical devices | Confirm recording is off by default, explicitly enable before use, and verify disabling cancels preparation/stops capture while retaining the source in the library. Review consent, select multiple live sessions, include a later session, and verify visible indicators, shared stop and exclusion of unechoed local input. Exercise cancellation during preparation, reconnect/replacement, desktop cross-window movement, app/device lock, background/sleep and integrity failures. Pixel and capture regressions refuse invisible Unicode, including Braille blank, in the initial screen and fence cached invisible repeats; this can also reject visibly combined graphemes. An iOS Simulator command-input check had successful before/after controls and did not execute the attempted command while consent was open. In the updated two-session Simulator capture, the fixture received a truly un-echoed shell input, which was absent from both decoded recording streams; visible output remained present. On a build predating the shared-ingest integration, pressing Home produced a Lifecycle finish; the delayed fixture command may have been suspended, so this did not prove output was produced after inactivity. An Android emulator build before the picker and renderer fixes paused beneath the transparent Internet settings panel while still visible. The remote fixture subsequently produced output visible in the live terminal; the retained source had a Lifecycle finish and excluded that output. In a task-owned GNOME Shell 50.1 Wayland/logind graphical session, an earlier lock run confirmed both the GNOME shield and logind locked hint. On the compact-cell integration, one initial local shell and one late-enrolled shell both displayed recording indicators. Delayed shell output was produced while the locked hint remained set, appeared in the live terminal after unlock, and was absent from the retained two-stream source, which finished with Lifecycle. Third-party lockers remain unsupported. Shared capture and lifecycle regressions exist; broader native controls, privacy cutoffs and accessibility remain unqualified on each platform. Physical iOS testing was explicitly skipped. |
| TR-03 | Desktop macOS, Windows and Linux; Android and iOS on emulator/Simulator and physical devices | Export a synchronized multi-session recording, inspect silent MP4 cadence, duration, dimensions, appearance metadata and legibility, and exercise cancellation, collision, partial provider publication, retry, retained-source deletion and cleanup. An updated iOS Simulator run selected two SSH sessions, JetBrains Mono with ligatures and the light theme, then exported two silent H.264 files, each 1920×1080 at 30 fps with 60 frames and a 2.000000-second duration. The appearance JSON recorded the selected font and theme, decoded frames showed both terminals, and the source remained private. A prior two-session run retained its source and later explicitly deleted it through the library. An earlier 79-frame Simulator export deleted its source under the previous mobile retention policy, before explicit-only deletion was adopted. The post-stop sheet reopened at its heading without the terminal keyboard, and changing pacing disabled the stale preview. On the compact-cell integration, the GNOME Wayland UI exported two silent 1920×1080 H.264 files at 30 fps, each with 281 frames and a 9.366667-second duration; decoded frames showed the two distinct shells, the appearance sidecar recorded JetBrains Mono and the dark theme, and the source remained private. On that integration, the Android emulator captured one SSH session and exported a silent 1920×1080 H.264 file at 30 fps, with 415 frames and a 13.833333-second duration; a decoded frame showed the terminal output and the source remained private. The preceding Android emulator build exported a previously failing 54×42 portrait source at 1920×1080 and 30 fps: the silent file had 1,048 frames and a 34.933333-second duration, with readable decoded frames and a retained source. A transparent-panel pause during another export cancelled it, removed its private stage and retained the source without publishing a new provider folder; already-in-flight native I/O is not guaranteed to stop instantly. An isolated macOS AVFoundation test produced two distinct, readable, synchronized silent 320×180 H.264 streams at 30 fps and retained the source; it is not a recording-UI test. Isolated Linux GStreamer, Windows Media Foundation encoding/inspection, and Android emulator Rust/JNI encoder and Files-provider smoke also exist. Other native UI-to-export paths, appearance combinations, recovery and physical-device qualification remain open. Physical iOS testing was explicitly skipped. |

For TR-01/02, also disable recording while settings are unavailable or busy,
while another desktop window receives output, and while a prior source is
exporting. Verify immediate capture cutoff, continued unrelated export, retained
sources and saved preferences, and the warning/retry when an opt-out cannot be
saved. These remain native/manual checks.

## Android shared mobile port (ADR 0073)

MOB-02/MOB-06 modern Back explicitly enables application callbacks on API 33+
(including default-disabled API 33–34), registers at default priority, and shares
the existing Escape-or-background policy with the API 29–32 legacy override.
At exact `d136872e`, the development APK passed bounded API37 native checks:
real Back hid visible Gboard while preserving the named Files form; root Back
reached the launcher; tapping the icon returned to rendered Profiles with the
same PID/birth/boot, and a fresh Sessions click rendered a responsive page.
The [attributed native record](../validation/android/modern-back-api37.json)
retains the APK/source identity and proof/screenshot digests. Terminal
exactly-once Escape, active-transfer interruption, API 33–34 runtime and API
29–32 legacy Back remain untested. The earlier W06 splash cause and permanent
cure remain unknown. Rebasing unchanged Java/manifest preserves source review;
it does not establish execution of the whole rebased application.

The owner-requested Android host reuses the implemented iOS application.
The existing MOB action IDs apply to both hosts; **iOS evidence never qualifies
Android**. Build/setup instructions and intentional differences are in
`app/festerm-android/README.md`. Play packaging and opt-in publishing are
implemented (ADR 0083), but store acceptance (`PLAY-01`), physical-device acceptance and
provider in-place editing are not claimed.

| IDs | Automated/emulator evidence | Remaining native/usability prerequisites |
| --- | --- | --- |
| MOB-01, MOB-04 | ARM64 and x86_64 development APK cross-builds; shared renderer/layout/gesture tests. Android 35 ARM64 Pixel 7 emulator renders the actual app with measured system-bar and keyboard insets, in portrait, landscape and a tablet-sized display override. A target-36 build on an Android 16 ARM64 Pixel 6 emulator rendered Profiles in portrait with Gboard and in landscape without it; the native instrumentation smoke passed. An APK generated from a test-signed release AAB launched its offline terminal on the same emulator. | Physical phone/tablet, multi-window, GPU vendors, touch selection/pinch, font scale and TalkBack. A phone emulator with display overrides is not tablet-hardware evidence. With Gboard open after rotating to landscape, the focused profile search field is hidden ([#673](https://github.com/fes/fesTerm/issues/673)); the target-35 baseline behaves the same. Compare captures with the iOS mobile design, treating Android system keyboard/bars as intentional differences. |
| MOB-02 | The ordinary hardware/IME single-ingress regression compiles in PlatformSmoke but is not yet run natively. JNI instrumentation checks Unicode selection/commit, composition replacement, code-point deletion, masked secure context, stale acknowledgments, and stale field/hidden-connection refusal. Actual Gboard typing saved the SSH profile's username; hardware text input and native Return also worked. On a live loopback shell, Gboard typed and submitted `ls`; the accessory keyboard toggle hid/showed Gboard; Hold symbols and Shell row typed commands with the system IME hidden, and the Shell row emitted `_` and `-` correctly. | Requalify exact mixed hardware/IME command order, long/repeated text, deletion/navigation, Ctrl/Alt/Shift and system/dead-key delegation, secure fields, stale focus/lock/mode transitions and the connection-unavailable/restart fallback gap after the active-owned single-ingress correction; compilation does not establish these results. Complex multilingual IMEs, hardware modifiers, selection/trackpad, FieldCustom source/draft keyboard on-device, system-aware custom-keyboard haptic behavior, sound preferences and prolonged fast typing on physical devices. |
| MOB-03 | Native lifecycle adapter, shared suspension/recovery regressions and secure-window flag instrumentation. Emulator background/resume preserved the open document. App lock was enabled with a synthetic screen PIN; cold launch showed the system credential prompt, cancel left the app locked, retry followed by device-passcode authentication unlocked it, and device-lock plus “Immediately” app-switch policies relocked it. Home retired the old prompt and relaunch produced one fresh prompt. Turning protection off required authentication; cancelling preserved protection, and PIN authentication disabled it. The synthetic credential was cleared afterward. | Physical biometrics, physical-device credential cancellation/failure, grace expiry, process-death and repeated lifecycle races, app-switcher privacy snapshots and rotation during authentication. The protected authentication screenshot was intentionally black, not a rendering failure. |
| MOB-05, MOB-06 | Shared SSH/SFTP/tunnel regression suites; Android Keystore encrypt/read/update/delete and ciphertext-tamper tests. A profile and device-local Ed25519 key were created through the Android UI, survived restart, authenticated to an isolated OpenSSH peer after fingerprint review, and completed a shell `printf` round trip. SFTP listed the owned fixture directory and downloaded Markdown byte-for-byte. The GitHub device-code request completed over Android TLS without account authorization. | Native SFTP upload/conflict/cancel, real-service Dev Tunnel account authorization/discovery/relay/recovery, offline/revoked credentials, hardware-backed key invalidation and physical-device lifecycle qualification. Device-code initiation does not qualify authenticated tunnel connections; packaged verifier/Kotlin class checks alone are not TLS service evidence. |
| MOB-07 | Shared bounded dictation/review/cancellation tests; Android 12+ on-device-only service adapter, with no network fallback. On the emulator, denying RECORD_AUDIO produced the Failed panel (“Dictation unavailable”), stated that on-device speech was unavailable/interrupted and that no cloud fallback was used, and did not crash. | A physical device with a downloaded local speech model, airplane-mode speech, permission grant, Stop/final-result timeout, interruption/lock/background and actual reviewed insertion. The denied-permission path does not qualify audio capture; the on-device recognizer and level meter were not exercised. The final “Edit text manually” control was clipped by the keyboard in the Failed panel. A host probe with Android-like safe-area insets reproduced the shared fixed-height panel overflow, but not the terminal-background overlap seen on-device; the latter remains unresolved. |
| MOB-08 | Private import/publication tests cover Unicode, stale-save refusal, size/root limits, symlink replacement, bounded events and shared writer admission. JNI instrumentation rejects ungranted file-URI results. The real Android picker imported byte-exact owned Markdown with its sanitized name/type; edits saved to the private copy, the provider original remained byte-identical, and the saved copy reopened after cold launch with its edits and rendered preview. Cancelling the native source chooser allowed a subsequent import. | System-picker cancellation/provider errors, local SFTP exclusion, storage exhaustion and dirty-close/focus/IME on physical devices. Imported copies never overwrite provider originals; native selection must supply a content-provider URI, not an ungranted filesystem path. |
| MOB-09 | Emulator app-lock flow covered cold-launch credential UI, cancel/retry, device-passcode-only unlock, device-lock relock, “Immediately” app-switch relock, Home prompt retirement, one fresh relaunch prompt, and authenticated disable/cancel behavior. Host regressions cover request-token-bound stale replies and cancellation. | Physical biometrics, API 29 credential behavior, rapid lifecycle races, physical app-switcher snapshots/compositor timing, and lock behavior with active/parked tunnel identity remain unqualified. |
| MOB-10 | `accesskit_android` tree on the decor-view host. All three shared Maestro flows (`scripts/run-mobile-ui-flows.py --platform android`) pass on an Android 14 (API 34) ARM64 Pixel 7 emulator: navigation, profile-form typing, and terminal menu/typing. | TalkBack swipe/double-tap navigation and typing, explore-by-touch (hover reaches `NativeActivity`, not the host view, and is a known gap), switch access, privacy-shield concealment and physical devices. |
| PLAY-01 | The Android Play release workflow (ADR 0083) builds the unsigned multi-ABI AAB without secrets; a separate protected job signs it and can opt in to Internal-track upload over keyless Workload Identity Federation after the manual first upload. Packaging, signing and uploader unit tests and the `android.yml` `play-bundle` job check the path with a disposable key. | A tester account installs an Internal testing build from Google Play on a physical arm64 device, the Play-signed app launches, shows the release versionName, opens a live SSH session, and upgrades over the previous Internal build without losing profiles. Play pre-launch report and Data safety review are owner gates; Closed testing and production promotion stay manual. |

Development evidence is retained under `target/android/`, `target/android-smoke/`
and the local `target/android-*.png` captures; these are not committed release
artifacts. The APK receipt identifies its source revision and dirty status.
The separate test APK contains no production test entry points and refuses
personal devices. Run it only with an explicitly selected isolated emulator:
`python3 scripts/smoke-android.py --serial <serial>`.
The optional POSIX runner aggregates it when
`FESTERM_ANDROID_EMULATOR_SERIAL` is set. Android CI cross-builds both ABIs and
publishes development APKs; emulator execution and owner visual acceptance
remain separate gates. Required desktop CI is unchanged. Pinned JVM dependency
cache integrity, HTTP 429 Retry-After/backoff, attempt/budget refusal and finite
error summaries have mocked packaging tests. These do not identify an actual
provider's historical 429 response headers or qualify native application behavior.

## iOS Phase 1 feasibility (ADR 0042)

The isolated spike is implemented for review. The following evidence is
**manual pending**, not passed by portable tests or a linked Simulator app.
Record OS/SDK, device, orientation, scale and commit with each result; fixture
content is repository-owned. Physical-device runs require a provisioned build.
The persistent-keyboard, arrow and pinch input probes plus offline Files and
Markdown workflow previews are included in this host. Live mobile product work
remains blocked on this gate and a hosting go/no-go decision.

| ID | Environment / scenario | Acceptance / evidence |
| --- | --- | --- |
| MOB-01 | iPhone and iPad Simulator plus physical iOS device; cold launch, portrait/landscape, safe areas, touch selection/scrolling and software-keyboard feasibility | ANSI/Unicode/emoji fixture paints and resizes; no clipped/inaccessible controls or stale grid; record touch/keyboard gaps explicitly and assess whether public hosting APIs suffice. Visual/usability evidence required. |
| MOB-09 | Provisioned physical iPhone with passcode and enrolled Face ID; app lock enabled; retain an owned active and parked Dev Tunnel | **Pending, not passed by portable tests/builds/captures.** Exercise automatic foreground Face ID success, failure, cancellation, unavailable/locked-out biometrics and explicit system device passcode; missing/delayed completion followed by both retry actions; rapid repeated app switches, phone lock/unlock, return from system prompts, cold launch and every grace preference. No force quit, automatic prompt loop, stale authorization or underlying-content flash. Buttons remain reachable in portrait/landscape and VoiceOver; app-switcher snapshot respects protection even with hide-preview off while locked. Verify native cover removal/compositor timing, not just egui counters. Healthy active/parked attachment/tab/client identity and terminal state remain unchanged by UI lock; separate host-health checks still gate input and no locked input is replayed. Record device/OS/SDK/commit and synthetic-content evidence. No installation/deployment authorized by the handoff. |
| MOB-10 | iPhone/iPad Simulator and physical devices with VoiceOver; Android emulator and physical device with TalkBack; app protection on and off | Run `scripts/run-mobile-ui-flows.py` on each platform (ADR 0075). With VoiceOver/TalkBack, swipe through Profiles, Sessions, Settings, the new-profile form and the terminal More menu: every control has a meaningful name, field captions are not announced separately, and menu items are reachable. Double-tap activates controls, and typing reaches the focused field. Password and passphrase fields announce only their names. Terminal rows are read line by line with protection off. With protection and "hide app-switcher preview" on, no terminal text is announced or appears in `maestro hierarchy`. Record device, OS, assistive-technology version and commit. |
| MOB-02 | iPhone/iPad portrait, landscape, Split View; built-in / Hold symbols / Shell row keyboards, IME, dictation, haptics, sound settings and hardware keyboard | Set each default, restart, then switch via the globe key (both directions) and the inline More keyboard list, confirming the pick persists across restart; on a terminal keyboard, confirm the globe is bottom-left beside #+= and visually centered, tap the utility-row ⊞ for F-keys and ABC to return, and confirm header, accessory row, Extended keys and keyboard colors match; no underlined ABC switch key or keyboard-button arrow. Confirm centered, expanded Space with normal thumb reach; utility-strip Hide/Show stays reachable in short views. Press callouts must appear above every app-owned key (including Ctrl/Shift, arrows, globe/hide, accessory row and F-keys), remain legible at edges, follow hold alternates, clear on release/cancel and never intercept touches. Verify exclusive native/custom handoff without flicker, duplicate commits, native keys underneath or leftover blank reservation; forms/auth still use native input. Spot-check Hold symbols against Gboard number-row hints (q→%, a→@, m→/, comma→`, period→?) and that #+= offers quotes, `~` and backslash. Test digits, Shift numbers/letters, synchronized Shift, Ctrl/Alt once, punctuation/symbols, local Ctrl+Shift+C/P and More → Paste/Extended keys. Hold alternates fire once at 400 ms without base on release; holding Backspace, Return, arrows, characters, Space, Tab and F-keys emits once, pauses ~500 ms, then repeats without catch-up; only Insert never repeats. Drag off, cancellation, second contact, focus/rotation/geometry changes, menus/forms/lock/tab/workspace/keyboard switches and suspension stop pending input/previews. Test the built-in microphone after switching back, including resulting terminal text; no remote microphone forwarding is promised. Toggle **Custom keyboard haptics** off/on and verify only app-owned keyboard presses produce feedback when enabled; with it enabled, verify iOS system haptic settings still control feedback. On a physical phone, also toggle Keyboard Feedback sound and Silent mode; custom key clicks must obey iOS settings. Native responder/hardware typing/deletion, complex IME, physical haptic behavior, physical typing, voice/audio, VoiceOver and Dynamic Type remain device acceptance gates. With simulated hardware keyboard disconnected, the built-in keyboard stays visible without idle/toolbar IME interruptions; geometry is measured. Terminal hold/drag helper retains bounded neutral/three-speed feedback and release-to-stop without mouse leakage; arrow/backspace glyphs remain legible. Counters match encoding with no duplicate/retained input; capture only fixture/content-free diagnostics. |
| MOB-03 | Background/foreground repeated ten times; on iOS with App Lock enabled, dismiss an alert and separately open and dismiss the app switcher without selecting another app; verify the unlock or main screen becomes visible without a tap; Simulator memory warning; real-device suspension; terminate and relaunch | No background draw/crash/spin, foreground surface repaints, counters advance once per transition, view-cache reset retains the grid/history and chosen text size, process death starts the fixture rather than claiming restoration. For Dev Tunnels verify healthy active/parked attachment reuse with one host ping and zero detach/attach, sign-in/discovery/setup flows; failed and blackholed hosts recover within the documented bounds to the same tab/client/durable generation without input replay. Repeat switches, close/disconnect during checks and late completion must not cause duplicate attachments. Physical iPhone/iPad app switching, longer suspension and Wi-Fi/cellular transitions remain unperformed for #496. Profile memory/CPU and record unsupported callbacks. |
| MOB-04 | iPhone/iPad portrait, landscape and Split View; pinch from rest and from a held arrow gesture; pinch at minimum/maximum text size | Only terminal text scales within 8–32 points; native keyboard/accessory controls remain stable; grid resizes coherently without losing the viewed content. Check precision/jitter with real fingers and immediate reversal at limits. Arrow helper/repeats stop when the second finger takes over; no mouse reports or text are emitted. Either finger lifting, a third contact, blur, rotation/keyboard geometry change and backgrounding cancel; remaining fingers cannot restart input until all lift. An already-started ordinary drag retains ownership; toolbar-origin touches do not pinch. Memory warning preserves text size; Reset fixture restores default. Portable arbitration/layout/bounds tests pass; native feel, visual stability and history anchoring remain manual pending. |
| MOB-05 | iPhone/iPad portrait, landscape and narrow Split View; switch Terminal/Files/README repeatedly; exercise both transfer directions, README collision choices, progress, Preview/Source/Contents and each heading | Keyboard dismisses outside Terminal and returns without a restart loop; terminal gestures cannot affect Files/README. No category loses in-memory state. Wide Files panes are horizontal; Compact panes are both visible with Remote on top and Local below, so upload moves up and download moves down; Minimal has a reachable pane toggle and transfer queue. Collision actions and progress are bounded and never claim real I/O. Markdown controls never collide, prose wraps, contents is reachable and heading activation changes the selected/visible section. Every screen says synthetic/offline. Record clipping, Dynamic Type and VoiceOver gaps; this does not accept live SSH/SFTP, credentials, file access, full tab lifecycle or restoration. |
| MOB-06 | Opt-in live-SSH build on iPhone/iPad Simulator and provisioned hardware; connect to an owned SSH fixture, review unknown/changed host keys, authenticate/retry/cancel, type Return/Delete/Esc/Tab/Ctrl-C/arrows, resize, run a remote TUI, disconnect/reconnect and suspend/resume | Native/live-service and Termius interaction comparison remain pending. Verify clear live/offline labeling and no terminal input while editing connection/auth fields. Unknown host needs approval before password; a changed in-memory pin has no low-friction accept. Test exact-once input and terminal replies, coalesced remote resize, bounded output under load, refusal notice without automatic command replay, cleared passwords/prompts after cancel/suspend and no stale-session output after replacement. Verify the terminal header holds horizontally scrolling session chips between Back and More (no title/subtitle or status row), each with a green/amber/red connection dot and a ring around the dot when a background tab has new output that clears on switching to it, the active chip scrolled into view, `All N` and `+` pinned, Files and the status text under More, a distinct header divider and inset terminal; for Dev Tunnels verify the chip shows the friendly profile name, never the raw tunnel ID; confirm the full-width recovery banner appears only when disconnected or taken over. Long-press a background chip: the Close confirmation appears without switching tabs, Cancel keeps it and Close session ends only that tab. In Sessions, swipe a row left, confirm vertical scrolling still works, tap the row to hide Close, then swipe again and tap Close. Headless regressions cover output/replies while Files/README is selected and one event budget across layout retries; a native-handle regression covers immediate cancellation and sensitive-state clearing without a UI frame, including after fixture reset. Verify these on actual suspension callbacks and under native load. On iOS, use Ask for password to enter a password on the system keyboard and reconnect after one rejected attempt. Use a password-only server and an OpenSSH/PAM server offering keyboard-interactive. Approve iOS paste permission and verify the same SSH session receives the paste. Switch apps briefly and verify the same process is available if its socket survived. After ending the remote connection while backgrounded, verify that explicit Connect creates a fresh plain shell. Backgrounding must clear an unfinished credential prompt. Dev Tunnels retain active/parked attachments and use an 8-second foreground host check before enabling input; Face ID/privacy must independently conceal content and block input until unlocked. Physical iPhone/iPad lock/unlock, enrolled Face ID, app-switcher snapshots, disabled recovery, unavailable host with live relay, expired authentication, changed identity, shell exit and takeover checks remain unperformed for #496; host tests do not establish native behavior. Paste/native selection handles remain #425 follow-up. Portable regressions and feature compilation/linking do not establish SSH/device usability. |
| MOB-11 | iOS/Android `host-clients`; controlled ordinary Files-enabled and Files-off hosts | From authenticated host inventory, open Files without creating/attaching a shell, with shell creation both ON and OFF. Confirm rooted browse/stat and bounded Markdown preview. With a new server, show its full physical root label and disable Up there while actual request paths remain virtual; an older server shows Shared folder. Unsupported entries must say Unavailable with a distinct neutral icon and no regular-file action; do not infer a symlink or follow it. A read-only grant disables Upload and remote writes; writable flows are covered under MOB-12. Download one owned public regular file into app Documents and observe byte progress; repeat with an existing destination, mid-transfer cancellation, account removal, lock and suspension. Confirm no corrupt final file, no deletion of replacement parents/partials, explicit truthful cleanup uncertainty, other terminal actors unchanged, and explicit fresh Reconnect without transfer replay. Missing/unsupported Files authority must remain separate from terminal availability. Restore owned preferences/data and close normally. Source tests cover the adapter, actual partial writes, account/lock fences and retained-identity adversarial cases; ordinary Android components are accepted below. The scoped Simulator and emulator cases below cover positive macOS locations and links. Corrected iOS same-host Start recovery passed. Android Windows92 failed-Start recovery is separately accepted; remaining lifecycle delivery is listed below. MOB-12 tracks upload/mkdir. |
| MOB-12 | iOS/Android `host-clients`; controlled writable/read-only Files hosts and owned Documents files | Confirm Upload and New remote folder are disabled for a read-only grant. On a writable host, upload one regular file with live byte progress; exercise Skip, Keep Both and a fresh reviewed Replace while independently checking originals/finals. Change a queued source name/size or retire its account and require refusal without unadmitted bytes. Cancel active work and retain truthful uncertainty/cleanup status. At 360/375-point widths, focus Folder name with the software keyboard visible and verify the full typed name plus Create/Cancel remain above it; Cancel must keep the directory unchanged. Create Unicode/spaced local and remote folders, reject separators/oversize names and handle existing names without replacement. Reconnect must use fresh authority and an empty queue; source files, other sessions and configured grants remain preserved. Ordinary Android components are accepted below; the remaining native scenarios stay pending. Framed queue and source/UI tests remain implementation evidence. Saved Files profiles and mobile reviewed Delete are covered under MOB-13; a durable mobile recovery ledger remains outside this tranche. |
| MOB-13 | iOS/Android `host-clients`; controlled Files host with separate Delete ON/OFF, original account and owned files/empty folders | Verify the narrow Files selector is fully visible and the header uses the chosen host or typed name. At 360/375-point widths and phone height, Save/Edit is in More, each pane has a 44-point New folder icon, Upload/Download share one row and several complete file rows remain visible within normal insets. Existing profile and keyboard-safe forms must remain reachable on shorter screens. Unknown selected-file sizes must not claim zero bytes. Save a Files destination, restart and open it with fresh authority; edit/remove the shortcut without a shell action. Sign out and require inert original-account guidance; restore the same account and reject changed host/key/installation/principal. Confirm old clients refuse the version-2 store without rewriting it. Remote Delete OFF offers no remote deletion action; Delete ON reviews up to eight owned remote files/empty folders, Cancel then independently verify preservation, and separately Confirm. Local Delete independence from remote write/Delete OFF is classified as automated: the actual shared widget, real worker and independent Documents owner cover the OFF flags with no remote mutation RPC. The scoped iOS Simulator/Linux RO107 run below also verified Local Delete with both remote flags off. A separate Android/Linux OFF-grant component verifies the controls, download and Local Delete; wider native cases remain pending. Native failed refresh, stale side/selection/location/account, child insertion, Save overlap and unsafe capture restoration must still refuse honestly without replay or unrelated loss. For both Remote and Local, replace a selected file with an empty folder before review and require its freshly reviewed current kind in confirmation, not the cached listing kind. Files show the reviewed size, or an explicit unknown size. Changes after review must refuse. Recovery locations must disappear after later authority retirement while counts remain. Local root says Documents and folder labels mask controls without changing real paths. Scoped iOS Local Delete file/empty-folder Cancel and fresh Confirm are accepted in [the attributed Local Delete record](../validation/dev-tunnels/mobile-files-ios-local-delete-native.json); broader native cases remain pending. Change selection/location or retire the account while reviewing and require no stale mutation. Suppress a mutation result and distinguish confirmed, unknown and untouched entries with no replay; preserve the result after connection failure. Keep unrelated actors/grants/data, use normal cleanup. Ordinary Android foreground components are accepted below; the pinned private-SDK iOS browse/default-profile/upload/preview/regular-file remote Delete components are recorded in [the scoped iOS record](../validation/dev-tunnels/mobile-files-ios-native-components.json). Reuse accepted ordinary and process-restart components at their attributed scope; the current evidence disposition and remaining native gates are listed below. |
| MOB-14 | Physical iOS 26+ (owner phone reports 27.2.1), older-iOS finite fallback, owned Android API29+/35+ device/emulator; controlled SFTP and supporting HOST | Verify background transfers default on and an explicit opt-out survives restart. For eligible idle HOST Files views opened from discovery and from a saved profile, verify a brief app switch retains the same channel/folders after validation, admits no requests while inactive, and repeated inactivity does not extend the eight-second/AppLock grace; expiration and actual lock retain pinned reconnect. This new socket-retention path still requires native qualification. In one owned batch, test upload/download progress while switching apps, native Cancel, device/AppLock loss, network loss/return, process termination and foreground recovery, and closing/reopening Files. Verify data hashes, native time acquisition before I/O, one current attempt, original pins/scope/prepared-root and local root/source/parent checks, strict no-clobber, bounded retries, private recorded stage cleanup, sticky lost publication ack, corrupt storage refusal and sign-out revocation. Explicit iOS transfer may use continued processing; automatic cold recovery must use finite time. Exercise Android notification denial/availability, timeout and START_NOT_STICKY without force-stop bypass. Keep preview/browse/Delete/mkdir/shell privacy behavior separate. Package/Simulator/unit passes do not qualify physical iOS background execution. |
| MOB-15 | Physical iPhone with an already-adopted supporting HOST shell; separate real transfer optional | With app lock set to Immediately, require no retained shell grant even before the first frame. Tighten policy while an episode is active and require immediate retirement; failed settings saves or pending authentication cannot relax its budget. Capture the client connection/channel identity as well as server daemon generation. Switch apps for 5–15 seconds and return: original channel should remain if the finite grant survived. Repeat beyond 30 seconds and with earlier OS expiry; require cancellation without a UI frame and exact-session recovery without input replay or Create/Ensure/End. Duplicate inactive/background callbacks cannot extend the deadline. Test multiple established tabs, connecting tabs, pending input/resize, saturated output queues, app/device lock, sign-out, Close and rapid return/background transitions; stale callbacks must not affect a later episode. Files/real transfer completion or expiry cannot prolong or authorize shell grace. Record CPU/network/wakeups and battery observations. UIKit runtime is best effort, not guaranteed 30 seconds or established App Store eligibility; unsupported platforms retain immediate retirement. Before/after each episode capture Settings About shell-grace policy/latest/previous and Current HOST attachment: compare process-local attachment numbers and resumed mask, first stop source and elapsed milliseconds. Distinguish local_deadline from os_expiration/protected_data_loss; no runtime request is made for policy_zero/no_established_attachment. These bounded snapshots are not CPU/network/wakeup measurements or daemon-generation proof, and reset on process restart. All physical-device observations remain pending for ADR0092; no physical iPhone was available for the current preparation. |

The owner subsequently confirmed system Cancel, lock/unlock recovery and manual
reopening after process loss on TestFlight0.17.33(2611300315), and confirmed old
cancelled rows clear while the completed file remains. Those recovery checks
restarted at byte zero. The owner now requires true byte-offset download Resume
in item26 before closeout. The new implementation must retain the exact synced
partial and committed prefix, verify local and fresh remote bytes, then append
from a nonzero offset with progress retained. Changed source/stage/root and
uncertain publication must refuse without resetting to zero. Use a nonrepeating
owned fixture and correlate the durable cursor, retained inode, first suffix
request/write, completed bytes/hash and custody settlement. Verify current
native iOS lock/Resume and Android HOST/SFTP interruption/reopen separately;
earlier restart-only passes do not qualify the new offset path. Uploads and
legacy jobs without a safe byte checkpoint must visibly say Restart transfer.

Android source `61169b58` passed separate SFTP and signed Linux HOST33
process-loss checks with a nonrepeating 256 MiB fixture. Each stopped after a
durable 1,114,112-byte prefix, recovered in attempt two using the same private
inode, completed with the expected SHA-256, and settled custody. The HOST pair
uses the older server's prefix-read fallback; it does not qualify the new
negotiated server digest. Earlier job fields and recipes were preserved.
On 30 November the owner confirmed TestFlight 0.17.33(2611300609) resumes from
the saved byte count after lock/unlock and finishes. This is a user-reported
physical iPhone observation; the exact offset and final hash were not independently
captured. Item26 is accepted at this composed scope, with six green workflows
on134d7fef and the identical merged46bd9497 tree. Official release qualification
remains separate. Detailed attribution is in the scoped HOST background
components record below.

MOB-14 has [scoped Android SFTP components](../validation/dev-tunnels/mobile-background-transfer-native-components.json):
background upload/download with matching hashes, warm Activity recreation,
manual foreground recovery after process termination, verified Cancel/lock
cleanup, shared Resume from Files, and retry after an owned server transfer
channel closes. A separate pinned batch exercised the real notification Cancel
action and Android's OS timeout callback with an explicitly approved temporary
timeout; original permission flags and timeout settings were restored. Preserve
the first startup and cleanup failures and the resource-aborted component at
their recorded source. Full device network outage and uniform client/server
background cross-products are not claimed. A separate [Android-to-Linux HOST batch](../validation/dev-tunnels/mobile-background-host-native-components.json)
passed immediate Home, background progress beyond 16 MiB/30 seconds, a 256 MiB
download and a fully background 32 MiB upload with matching hashes. Returning
during the download failed to reopen Files, while the transfer continued.
Manual reconnect after completion reopened at the root and lost the prior
folder. Preserve those failures; the subsequent opening retry and retained
folder/queue corrections require a fresh native check. A later client32 batch
confirmed manual restoration of both folders and active HOST Cancel with stage
cleanup, but brief return still closed Files and a longer return timed out while
the independent job streamed. The new focus/native-foreground ordering fix
has a scoped client2ee/older HOST31 native pass for a two-second return with
both folders and no reconnect UI, plus direct paused Resume controls. Profiles
matched entry/R8 exactly; the journal comparison was not captured at its actual
path. The normal signed Linux31→32 GUI update separately passed and preserved
all original actors/settings. Fresh pair/throughput and active-return evidence
remains required. Preserve the first failures. Earlier physical iOS attempts lacked completed
background execution. The owner reported background byte progress
and the iOS continued-processing indicator on 0.17.32 (2611292247), followed by
"Background time ended" and confusing recovery screens. This qualifies neither
completion nor usable Resume. Background-only Files → Transfers now opens the
durable queue directly, with newest jobs first and Resume/Cancel on each paused
row; rejected Resume remains visible in that sheet. Mixed foreground/background
queues retain the explicit Transfer queue action. Verify those routes after a
failed Files reconnect as well as while browsing; preserve uncertain older jobs.
On build 2611300011, the owner confirmed Resume starts bytes and remains visible,
but the transfer again paused for background time. Its 64 MiB row remained
indeterminate, exposing the omitted vetted-size progress flow. The client now
reports validated totals before bytes, uses real native fractions and distinct
finite/continued expiration explanations, and acknowledges iOS request
invocation before returning from the foreground action (without waiting for a grant). Verify a new transfer's
filled bar and rounded binary values, immediate Home, completion or an accurately
explained pause, then explicit Resume/Cancel. The later build2611300119 owner result below establishes scoped completion;
prior partial progress and Resume visibility alone do not.

The next Android866/current signed HOST32 batch confirmed immediate Home,
same-partial background growth, automatic restoration of both folders after a
9.5-second switch while the job streamed, and a proportional filled bar with
rounded binary sizes. Full completion failed: the partial stalled at 98.6 MiB,
then the job paused with its private stage removed. One explicit reconnect and
fresh discovery both denied. The Linux HOST retained its process, policy and
Listening state; its native GNOME credential service separately asserted,
core-dumped and restarted during the failure interval, then reported its login
collection locked. Do not claim completed throughput or a proved cause of the
credential daemon crash. Source inspection found two new encrypted Secret
Service sessions per protected policy read; the correction retains one encrypted
noninteractive session and avoids constructing an unused interactive backend in
the HOST policy path. Exact current-item/native anchor and protected-policy
checks remain per operation, with no cached secret or authority result. Native
completion and active Cancel were still open for that failed cohort; the later
Android701/HOST33 batch below supplies those corrected-host components. All earlier
jobs/profiles and original actors were preserved, and the owned emulator closed
with all VMs restored. See the attributed current-pair component record.

The corrected Android701/signed Linux HOST33 batch passed the full 256 MiB
hash on its first attempt, with Download→Home in 0.146s, exact private-stage
growth while Launcher was foreground, and automatic restoration of both folders
after a 9.503s app switch while the same job streamed. Rounded MiB labels and
proportional fill were visible. Completion was observed at 137.169–141.394s,
about 1.81–1.87 MiB/s for this one lab run; it was not entirely on Home and is
not a general performance guarantee. Separate active Cancel removed an actual
25.4 MiB partial within observed 0.963s, settled custody, left no final and
stopped the service. Fresh foreground also automatically reconciled one older
Cancelled row whose registered partial was already absent, preserving the other
14 old rows and all profiles. HOST and credential-provider process identities
remained unchanged, Login stayed unlocked and no restart occurred. Original
actors/settings/fixtures were preserved, the emulator closed, all VM states
restored and the lab lock released. These passes retain source701/HOST863
attribution; the cleanup Clear-status/snapshot and stale foreground-admission
review corrections are separate and require fresh regression checks.

On TestFlight 0.17.32 (2611300119), the owner confirmed the complete 64 MiB
download finished while staying in another app. This is a physical iPhone
background-completion pass; the owner reports improved but still slow speed,
without a measured rate or elapsed time. It does not establish a hash, system
Cancel, native cleanup of older jobs or new server throughput. The owner also
reported two older cancelled download records that Clear finished could not
remove because cleanup uncertainty remained latched. Automatic foreground local
reconciliation now handles recorded, missing and no-stage legacy cases with
original-folder identity/absence proof, no host connection, and brief status.
Verify those old rows clear after updating while preserving completed downloads
and unrelated files. This owner-phone cleanup check remains pending.

The first owner-phone large-file attempt had Background transfers off: the
64 MiB foreground download was refused while the small README downloaded.
Its generic destination error exposed a separate background-adapter defect:
checkpointed HOST downloads also inherited the foreground 16 MiB and aggregate
30-second limits. A deterministic streamed regression now crosses both limits,
with exact published bytes and journal events; new native qualification is still
required after this correction. Foreground oversize refusal now explains the
limit and the background/reopen path. The owner subsequently requested default-on background transfers with an opt-out; new defaults preserve explicit saved opt-outs.

MOB-11–13 current disposition: reuse the attributed [iOS](../validation/dev-tunnels/mobile-files-ios-native-components.json)
and [Android](../validation/dev-tunnels/mobile-files-android-native-components.json)
components, including restart, collisions, active Home/return retirement and
explicit Reconnect. Supported mkdir/layout, actual UIKit Save and Android lock
callback evidence compose with the existing production-path guard, identity,
stale-review and uncertainty tests, preserving each proof's recorded scope.
The [current scoped record](../validation/dev-tunnels/files-native-boundary-recovery-components.json)
adds actual Windows backend CI refusal and cleanup for AF_UNIX, ReFS and an
NTFS-mounted folder, plus the user's recovered iPhone Files opening and one
post-lock Reconnect pass. These do not imply deployed Windows GUI/mobile or
uniform combined-release qualification. On 29 November 2026 the owner accepted
item 25 using the existing attributed components: the following native checks
are deferred and do not block that scope. Neither check is relabelled as passed;
physical-phone checks are not currently required for this closeout.

- Direct iOS Linux/Windows Create and duplicate refusal remain UNOBSERVED. The
  same-data d596 Simulator attempt reached Linux Files Ready, but its one name
  entry failed with XCTest NoKeyboardFocus before Create; Windows creation was
  not attempted. Physical-iPhone/macOS creation is separately accepted. Neither
  a product focus cause nor a harness-only cause is established.
- The named Linux same-inode/different-mount-ID whole case remains partial, with
  failed normal restoration and safety-blocked continuation; no retry or
  transfer is authorized. Its accepted narrower predicate evidence is separate.
  The whole case stays open under #938 as non-blocking follow-up validation.

A later same-installed d596/R9 attempt opened ordinary Files on both Linux119
and Windows96 and accepted one folder-field tap per host. Neither displayed
software keys, so no name, Create or duplicate request was sent; both forms
cancelled and Files closed normally. This supports the deferred classification,
not a native creation pass. The attributed record retains the original Mac
after-check mismatch and the later independent preservation confirmation.

Retained history: the iPhone previously reported UnexpectedEof and both recovery
choices failed after more than 60 seconds. Normal same-identity HOST29 recovery
later restored opening and the reported lock/Reconnect workflow; the original
cause and permanent cure remain unproved. Actual pool occupancy was not measured.
The earlier dedicated Windows cohort lacked the required socket fixture and
ReFS volume; those attempts stay UNOBSERVED rather than inheriting the later CI
backend pass. Historical cells and combined-release limits remain unchanged.

DTFILES-01/03 and MOB-11 opening diagnostics are automated at source level:
`host_files_share_two_stream_slots_across_authenticated_connections` checks the
actual authenticated third opening's framed Busy refusal;
`rooted_host_busy_opening_refuses_revoked_disclosure_without_releasing_slots` and
`rooted_host_busy_disclosure_retains_aggregate_charge_after_timeout_or_abort`
cover fresh disclosure, unchanged stream capacity and real native-job ownership.
`host_opening_eof_before_description_keeps_the_receiving_phase` and
`host_opening_eof_after_validated_open_keeps_the_ready_phase` distinguish the two
receiving boundaries without changing cancellation or error recovery. These
regressions do not establish the historical phone failure cause or qualify the
two deferred native checks above. Item 25 closes by the owner's scoped acceptance,
not by inferring new test results.

[Native second-account delivery](../validation/dev-tunnels/mobile-account-signout-reauth-native-components.json)
qualifies iOS sign-in/sign-out/re-authentication and a composed Android R5 first
cycle plus R6 qualified second callback/final sign-out, with originals and
resources preserved. The record retains actual development build attribution.
Earlier iOS R7/Android R3 failures and the
R5 second-begin Network failure remain unchanged; later success does not prove
their cause. R6 first-callback metadata is not qualified, so no two-full-cycle
R6 claim is made. No physical-device or combined-release acceptance is added.

Mac31 update/advisory visuals, Windows NTFS held-parent/UI cleanup, corrected
Unavailable presentation, policy preservation and old-helper/floor refusal are
accepted components. Actual Linux procfs refusal before data opening composes
with supported-positive reads; it is not the blocked mount-identity case.

DTFILES-01/02 unavailable entries: the framed tagged-directory regression
`desktop_files_start_directory_snapshot_errors_sanitize_details` now feeds an
actual server Unsupported row through the shared endpoint into the rendered
Desktop manager. It requires Unavailable, disabled Download, no open/preview or
queue command through ordinary selection and central mixed-batch admission,
while a regular file and generic SFTP Other preserve their existing actions.
Native Windows observation before this correction showed an inert outside-root
junction row with Download enabled; no transfer was clicked and no disclosure
was established. Corrected native visuals remain pending a new client build.

DTFILES-01/02 diagnostics: browsing metadata Stat, directory Open, page Read
and Close failures
retain the first content-free channel, stage and typed error before later tab
cancellation. Authenticated Stat and Open missing-folder navigation remains recoverable and
does not occupy that first-failure record. Later recorded typed result and
cleanup uncertainty retain independent safety notices even after an earlier
browsing refusal; neither notice replaces the immutable first diagnostic.
Existing DeleteOutcome and final cleanup reporters retain their separate paths.
Duplex regressions distinguish a
host Denied reply from transport EOF and preserve the existing Close-failure
retirement policy. This diagnostic coverage does not establish the cause of
[the Linux GUI3eb / Windows96 folder-opening failure](https://github.com/fes/fesTerm/issues/968)
or qualify a native repair. In that separately observed case, client source
`3eb9b4ca` against HOST source `2ecf0cd7`, Windows runtime96/native83, showed the
root connected at 06:13:35 UTC and failed opening one owned folder at 06:13:45.
A fresh explicit reconnect separately reported UnexpectedEof at 06:15:05;
both causes remain unclassified. The planned reviewed-parent pin case was not
reached and remains untested. Normal client exit, exact operator fixture cleanup
and all three host preservation checks closed; operator cleanup is not product
Delete credit. The duplex regression reproduces diagnostic loss only.

MOB-12 folder keyboard feedback: if a native keyboard-mode request fails, the
current focused New folder field shows concise recovery guidance alongside any
folder-operation error. The callback-result/widget regression automates current
field binding, success/context clearing, stale terminal-notice exclusion and no
Create. Actual native refusal feedback, other Files forms and the Simulator's
XCTest focus failure remain separately unqualified. The same-data d596 check
reached Linux Files and its intended parent but name entry failed once; no
Create ran and Windows creation was not attempted. This is not a product
folder-creation failure or a keyboard-focus cure claim.

MOB-11 reconnect after lock: open Files, lock for 15 seconds, unlock and return.
Reconnect must reopen the same destination with fresh authority and an empty
transfer queue. A refused attempt must show its error in Files, keep Reconnect
available and preserve any uncertain deletion result.
The original connection warning, including uncertain file publication or
cleanup, must remain visible alongside the refusal. Changed or removed saved
destinations must refuse without opening a connection. Widget and lifecycle
regressions cover error visibility and fresh foreground admission; the reported
physical-iPhone reconnect failure remains under investigation.
Opening failures must retain both their stage (browsing or transfer connection)
and their safe underlying cause. Distinguish connection limits, host refusal,
closed streams and protocol errors without exposing remote recovery paths.

MOB-11–13 failed Refresh: hold an owned folder outside its original name and
refresh that pane. Require the visible error, no stale selectable rows, and
unavailable Preview, Download and remote mutation actions. The other pane keeps
its current listing and controls. Use Up to get a fresh parent listing. The
rendered regression covers this transition.

In MOB-11–13, private iOS Simulator SDK `30890c49` kept a selectable Remote
row after a failed Refresh on Linux117 and enabled Download when selected.
Private SDK `e4d2d682` showed **Not found**, zero Remote rows, and disabled
Download and Remote New folder in the same case. Local selection and Delete
review remained usable through Cancel, and Up restored the parent listing.
One explicit read-only Retry recovered an initial host Busy of unknown cause.
All original data was preserved and the exact test fixture was removed. This
qualifies the pinned Simulator/Linux case. Physical-device, release and wider
native coverage remain pending.
[Scoped iOS Simulator record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

For MOB-12–13, private iOS Simulator SDK `e4d2d682` held open a Remote
Delete review for an original 83-byte file. Normal Linux Disable retired
runtime 117 and the review. Normal Enable started runtime 119 with the
same singleton root, Start, and full settings. Explicit Reconnect opened
the configured root on the same host with no old review and an empty
Transfers sheet. The reviewed file and original data were preserved.
The first GUI binding refusal was retained and corrected before GUI input.
A separate field focus after Reconnect showed the software keyboard and
accepted `ftqx` by visible key taps. Cancel dismissed the form without
Create. These observations cover the pinned Simulator/Linux case.
[Scoped iOS Simulator record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

During MOB-11, the 0.17.30 iOS Simulator app aborted on an unavailable Start.
The private corrected SDK at `e5142f2b` stayed alive, showed the unavailable
Start error and used **Choose location** to open B on the same macOS host.
The original Start folder was restored. The corrected SDK also passed an
explicit Linux105 83-byte Download and reviewed deletion of only its local
copy. [Scoped iOS Simulator record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

On macOS HOST30, the pinned 0.17.30 Android and iOS development builds passed
positive Start, the allowed-root Up boundary, the A/B chooser and actual
reads through approved absolute aliases with alias mutations unavailable.
Separate iOS Mac59 runs covered active Cancel and Home/return with link
retirement, no partial or final publication, and explicit Reconnect. Reviewed
Delete of the operator-seeded empty remote folder passed. Native folder
typing and creation, physical TestFlight confirmation, background completion
and the remaining crosscutting cases stay open.

MOB-11/12/13: [Pinned Android ordinary Files
components](../validation/dev-tunnels/mobile-files-android-native-components.json)
qualify discovery without a new shell, named Files profile save/fresh reopening, mkdir,
524288-byte exact-hash upload, Markdown preview, exact-hash download and reviewed
file/empty-folder Delete Cancel/fresh Confirm against Linux, Windows and Mac. Original
app metadata/source fixtures and server actors/catalog/root/grants were preserved, and
owned remote targets/profiles were removed. Linux composes ee14929e/20c7142; Windows
uses 20c7142; Mac uses d136872e, with HOST24/26 producers separately attributed. A
separate Linux active 16 MiB-upload Cancel and same-queue download passed; Mac API37
system KEYCODE_BACK hid Gboard without losing the form, and idle Back/launcher return
retained the same process and responsive navigation. See the scoped follow-ups below
for Android Download retirement, Download and Upload choices, and Files-profile
restart. Legacy Back, terminal Escape count, wider conflict cases and live
retirement stay open. Three iOS Files pairs and
combined-release qualification remain pending. Earlier emulator unresponsiveness/splash
causes remain unknown. Keep the remaining scenario checks above.

A separate corrected API37 Android APK at `e5142f2b` passed one Linux105
active Download retirement. During Home, the observed 131072-byte partial
and final output were both absent. The same process returned to a
closed-connection message, and explicit Reconnect listed the configured
root. Back stopped the Activity. A separate final observation verified
emulator and resource drain after the immediate check failed. Wider
background behavior remains pending.
[Android component record](../validation/dev-tunnels/mobile-files-android-native-components.json)

MOB-11 Android Linux105 Download choices passed on the `30890c49` development
APK with Write and Delete on. **Skip file** preserved the 13-byte local
original. **Keep both** published a distinct 31-byte copy. A fresh
**Replace local file** review and confirmation published the exact source
at the original name and preserved the copy. The comparison showed
**ON THIS DEVICE**. Independent hashes and cleanup covered both owned
local outputs and the remote source. Native read-only host, TestFlight,
and other providers remain pending. The iOS result below is separately attributed.
[Android component record](../validation/dev-tunnels/mobile-files-android-native-components.json)

MOB-11 iOS Simulator Linux105 Download choices separately passed on private
SDK `3d25f8c6`, source `30890c49`/tree `f5b77f40`, executable `4923bb0a`,
against HOST 0.17.30 native96/runtime105 with Write and Delete on. Three fresh
choices showed **Skipped**, **Done** and **Done**: Skip preserved the 13-byte
original; Keep both published a distinct 31-byte copy; after a private host
backup, fresh Replace published a new 31-byte target identity and preserved
the copy. Full identities and hashes verified both outputs against the source.
Normal Local Delete removed only those two outputs; after Simulator drain,
exact cleanup removed only the owned remote source. Original app data,
Documents, retained preview and host journals were preserved; fixture and
resume debt were zero. Original owner exit 1 and the first Mac post-resume
guard failure remain recorded separately from the later settled three-host
guard pass; the first failure's cause is unproven. Earlier helper/operator
refusals do not establish a product defect. Physical devices, TestFlight,
native read-only HOST, persisted profile rename and whole mobile/release
qualification remain pending. The iOS Upload result below is separately attributed.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-12 Android Linux105 Upload choices passed on the `f4b45db6` development
APK. **Skip file** preserved the 13-byte original. **Keep both** added one
distinct 31-byte copy. A fresh **Replace remote file** review and confirmation
published the exact 31-byte source at the original name while preserving the
kept copy. Independent hashes, cleanup and resource drain were verified.
That APK displayed **ON THIS iPHONE** in the Android comparison. The later
Android Download result above records the corrected label. The iOS Upload
result below is separately attributed. For retained-source refusal, verify that mobile
Upload rows ask to select the changed or unavailable file again; technical
operation/path details belong in diagnostics. Confirm that cleanup failures and
unknown publication retain their distinct explanations. The concise copy needs
fresh native qualification on its changed source.
[Android component record](../validation/dev-tunnels/mobile-files-android-native-components.json)


MOB-12 iOS Simulator Linux105 Upload choices separately passed on private SDK
`3d25f8c6`, source `30890c49`/tree `f5b77f40`, executable `4923bb0a`.
Skip preserved the 13-byte remote original; Keep both published a distinct
31-byte copy. After an exclusive backup of the original, fresh **Replace
remote file** published a new 31-byte target and preserved the copy/source.
No second confirmation sheet appeared. Transfers showed **Done/Done/Skipped**.
Normal Local Delete removed only the owned source, and exact post-drain cleanup
removed only the two remote outputs. Original Documents, account/profile data,
preview and host journals were preserved.

The controller exited 1 when the first Windows post-resume check found a stopped
HOST. Corrected typed history records an account-renewal error before the
terminal transport error; its underlying cause remains unknown under #795.
A separate reviewed single start of the existing Windows task restored Listening
with a new HOST lifetime, preserving its settings, catalog, signed payload and
33 original protected actors. Original failures remain recorded; this is not a
renewal repair or preservation of the old HOST run. Fixture/resource/restoration
debt is zero. Physical devices, TestFlight, native read-only HOST, profile
restart/rename and whole-mobile/release qualification remain pending.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-12 Android Linux105 queued-source refusal separately passed on development
APK `60657878`, source `30890c49`/tree `f5b77f40`, against HOST 0.17.30
native96/runtime105. **Upload 2** admitted two owned 31-byte sources; the first
13-byte remote collision held the queue while the second source changed to
32 bytes at the same inode. One **Skip** left the first row **Skipped** and
the second **Failed** for source change. Strict observations preserved the
first 13-byte target and 83-byte preview, with no second output or partial.
Fresh normal Local Delete removed only the owned 31/32-byte sources; all
32 original private paths/content and zero Files profiles/five recipes were
preserved. Exact post-drain cleanup removed only the owned remote target;
all three original host guards passed and fixture/resume debt was zero.
Owner exit 1 and its immediate blank drain assertion remain recorded beside
emulator exit 0 and later positive whole-group/all-states, ports and transport
drain. Back was PAUSED and finishing false; Activity finish is not claimed.
The observed technical local-read/Documents prefix motivated the typed concise
copy above. This old APK does not qualify the new copy, which is verified
automatically only and still needs fresh native qualification; no whole-mobile
or release inheritance follows.
[Android component record](../validation/dev-tunnels/mobile-files-android-native-components.json)

MOB-12 iOS Simulator Linux105 separately passed queued-source refusal on
private SDK `3d25f8c6`, source `30890c49`/tree `f5b77f40`. **Upload 2**
admitted two owned 31-byte sources. The first source’s remote collision held
the queue while an operator changed the second source to 32 bytes at the same
inode. One **Skip file** left the first row **Skipped** and the changed second
row **Failed** with the SDK’s source-or-authority-change error. Independent
readback preserved the existing remote target and preview and found no second
output or partial. Normal Local Delete removed only the two owned sources,
and exact operator cleanup later removed the controlled remote target.
All sixteen bounded XCTest calls passed. The original resource owner exited
1 after a post-resume Mac assertion. The failing tuple was unavailable, so its
cause remains unknown. Separate settled process, port, Simulator, VM and
three-host checks verified resource drain and preservation, with zero fixture
or resource debt. The newer concise copy and wire-level absence of BeginUpload
remain outside this component, as do physical devices and release qualification.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-13 iOS Simulator Linux105 separately passed Local Delete fresh-kind review
on private SDK `3d25f8c6`, source `30890c49`/tree `f5b77f40`. With an owned
31-byte file still selected, an operator replaced it with an empty directory
at the same name without refreshing the listing. The fresh **This iPhone**
review showed **Empty folder**. One **Cancel** preserved the same directory,
and Confirm was never used. All nine bounded XCTest calls passed. Normal Files
close left no open work, both supervisors exited zero, and all three host
checks and resource drain passed. Exact operator cleanup restored the original
Documents map with zero fixture or resource debt. This qualifies Local review
and Cancel on the pinned Simulator build.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-11–13 iOS Simulator/Linux separately passed read-only controls on private
SDK `3d25f8c6` (`30890c49`) with HOST30/runtime107. Upload stayed disabled
with a Local file selected; remote folder creation was disabled and remote
Delete was absent with a remote file selected. One 83-byte download completed
and matched its expected hash. Fresh reviewed Local Delete removed only that
download while host Write/Delete remained off. All fifteen UI calls, original
data checks and resource closure passed. Separate Desktop restoration returned
the original permissions at109; its first Busy and same-epoch recovery are
recorded separately. These are pinned components, not current-release or
physical-device acceptance.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-13 Android Linux105 follow-ups used two development APKs. With
`f4b45db6`, Remote Delete showed **Empty folder** after a cached file had
been replaced before review, and Cancel preserved the directory. A separate
**File · 31 B** review followed by a replacement and one Confirm reported
zero removals and preserved both objects. With `e5142f2b`, one saved Files
profile reopened with fresh authority after a same-boot app process restart.
Separate offline Delete removed only that profile and preserved the five
original host-session recipes and account. The unsaved rename draft in that
cohort remains unqualified; the separate result below covers persisted rename.
Sign-out and wider stale-review and restart cases remain pending.
[Android component record](../validation/dev-tunnels/mobile-files-android-native-components.json)

MOB-13 Android Linux105 persisted offline Files-profile rename separately
passed on development APK `60657878`, source `30890c49`/tree `f5b77f40`.
After Save and normal Files close with no open work, trailing **Edit** →
rename → **Save only** persisted the name; reopening Edit showed it again.
Readbacks preserved the same UUID, creation timestamp and exact destination.
Normal **Delete profile** and fresh inline confirmation restored zero typed
Files profiles and the five original host-session recipes, full fields/order,
accounts, pending deletions, version and all 32 original private paths/content.
No process restart or reinstall occurred. Offline here means Files closed,
not networking disabled. Owner exit 1 and its immediate blank drain assertion
remain preserved; emulator exit 0 and separate settled observations verified
whole-group/ports/transport absence, all three original host guards and zero
profile, fixture and resume debt. Physical/TestFlight/iOS, wider restart and
whole-mobile/release qualification remain pending; Activity finish is not claimed.
[Android component record](../validation/dev-tunnels/mobile-files-android-native-components.json)

MOB-13 Android Linux105 separately passed the empty-folder post-review change
check on development APK `60657878`, source `30890c49`/tree `f5b77f40`.
A fresh Delete review showed one owned **Empty folder**. After a separately
approved 31-byte child insertion, one Confirm reported **0 of 1 removals
confirmed** and stopped deletion. Independent readback preserved the exact
folder and child. Normal Files close left no open work; original app data,
profiles, preview and host journals were preserved. After positive settled
drain, exact cleanup removed only the child and its now-empty owned folder.
Final original three-host guard comparisons passed with zero fixture/resume
debt. Owner exit 1, the immediate drain assertion and first post-resume Mac
guard failure remain recorded separately from the successful settled checks;
the first tuple and cause are unconfirmed. This qualifies only the pinned
Android/Linux component, not recursive deletion, iOS, physical devices,
TestFlight, the new source-change copy or whole-mobile/release acceptance.
[Android component record](../validation/dev-tunnels/mobile-files-android-native-components.json)

MOB-13 Android Windows92 separately passed unavailable-start recovery on
APK `60657878`, source `30890c49`/tree `f5b77f40`, against signed HOST 0.17.30
native83. Fresh opening listed the configured starting folder. After normal
Files close and no open work, an operator moved only the held starting folder
aside without overwrite. Fresh opening reported **Files starting folder
unavailable**, with **Reconnect** and **Choose location**, without a fallback
listing. Explicit location selection showed exactly two locations on the same
host; choosing the second displayed its full native path and listed its expected
folder and Markdown file. Normal close preceded exact restoration of the same
starting-directory identity and all nine fixture entries. All 32 original
private paths/content and zero Files profiles/five recipes were preserved.
Owner exit 1 and the immediate empty cleanup assertion remain recorded beside
emulator exit 0 and a separate positive settled whole-group/all-states,
ports/serial/Simulator/VM check. All three guest guards passed; physical and
resource debt is zero. A prior attempt stopped before suspension or emulator
launch because a one-object Mac expectation needed a one-row wrapper; the
unchanged comparator then passed all three actual projections and rejected
altered protected values. The normal Windows UI later restored the original
single-folder boundary and permissions at runtime94. It saved an explicit
root-default Start instead of the prior unset Start. The deployed build treats
these identically for this singleton; strict readback pinned the actual encoding.
This is not raw settings equality or equivalence after adding another root.
Physical devices, iOS inheritance, late first-listing races, wider identity and
authority changes, current-source concise-copy and whole-mobile/release
qualification remain pending.
[Android component record](../validation/dev-tunnels/mobile-files-android-native-components.json)

MOB-13 iOS Simulator Linux105 separately passed saved Files-profile process
restart on private SDK `3d25f8c6`, source `30890c49`/tree `f5b77f40`,
executable `4923bb0a`. Saving the suggested profile and closing Files left no
open work. One deliberate app restart preserved the store exactly; the saved
row then opened a fresh authenticated listing of the expected host folder.
The same profile identity and complete destination were preserved, with only
the normal last-used timestamp changing after reopening. Normal offline
Edit/Delete and fresh confirmation removed only the owned shortcut, restoring
zero typed Files profiles, five original host recipes, account, metadata and
Documents. No transfer or remote fixture was created. All thirteen bounded
XCTest calls and the controller passed; all three current host guards and
owned-resource drain passed with zero debt. The expired-frame gate refused
before any restart; a fresh capture/approval admitted the single actual restart.
OS restart, rename, sign-out/identity refusal, physical devices, TestFlight,
background completion and whole-mobile/release qualification remain pending.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-13 iOS Simulator Linux105 separately passed Local Delete refusal after
an empty-folder review on SDK `3d25f8c6`, source `30890c49`/tree `f5b77f40`.
After normal readiness and no open work, an operator created one owned Local
folder. Fresh **This iPhone** review showed only that **Empty folder**. One
31-byte child was inserted after review; without refreshing the sheet, one
Confirm reported **0 of 1 removals confirmed** and stopped, with no unknown
outcome. Independent readback preserved the folder, child and original entries.
All eleven existing bounded XCTest calls, owner and boot supervisor passed.
After normal Files close, positive whole-group/all-states drain, Simulator
shutdown, restored VM states and all three host guard comparisons, exact
operator cleanup removed only the child and now-empty test folder. Original
Documents, account, metadata and zero Files profiles/five recipes were restored
with zero fixture/resource debt. A first host-receipt-mode refusal preceded
any fixture intent; only that owned receipt mode was corrected before one
materially corrected seed. The original failure remains preserved; helper and
clock limits did not change. No successful product deletion, remote mutation,
remote-permission-OFF independence, folder typing, physical/TestFlight,
current-source concise-copy or whole-mobile/release acceptance is claimed.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-13 iOS Simulator/Linux109 separately passed Remote empty-folder Delete
on SDK `30890c49` with native HOST30. Cancel preserved one operator-created
empty folder; a fresh review and Confirm removed only that same folder.
Independent readback preserved the original parent, preview and host journals.
All twelve bounded XCTest calls passed. Original client data and all three host
baselines were preserved; normal shutdown and resource cleanup completed with
zero debt. This qualifies deletion, not product folder creation, typing,
physical-device/TestFlight or combined-release acceptance.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-11–13 iOS Simulator/Windows96 separately passed two scoped cases on private
SDK `30890c49` with native HOST30. Remote empty-folder Delete Cancel preserved an
operator-created folder; fresh review and Confirm removed only that folder.
An owned 16 MiB Upload showed 1.2/16.8 MB before Cancel and retained a Cancelled row,
with no remote publication or extra root entry. A fresh 31-byte Upload then
reached Done with an exact hash on the same queue and connection, without reconnect.
Reviewed remote Delete removed only that target. Separate normal Local Delete
cleanup restored all nine original Documents entries, metadata, zero Files profiles
and five recipes. Both owners retained exit 1: first for known cleanup deferred at
the caller cutoff, then for a Mac Starting check. Separate resource closure and a
later same-identity full Mac comparison established final preservation and zero debt.
These are not folder-creation, physical/TestFlight, current-source or release passes.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-13 iOS Simulator Local reviewed-parent Delete passed on pinned SDK `30890c49`
with Linux HOST30/113. A fresh review showed an owned 29-byte canary; the retained
sheet survived an operator replacement of its parent with a separate owned parent
and a different 32-byte canary at the same name. One Confirm stopped with zero of
one removals confirmed and no Unknown; exact identities and hashes preserved both
objects. Operator cleanup restored the nine original Documents entries and metadata,
zero Files profiles and five recipes. Thirteen bounded XCTest calls, owner/boot
exit 0, full host comparisons and positive resource closure established zero debt.
The separate Remote swap was unobserved after its confirmation window expired;
Cancel and exact cleanup followed without Confirm or replay. This does not qualify
current main, folder creation, physical devices, TestFlight or a whole pair.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-13 iOS Simulator/Linux115 separately passed Remote reviewed-parent deletion
refusal and queued destination retention on pinned SDK `30890c49`/HOST30 native96.
A fresh 29-byte File review remained open while its owned parent was replaced;
one Confirm stopped at zero of one removals with no Unknown, preserving both
original and replacement. One Upload2 then showed the 31-byte row Queued behind
an active 16 MiB upload while the browser displayed allowed location B. Both
retained their admitted A destinations and finished Done with exact hashes in A;
B stayed empty. The original owner exit1 and cleanup-reserve refusal remain
recorded. Separately reviewed operator cleanup removed only the four known
scratch files; this does not qualify product cleanup. Normal GUI restoration117
returned the exact original settings/full native record, retired B and passed all
three host checks. Original Documents9 and metadata are preserved; all debts are
closed. Folder creation, typing, physical/current-release and background gates
remain separate.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-13 iOS Simulator folder-name entry separately passed on the same pinned SDK
with restored Linux117. One field tap in each Remote and Local New folder form
showed the software keyboard; four visible-key taps entered exactly `ftqx`.
Both forms closed with Cancel, with no Create, Return or filesystem effects.
Thirteen bounded calls and owner/boot exit0 passed, preserving original Documents9,
metadata and all three hosts with zero debt. This qualifies the tap-only input
route, not directory creation or the previously failing typing API. Physical,
current-main mobile and release qualification remain separate.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-13 iOS Simulator/Linux119 separately passed metadata-only Files-profile
Edit/Cancel and unchanged Save only on pinned SDK e4d2d682, without opening
another Files connection. The suggested destination retained the same UUID,
name, creation time, full destination and all other fields across Save and
reopened Edit. Fresh normal Delete removed only the test shortcut and restored
zero Files profiles, all five original recipes and the original account.
Sixteen bounded calls and owner/boot exit0 preserved Documents9, metadata and
all three hosts, with zero debt. No actual network outage or offline
connection was tested. Rename was not attempted in this Simulator cohort;
sign-out, lock, restart and physical/current-release claims remain separate.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-12/MOB-13 physical iPhone checks are separately **user-reported** on
TestFlight 0.17.30 (2611280131), updated without deleting app data. Against
the user's macOS host, the user reported Remote and This iPhone creation
of `fesTerm check 0131 café`, existing-name refusal on both sides without
replacement, and a saved Files destination renamed through Edit → Save only
with the persisted name visible after reopening Edit. The server was last
separately observed on HOST 0.17.29; this report does not freshly attest it.
The folders and renamed profile remain user-created test data; no Root cleanup,
phone screenshots, exact hashes or original-data restoration are claimed.
Linux/Windows Remote mkdir, explicit device layout/keyboard-mode checks and
combined-release qualification remain separate. Earlier Simulator Create
attempts remain UNOBSERVED.
[iOS component record](../validation/dev-tunnels/mobile-files-ios-native-components.json)

MOB-13 Android/Linux111 separately verified read-only controls on APK `60657878`
(source `30890c49`): Upload and remote New folder disabled, remote Delete absent,
and one 83-byte download with an exact hash. Fresh local Delete removed only that
download while both remote permissions remained off. Original client data was
preserved. The owner exited 1: an immediate emulator drain caught two exiting
workers, and the independent Windows host check found a failed runtime. Separate
checks established complete mobile resource closure; normal Linux GUI controls
restored the original policy and full parsed native record at runtime113, with
original sessions and files preserved. The Windows failure remains under
[#795](https://github.com/fes/fesTerm/issues/795). These are scoped functional
results, not a passing whole campaign or combined-release qualification.
[Android component record](../validation/dev-tunnels/mobile-files-android-native-components.json)

A separately accepted iOS Simulator component used development source `20c7142`
and signed Linux HOST 0.17.24. Ordinary discovery reached Files Ready, saved the
suggested profile, reopened it with fresh foreground authority and removed the
owned shortcut. Schema 1→2 preserved the original zero profiles, one account,
five recipes and five Documents fixtures; no shell was created or attached.
The ten-item pane showed only one visible row, so preview, download and Transfers
were not tested. This is neither a full read-only/pair pass nor acceptance of
the compact UI or a combined release. Normal shutdown preserved Linux's 26
processes total (including the current two) and the Mac VM's 18 tracked processes
and protected HOST state. A Mac calendar boot-time field changed after resume;
without a pre-resume boot-session UUID, its cause remains unknown.


For Android keyboard input within existing `MOB-02`/`MOB-06`, verify exactly
one keyboard after hardware/ADB input, IME restart and custom→system→custom/form
switching. Hidden/custom modes must exclude the window as an IME target; system
modes must restore it without changing secure-window or lifecycle behavior.
Type single-call public `clear`, `python3` and repeated/long text and verify exact
order before executing it; also exercise deletion, modifiers, dead-key/Unicode
composition and actual field ownership changes. `PlatformSmoke` window flags and
synthetic Java/JNI ownership checks are partial evidence, not qualification of
actual NDK/IME ingress ordering. These native acceptance checks remain open for
the window-policy correction until exercised on the candidate build.

When a future keyboard investigation needs boundary attribution, use a
source-matched debuggable APK and an explicitly isolated emulator. Add
`--ez io.github.fes.festerm.INPUT_DIAGNOSTICS true` to one cold Activity
launch and retain only the bounded `fesTermInput` Java/native stages for the
owned PID. The trace distinguishes editor callback, pre-IME, JNI ingress, queue
drain, target, native-hardware and app-owner outcomes without
recording text, key codes, selections, field IDs, paths or credentials. Verify
that ordinary launches and release APKs emit nothing, and stop collection after
the first reproducible refusal. The trace is evidence about routing state, not
proof of actual IME delivery, shell acceptance or a complete typed command.

For the current Android editor-epoch/pre-IME and shared mobile batching
correction, run the focused test-APK `keyboard-lifecycle` scope and the shared
fallback/ownership/batching regressions before native acceptance. Shared Rust
regressions pass in offline and HOST-client builds. The focused Java
`keyboard-lifecycle` instrumentation passed on source
`150c8371` (PR #895). Same-process native Gboard `e`, Backspace, `x` and Return
advanced the counter 0→4 without an intermediate menu or Reset; owned emulator
shutdown was normal. This component pass does not establish full typing,
physical-device or HOST matrix acceptance. Retain the frozen diagnostic APK's single genuine
Gboard `e` as focused-field encoding evidence only. Requalify redundant
InputConnection creation/close, stale epochs, terminal unknown cursor snapshots,
form/secure editing, lost-focus restoration, 41-character bursts with finite
transport admission, composition and exact-once mixed hardware/IME order.
iOS shares the native terminal gate and per-pump transport batching; its existing
privacy, form, modal, resize/refusal and attachment-replacement tests remain
required. No full keyboard, physical-device or native HOST matrix pass is added.

Focused instrumentation must verify Shift+A then Ctrl+D stays on native
key dispatch without a Java/JNI sequence increment. The real-encoder regression
requires a prefix plus a near-limit bracketed paste with one backend admission
slot: only the prefix may be accepted. Retain the existing two-lane ordering
limit; direct callback tests do not qualify actual mixed IME/hardware order.

For mobile GitHub device sign-in (`MOB-03`/`MOB-06`), the source regression
requires the native copy call to finish before browser handoff. It does not
prove the code remains on the native clipboard or reaches Safari/Chrome.
Verify fresh automatic handoff and explicit Copy again with the shown current
code; retain only private captures and length/format/equality results, never
codes, raw clipboard text or hashes of these short codes. Do not submit stale
or mismatched text. A copied notice alone does not qualify this native check.

For `TUNNEL-07`/`TUNNEL-11`, `HOST-01` and `MOB-06`, retain the first native
GitHub failure separately from any explicit recovery. On a newly built client,
collect only the fixed request stage, typed cause and optional HTTP status from
the existing warning logger: distinguish device-token polling from github-account
verification. Send timeout/connect/request/other, HTTP-status refusal and bounded
body failures are distinct; no error strings, URLs, response bodies, tokens or
credentials enter this record. Existing tracing delivery remains primary where
configured; the ordinary logger is a fallback when no tracing dispatcher was
installed. Browser approval is not proof of token receipt, account verification
or native credential commit. Both earlier Android Network outcomes remain
unattributed; these source tests do not identify their cause or replace a new
APK and native stage capture. Timeouts, polling, cancellation and retry behavior
are unchanged.

When native sign-in remains waiting after browser approval, reuse the owned
process stderr capture and retain the fixed `festerm-sign-in event=` labels.
They distinguish native inactive/locked/suspended/resumed callbacks, foreground
watch transitions, poll wait/admission/request entry and wrapper outcome, identity
verification completion, store admission/credential/account writes and published
worker result versus UI adoption. `poll-issued` means the existing transport
request boundary was entered, not that HTTP reached GitHub; `poll-returned-ok`
means response bytes arrived, not that OAuth authorization or persistence
succeeded. `poll-returned-err` is the wrapper outcome and may report early or
paused cancellation before transport entry; absence of `poll-issued` is not a
transport failure. Only `identity-ready`, the subsequent store stages, `state-done` and
`ui-adopt-done` establish their respective boundaries. Worker publication releases
the state lock before logging `state-done`, so UI adoption can log first on another
thread; the records do not establish a total cross-thread order. No code, account name,
credential reference, token, URL, body or formatted error enters these labels.
Retain the actual browser-success/native-waiting failure separately; these
diagnostics do not identify its cause or qualify native sign-out/re-authentication.

The first UI frame after native resume may reconcile an older suspension count.
That replay invalidates the existing transports without pausing sign-in again;
only the native lifecycle and AppLock callbacks own sign-in pause/cancellation.
The pending-flow regression drives this actual frame ordering and checks one
poll/completion; background, native inactivity with an unfocused frame and privacy cancellation
retain their separate negative controls. This source correction does not prove
the cause or recovery of the captured browser-success/native-waiting failures.

For the foreground-aware mobile sign-in candidate, the controlled Android b9
flow remained pending without a new connection error in foreground; moving the
same flow to background reproduced device-token/send-connect while the owned
UID's effective policy changed to APP_BACKGROUND blocking. This establishes that
specific reproduction, not the cause of every earlier Network failure. A fresh
client must keep the same challenge while Safari/Chrome is foreground, issue no
new token polls until native resume, and then complete account verification and
credential commit. Verify Cancel, app lock and matching-account sign-out while
paused prevent later credential persistence; expired challenges stay expired.
Block a fake credential write and verify the native privacy callback still returns
and invalidates HOST work. Cancellation cannot retract native credential IO that
already started; no transactional vault guarantee is added. A queued profile-store
wait must recheck cancellation before starting any new write; a write already in
flight must discard its successful completion after cancellation, so no stale
Done result resumes a connection. Complete a flow without consuming its result,
then lock: the getter must return Cancelled. Lock after a device-code worker
becomes ready but before UI adoption: neither clipboard nor browser effects may
run. Ordinary browser background must preserve the same flow. Repeated
resume must not duplicate a poll. A request already in flight is never replayed;
if background races it and it fails, retain the failure and recover explicitly.
The deterministic tests do not qualify the new mobile artifacts or weaken any
HOST approval/privacy gate. Exercise the actual AppLock monitor, including with
App lock disabled: ordinary browser resign/background must pause sign-in instead
of cancelling it, while HOST/export/recording privacy invalidation still runs.
Device lock, engaged content protection and Lock now must cancel; permission-alert
return must resume admission even when renderer suspension was deferred. The c933
native browser-return Cancelled failure is preserved separately; new reason-aware
artifacts require native retest.

P0 unlock recovery and the outstanding physical `MOB-09` acceptance are tracked
in [#620](https://github.com/fes/fesTerm/issues/620). Compilation and synthetic
widget evidence do not close that native gate.
Include the complete recovery error at 320-point width and scroll to both
48-point actions in very short views; a truncated passcode instruction is not
acceptable even when the buttons themselves remain reachable.

The owner-provided iOS boards are the visual reference described in
`docs/mobile-layout-design.md#owner-provided-product-mock-ups`. Compare navy
surfaces, muted secondary identity, blue primary/selected controls, Esc/Tab/Ctrl/Alt
order, Host/Port alignment and persistent field labels on phone/tablet captures.
A long live hostname must truncate without pushing Connect/More offscreen.
Headless screenshots do not establish native text contrast, Dynamic Type,
VoiceOver, keyboard pixels or finger usability; these remain MOB-05/MOB-06 checks.
No saved profiles, session switcher, Keychain or app lock is implied by this pass.

The owner's terminal-key update adds one-shot Shift after Alt and changes the
navigation grid to Home/Up/End/PgUp, Left/Down/Right/PgDn and
Insert/Delete/Shift+Tab/Return. Actual-widget tests cover that order and narrow
row fit, local Ctrl+Shift+C selection-copy output, Ctrl+Shift+V clipboard-read
and paste ordering, and More → Force redraw without terminal input or reset.
### Shared iOS documents

The first #570/ADR 0069 slice implements the portable document registry and
native I/O boundary (draft #575). Its dependent local-editor slice wires the
Documents launcher/Browse in Files and shared local source views into the
existing shell. Local multiline replay, shared undo/redo, independent view
selection, read-only refusal and dirty-close input gating have actual-widget
tests; native keyboard/IME and picker/provider qualification remain open.
Additional regressions cover a focused 1,024,000-character document with cached
linear caret geometry, hardware Tab, stale-refresh requeue and permission
downgrades, explicit target-bound Compare/Keep/Reload, and document-chip close
from a terminal without background input. Short-height actions live in More.
Conflict actions stay pinned above keyboard occlusion; automated coordinates
check complete touch-target visibility at landscape, phone and narrow widths.
Its deterministic tests prove shared
identity/history, independent selection targets, exact multiline Unicode/BOM/
line-ending undo, read-only/revoked mutation refusal, encoded bounds, last-view
close, stale reads and save completion. A Simulator-only native smoke proves
actual BOM/CRLF/Unicode publication through a Unicode/space-bearing filename,
preservation of 0600 permissions, stale
overwrite refusal, external refresh and asynchronous close/fixture cleanup.
The extended fixture induces a real oversized-file revert failure, verifies
that refresh/save/reopen on the failed instance refuse without a UIKit
exception, then recovers with a fresh native instance and verifies actual
publication again. A deliberately seeded older failure must be superseded by
the fresh read. Native lease counts prove unopened and in-flight-drop objects
are released. Production recovery must reacquire authority through Files;
reopening the failed instance is intentionally not supported.
Writer-admission tests cover save/mutation exclusion and worker lifetimes;
real OpenSSH integration additionally checks refused downloads/mutations leave
existing files untouched and the blocking publication worker owns its lease.

Run `python3 scripts/build-ios-spike.py --live-ssh --native-document-smoke --run`
with the documented iOS toolchain to enable the smoke. Its console must reach
`festerm-document-smoke: PASS`; a launch or build alone is not a pass.
The fixture is freshly created under this app's Caches and removed after
successful native close. The smoke is compiled out of normal and physical-device
builds; rebuild without the opt-in flag before user testing.
The iPhone 17 Pro/iOS 26.5 Simulator passed this fixture smoke on 2026-11-04.
This does not qualify picker grants, iCloud/third-party providers, file
protection metadata, background operation or UI behavior.
Native provider and visual evidence remains open:

The opt-in `capture_document_ui` test emits actual-widget phone, landscape
and tablet images plus hashes/source attribution to a new directory named by
`FESTERM_DOCUMENT_UI_OUT`. Fixtures use the refusing non-iOS native stub, never
real Files grants. Keyboard occlusion is simulated and no UIKit keyboard
pixels are present; do not treat these as native acceptance.
The existing `scripts/capture-mobile-ui.py` runner (and optional-validation
entry point) includes this gallery under `documents/`, with its own manifest.
Failure of either capture remains a failed attempt with evidence retained.

| ID | Environment | Required evidence |
|---|---|---|
| MOB-08 | iPhone/iPad Simulator and physical devices; local, iCloud and an available third-party Files provider | Once the native surface is wired, open/reopen authorized files, revoke permission, move/delete/replace a source, edit across two views and undo/redo. Verify stable accessible saved/unsaved/conflict chip markers, local keyboard ownership with no terminal input, actual safe-area/keyboard occlusion at phone portrait/landscape, iPad and narrow Split View, and no Edit/Preview split panes. Exercise generation-checked saves, concurrent outside writes, simultaneous local transfers, storage denial/full-provider failures, Compare/Reload/Keep edits/Save As and final-dirty-view close. Remote SFTP must remain read-only, with an explicit distinct local copy. Compare real captures against numbered owner mockups using a Claude visual review; classify intentional no-Split/font/keyboard differences separately from true mismatches. Verify VoiceOver, Dynamic Type, hardware/floating keyboard, non-English IME and selection/context menus. A document dictation acceptance must be one Undo and must refuse stale targets; speech/model/privacy qualification is separately MOB-07/#564. |

For the dependent Markdown slice, open a local `.md` file and verify it starts
in Preview; choose Edit explicitly, then verify current content, retained
source selection and one shared undo history. Within wide tables, test
horizontal touch panning and vertical reading gestures across the table,
including parsed left/center/right alignment.
Use Contents on phone, with keyboard reservation, in short landscape and on
iPad; verify heading navigation and dismissal when switching views or after an
external clean reload. Check the wide Contents rail and that compact More can
scroll to Edit/Preview/Contents above actual occlusion. Duplicate views must
retain independent mode/scroll/navigation. Close while a projection is updating;
reopen another file and confirm no late content appears. Exercise visible parser
failure/retry without source mutation. Links/images must not fetch resources and
embedded HTML must remain literal. These actual-widget flows are implemented;
native Files, keyboard, VoiceOver and Dynamic Type evidence is still required.
Source syntax/line numbers, Find/Replace, local copy/Save As and shared document
dictation are not part of this Markdown projection slice.

### On-device terminal dictation evidence

| ID | Environment | Required evidence |
|---|---|---|
| MOB-07 | Physical iPhone/iPad with local speech model; Simulator for UI/unsupported state only | On both custom keyboard layouts, confirm Left/Up/Down/Right followed immediately by a microphone icon, then Extended keys; VoiceOver identifies the icon as Mic, and holding it never repeats. Tap it, test denied/restricted and granted speech/microphone permissions, and recognize with networking disabled. Confirm on-device support for the selected language/model; unsupported cases must never fall back to a server. Verify the recording indicator, latest-only revisions, 4096-byte Unicode cap, native 45-second deadline, Stop → brief Finishing → final punctuated transcript in an editable review; tapping the live transcript must stop capture and enter editing. Resume must append, and Send during capture must stop, await final recognition and insert text only, without Return/modifiers. Verify rejection of pasted CR/LF/ESC/other controls and single-use insertion. While recording and reviewing, test interruption, app switch/lock/background, session/tab/workspace replacement and reconnect: capture must stop even without another UI frame, text must not be replayed and stale callbacks must not restore it. Cancel leaves terminal bytes unchanged. Inspect app-owned storage/logs for absence of audio/transcripts using non-sensitive fixtures. Exercise actual shell/TUI insertion and VoiceOver/touch targets; remote programs may react to explicitly inserted text. Simulator launch/manual-preview tests do not establish native speech privacy or recognition quality. Tracked in #564; ADR 0066. |

The November 5 P1–P4 update additionally requires **MOB-02/06/07/08** physical
acceptance: keep the selected custom/native keyboard through source editing
and listen/stop/review/resume/insert; distinguish silent/real microphone level
from recognized text; inspect narrow/landscape/tablet composer bounds and
VoiceOver/reduced-motion behavior. Reconnect in the same terminal tab during
review and refuse the old draft; change document selection/revision/access and
refuse it, with accepted document insertion exactly one Undo and no auto-save.
Confirm Profiles is saved configurations only, Browse belongs to Sessions,
tap activates and long press only opens a menu for every tab type. Explicit
terminal close must describe disconnect versus durable detach; dirty documents
offer Save/Discard/Cancel, and failed/cancelled/stale saves cannot close a view.
Inspect one-row 44-point toolbar targets, per-table/code horizontal swipes,
vertical document scrolling, soft versus explicit hard breaks, rendered/plain
text Copy, native selection handles, Cut/Paste/Select All and actual pasteboard
round trips. The reported DQ-Agent source is unavailable; only the generic
mobile soft-break path has been reproduced. These remain native/manual checks,
not claims established by host tests or synthetic captured meter levels.

For MOB-02/MOB-06, verify copy/paste against the real iOS pasteboard, the native
keyboard's 123 / #+= buttons, modifier highlighting, and full redraw while
connected and while reading disconnected history. A linked device build and
headless tests do not establish UIKit keyboard pixels or native pasteboard use.

The #424 owned-loopback tests automate the host-side connection form, real SSH
host trust and unknown/changed-key refusal before credentials, password retry,
terminal text/IME/control/application-cursor input, DSR replies, remote resize and
disconnect cleanup. The bounded peer does not execute an OS shell. This is
application/protocol integration on the test host, not Simulator/device execution
or OpenSSH/TUI qualification. Socket-free synthetic host-review/authentication
captures support visual review only. Native password entry, safe-area/fingerprint
readability, UIKit IME, real-shell/TUI and signing/device checks remain MOB-06.

The #425 disconnected-history slice has portable coverage for local wheel/drag
selection/Copy with retired mouse/focus modes, no transport input/terminal IME,
cleared one-shot modifiers and foreground-form blackout. Review the bottom
recovery card on phone/tablet and short layouts, reason disclosure and visible
earlier-execution warning. Reconnect opens a form; Cancel and synchronous
validation failure preserve history. Explicit Connect replaces history when the
worker starts, before authentication. Native touch handles/Copy, keyboard hiding,
VoiceOver and real dropped-network/background recovery still require MOB-06
evidence; synthetic headless screenshots are not acceptance.

The #425 cleanup has deterministic actual-widget coverage for compact header/More
navigation, preview ownership, demo reset and content-sized
connection controls bounded by measured safe space. Counters are available under
More → Diagnostics for native lifecycle checks rather than always-visible chrome.
Verify that opening More retains the requested keyboard while menu input cannot
become terminal keys/gestures; trust/auth prompts and recovery must remain clear.
The menu and 44-point targets still require native finger/keyboard/VoiceOver review.

The #425 form-height correction has deterministic actual-widget coverage for
phone/tablet/landscape/Split View and hardware-keyboard-sized layouts, repeated
open/close and short-layout scrolling to Connect without terminal input. Review
the #437 gallery before/after to confirm field/action visibility and retained
terminal space. Actual UIKit keyboard, finger scrolling, rotation and owned-host
authentication remain native/manual MOB-06 checks; headless geometry does not
accept those behaviors.

For campaign #422's iteration reviews, `scripts/capture-mobile-ui.py` provides
headless UI images alongside the separate native gates in MOB-01–06.
The ignored Rust `capture_mobile_ui_gallery` renders actual phone/tablet
terminal/connect-form widgets with owned offline fixtures and a source/hash
manifest; CI publishes a distinct `festerm-mobile-headless-ui-review` artifact.
Review those images each iteration with their exact capture commit. The
reserved keyboard region is simulated and contains no native keyboard pixels.
No SSH worker, personal data or native host is used. Python tests cover fresh
output refusal, failed-attempt retention and bounded exact-test invocation.
This automates review-image production, not native/usability acceptance;
actual iPhone/iPad/Simulator captures and MOB-01–06 remain required.

For the physical-device prerequisite in MOB-01–06, campaign #422/#426 adds
`scripts/build-ios-device.py` with a non-building `--preflight-only` mode.
Portable tests in `scripts/tests/test_ios_device_build.py` cover profile/app/
team/certificate/device admission, expiry, minimal entitlements, private
device-bundle separation and honest receipts. Explicit `--live-ssh` selects the
feature-enabled dependency preflight and build, local-network purpose string
and mode-labeled private output/receipts, including signing failures; portable
tests cover this routing and graph refusal before compilation. Omission keeps
the offline fixture. Both modes use identical minimal signing entitlements.
Actual Apple signing, Xcode
installation, cold launch and interaction on provisioned hardware remain
**native/manual pending**; a `signed` receipt explicitly says
`native_validation: not-run`. Follow the mobile host README for local setup;
never publish its embedded provisioning profile as evidence. Review the
Termius-inspired interaction checklist on-device as well as visible output.

For campaign #422/#424, the dependency gate also inspects the real
`festerm-ssh` graph on device and Simulator targets and the iOS workflow
compiles that transport for the device target. Portable graph-policy tests
are in `scripts/tests/test_ios_ssh_dependencies.py`. iOS native secret
storage explicitly returns Unsupported; desktop D-Bus is excluded and no
persistent fallback is selected. These are dependency/compilation checks,
not a live-session, Simulator-link or hardware qualification receipt.
Host-key/authentication, shell input/output and physical-device interaction
remain pending under the campaign; MOB scenarios are not marked accepted.

Automated policy/input/headless-grid tests are in `festerm-mobile`; iOS CI
checks device compilation and Simulator linking, while the build script checks
normal/build graph exclusions. `scripts/smoke-ios-simulator.py --run` adds
isolated iPhone/iPad install, launch-survival, first UI callback, terminate/relaunch and screenshot
capture for the launch portions of `MOB-01`/`MOB-03`. Its Python policy tests
cover ownership, failure reporting and cleanup. Affected PRs retain mobile
unit/dependency/build checks but skip CoreSimulator preparation/runtime smoke;
that experimental evidence runs nightly at 08:17 UTC on the default branch
or via manual dispatch, not as a desktop merge gate. Failures still fail those
runs and retain their artifacts (#303); no failed attempt is retried. During
the existing three-second startup grace, the harness observes the first-UI
marker once per second and records the actual grace plus poll 1, 2 or 3 when
first observed. The prior exact PID/executable check, screenshot/PNG validation,
second liveness check and final marker evaluation then run unchanged, including
accepting a marker first observed post-capture. No application/process deadline
or pass/fail guard changes before #303's required attribution. A first-UI
failure or process death remains failed evidence; CoreSimulator application
deadlines and all ownership/capture guards remain unchanged.
Pre-capture liveness failure records readiness with capture `not-attempted`
and blocks the screenshot exactly as before.
An in-memory readiness record is created before capture and written to the
manifest after a controlled screenshot timeout or invalid PNG unwinds. An
external hard job termination can still preempt that final write.
Review an explicit runtime merge gate when mobile product support is accepted.
The manifest and PNGs are review evidence, not automatic rendering,
keyboard or lifecycle acceptance. Physical-device and most interaction
evidence above remains pending. Nightly/manual CI pins Xcode 16.4 and runs
read-only `--prepare-only` before compilation to initialize cold CoreSimulator caches
(runner-images #12862; local tracker #303). Preparation has a separate 180-second
bound, produces `prepared` rather than app `pass` evidence, and never retries or
mutates existing devices. The subsequent inventory, application and capture
command deadlines and all ownership/cleanup guards remain unchanged. Failed
preparation and command durations are retained in the same evidence artifact.
A local iPhone 17/iOS 26.5/Xcode 27 run
visually covered Terminal, Compact stacked Files, Markdown wrapping and
Contents/heading activation; it does not qualify iPad, rotation, Dynamic Type,
VoiceOver or a physical device. The `c7ecb14` run diagnosed a renderer initialization
limit mismatch on both Simulators (16 requested inter-stage variables, 15
supported). The mobile downlevel-limit fix requires native rerun and image
review; issue #261 tracks this MOB-01 startup blocker. SSH recovery and Keychain are **deferred** behind
the Phase 1 decision, not missing evidence for an implemented connection.

## Deferred desktop Store qualification

The [desktop Store distribution plan](app-store-distribution-plan.md) defines
the proposed Windows package matrix and Mac sandbox experiments. These are
**deferred**, not passed by existing direct-package or CP-09/CP-11 evidence:

| Track | Prerequisite | Evidence and owner |
| --- | --- | --- |
| Microsoft Store | MSIX build, test package identity, native x64/ARM64 environments and Store flight | Automated manifest/updater isolation; native install/update/uninstall, ConPTY and daemon lifecycle/security; external certification. [#142](https://github.com/fes/fesTerm/issues/142) owns execution. |
| Mac App Store | Signed sandbox feasibility prototype; any implementation then needs approved product scope and a Store test build | Native local PTY/daemon, file grants, serial and Keychain; usability of consent/denial states; separate App Review evidence. [#143](https://github.com/fes/fesTerm/issues/143) owns a go/no-go recommendation, not a shipping mandate. |

Keep current scenario IDs and results unchanged. Add implementation-specific
workflow/trace mappings when behavior exists; the planning change does not
add an M6/M10 gate or change ADR 0025 acceptance.

## Executable workflow inventory

Use these stable identifiers in issue comments, evidence manifests, and defect
reports. A scenario is not complete until its required platform set has one
result for the candidate commit. “Human” means the pass criterion is a
judgment; the deterministic mechanics should still be automated where
possible.

### Application surfaces and session management

| ID | Workflow and oracle | Evidence class | VM automation candidate |
| --- | --- | --- | --- |
| AS-01 | Launch with no workspace; Launcher is the sole root surface, initial row focus is visible, keyboard navigation and Enter start the selected transport. | Native functional + visual | Yes: accessibility driver plus screenshot |
| AS-02 | Open Launcher and Settings repeatedly; each remains a singleton, replaces its own stale instance, and never changes a live session's terminal geometry. In a short Settings viewport, Tab from a visible control to an offscreen drill-in row: focus reveals the whole row without opening it; later manual scrolling is not repeatedly overridden while focus stays there. At 375×461 logical pixels, scroll to Recording and confirm the entire Allow session recording switch is reachable by pointer, then restore its prior setting. | Native functional + keyboard accessibility | Semantic tree, grid-dimension probe and headless Tab/viewport regressions. The narrow whole-page test scrolls to the Recording switch, checks its bounds, and pointer-clicks it. Native keyboard and narrow pointer checks remain pending. |
| AS-03 | At one fixed scale, repeat in both full-height 34 px and compact-height 28 px modes while resizing a multi-session window through the three approved chip-row states: natural widths, inactive-only compaction, and minimum-width overflow. Verify the focused chip remains at normal width for the selected density; inactive chips shrink toward the 72 px floor before any scroll affordance appears; Search then Inspector collapse before the focused chip is compromised; scrolling starts only after inactive minimums, preserves compact widths, and keeps bottom outlines visible; first/middle/last activation expands and fully reveals the new focused chip while the old chip becomes compactable; closing sessions lets inactive chips grow back. Then reorder by drag and menu, rename by double-click, and confirm stable active identity. | Functional + visual + usability | Automate exact width budgets, focused-width invariance, overflow threshold, focus-switch reveal, and grow-back; retain native trackpad/drag feel and visual comparison to both density rows in all three approved mockups for human review |
| AS-04 | Exercise every global shortcut from terminal, Vim, Emacs, palette, and application controls; application chords act once and ordinary terminal chords reach the TUI. | Native functional | Yes: controlled PTY byte oracle |
| AS-05 | Close Launcher, Settings, exited, failed, and disconnected surfaces immediately; closing the final surface returns Launcher. | Functional | Yes |
| AS-06 | With **Confirm before closing live sessions** on, close a live local/SSH session from chip, context menu, shortcut, palette, native menu, and overlay; each opens the same confirmation bound to the intended session. Turn it off and repeat; every route closes immediately through the same bounded policy. Restart and verify the chosen value persisted, then restore the default on value. | Native functional + usability | SSH control cadence and loopback shutdown during busy output with a full frontend queue are automated; native invocation routes, consequence wording and immediate-close expectation remain human review |
| AS-07 | With live-close confirmation open, initial Enter does not confirm, Escape cancels without PTY bytes, outside click does not dismiss, and deliberate focus + activation closes exactly the bound session. | Native functional | Yes: UI automation plus controlled PTY/lifecycle oracle |
| AS-08 | Request application/window quit with multiple live sessions (close button, native Quit menu, and Cmd+Q — fesTerm's single window means all three arrive as the same close request); aggregate consequence is accurate, Cancel returns exact window state without acting, and deliberate confirmation exits the process exactly once. Repeat Cancel and confirm through accessibility invocation, then with zero live sessions and confirm no dialog appears. | Native functional | Headless safe-default, Cancel/confirm and accessibility activation are automated, including terminal-blackout isolation. Native multi-transport counts, platform routes and whole-window/descendant teardown remain qualification evidence |
| AS-09 | With multiple local/SSH sessions and long/changing titles, toggle **Show session details in chips** at ordinary and narrow widths, with the status bar on and off. Verify one coherent resize per transition; `34→28` px chip and `42→36` px chrome geometry; stable chip identity/type/state/Close targets; only the active detail relocates to the footer; title-first/factual-fallback precedence; ellipsis priority; at 387 logical px a long remote path/detail stays clipped clear of the reserved Connected label/dot, with full-value hover; empty Launcher/Settings footer; and palette/hover/accessibility/Inspector access when both displays are off. Repeat with wrapped rows and on macOS traffic-light chrome. | Native functional + visual + usability + accessibility | Automate preference/state, grid-resize count, geometry, active-value, and narrow screenshots; retain native hit-target, title-churn readability, macOS optical alignment, and screen-reader review |
| AS-10 | Rename/reset one of two same-profile terminal views, move it between windows, restart an opted-in disposable workspace and authenticate restored SSH/SFTP. Include local/SSH tmux and Screen: a saved tab retains its alias after backend recreation, while a separate new attachment starts at default. Native views of the same generation may have different aliases; rename/reset of one must not rename another. With workspace restoration off, fresh exact native Running Sessions reattachment may use its saved seed, but a recycled native generation cannot. Ordinary/mux edits with restoration off remain live-only and do not enable it. With disposable fixtures, distinguish pre-attempt errors and refusals from an error returned by `save_to_path`: missing paths and directory-creation failures do not themselves latch; a busy refusal did not install that candidate and may be retried after the other save completes only if the gate is not latched; a prior latch refuses the candidate but still requires reconciliation. An error returned by `save_to_path` leaves disk outcome unknown, blocks subsequent saves, and requires manual reconciliation and full restart, not blind Retry. Verify distinct delayed-window warnings remain visible in turn on first render. A nonempty rejected edit must show a content-free refusal without changing anything, while an empty/sanitized-empty edit cancels quietly. Profiles, provider targets and OSC titles remain independent. | Deterministic view/config/auth/reconnect/window/native-seed/opt-out/failure/rejection/fixture-cleanup tests and Windows local CI-equivalent qualification passed on 2026-10-02. Required remote CI and native functional + accessibility + usability evidence remain pending on Windows/macOS/Linux. Physical mux identity naming is outside the chosen scope, not a pending prerequisite for saved-tab aliases. | Use owned fake transports/files for deterministic tests; keep native focus/click-away/menu accessibility, notice readability, owned provider workspace/recreation flows and packaged native daemon lifecycle in the human/native matrix. No new snapshot baselines or user sessions are required. |

The dialog-style regressions cover full-root `752 × 516`, `360 × 516`, and
`360 × 240` layouts with the production Dark/default visuals: About with license
and update disclosures; long-target close, bounded paste, update-consent, and
reset decisions; Open File/Save As with project-owned long paths and missing
folders in both chrome densities; and palette/overflow row bounds. They assert
minimum action targets, Cancel/default focus, non-destructive cancellation,
Escape/generation invalidation, and terminal focus restoration. These extend
AS-07, CP-05/06/09, and TI-15 automated geometry/semantic coverage, not native
platform or usability acceptance. Native DPI/edge placement, short-sheet
scrolling feel, screen-reader traversal, and visual comparison remain in NP-02
and the corresponding existing scenarios.

The retained matching 23-state run `style-pair-20261001-1700` is not a completed
style acceptance: actual candidate `daf9796` drawing shows short Save As table
content outside its sheet and narrow deep Open File breadcrumbs occupying the
initial ready/error viewport. Rectangle containment and safe wheel-reachable
Cancel tests pass but do not prove these painting/presentation properties.
Keep those deterministic visual blockers separate from the native follow-up
above; no capability/status is promoted by successful capture completion.

Follow-up deterministic tests reproduce the nested-panel paint escape, enforce
inherited paint/pointer clipping and initially visible modal-owned Save As
filename/Save/Cancel at all three roots with both chrome densities, and verify
deep-path/filter placement plus exact ancestor navigation after horizontal
scrolling. The stricter Open File short-root initial-control test now passes
after reserving its footer and budgeting its error/list viewport; initial
path/filter pointer focus and error paint are checked at all three sizes/both
densities. Cancel restores terminal input without an extra click. Save As
hidden row/action pointer tests also pass, with an explicit Save response ID
on the filename's modal layer. Fixes still require a fresh uniformly matched
drawing pair; the completed old run remains failed visual evidence.

The authorized fresh `style-pair-20261002-r2` pair is now retained separately:
production-f0 BEFORE executable `510af3f…`, corrected `426c458` AFTER executable
`5dc2f785…`, exactly 23 scenes, 242 real file SHA/mtime/kind matches, Microsoft
Basic Render Driver CPU/DX12 and PPP 1.0. All 23 AFTER images were inspected;
initial principal fields/actions and clipped paint converge, while compact
body navigation/rows/disclosures scroll. Successful candidate completion
performed only inventoried input cleanup, so neither completed pair may be
reused. Original 48 gallery assets and failed first-pair evidence are unchanged.
About-short's update action is outside its initial body viewport, overflow
popup areas remain unobserved, and collapsed-palette/update-announcement states
remain unqualified. Duplicate global Save labels are not ownership evidence;
the direct response/default-focus tests supply that proof. Native platform,
hardware and usability scenarios above remain pending.

### Terminal interaction, history, and overlays

`HIST-04` now has deterministic actual-step and public height-resize
cursor/selection evidence using the existing row index, plus linear-oracle
mutation/affinity and stale-hint/ID-rollover checks. This proves localized
lookup work, not native latency, process memory or fragmentation. TI-04/TI-05
near-budget native resize/scroll/input feel and platform/usability evidence
remain open; their classification is unchanged.

| ID | Workflow and oracle | Evidence class | VM automation candidate |
| --- | --- | --- | --- |
| TI-01 | Type/edit at a controlled prompt; selection, Copy, Paste, focus transitions, cursor, and resize remain coherent. On Windows, rectangle-copy three ordered lines and paste them into Windows Terminal; the rows remain top-to-bottom. | Native functional | Mostly: Windows clipboard newline normalization and ordered paste bytes are automated; the cross-application OS clipboard handoff remains native evidence |
| TI-02 | Run Vim/Neovim, Emacs, less, tmux, htop, Copilot CLI, and `vttest`; verify keyboard/mouse ownership and no application shortcut collisions. Include plain Page Up/Down program paging versus Shift+Page Up/Down local history, primary/alternate screens, repeats, and foreground ownership. With multiple Copilot questions, Tab moves forward and Shift+Tab moves backward; Ctrl+Tab still switches sessions. | Compatibility + usability | Partly: exact core Page/Backtab bytes, modes/lock/queue bounds, production view press/repeat/release/modifier/foreground/read-only/IME coverage, and composition-to-transport clipboard ordering automated; native program interpretation and physical-key/layout usability remain human |
| TI-03 | Find the Shift+right-click hint in Settings, right-click with mouse reporting off/on and use Shift override; exactly one owner receives the complete press/release gesture and popup keyboard focus restores correctly. Repeat local/SSH and native secondary-click variants. | Native functional | Settings hint and mouse-mode/encoding matrix automated; native gesture/focus/usability evidence remains manual |
| TI-04 | Generate bounded history, scroll by wheel/trackpad/keyboard/scrollbar, switch sessions, receive background output, and use Jump to Latest without losing the reading anchor. | Native functional + usability | Mostly; trackpad/scroll feel remains human |
| TI-05 | Resize repeatedly while anchored in wrapped history, copy across wraps, approach eviction, and sustain one unbroken output line near the configured bound; repeat resize with history disabled, then exit/disconnect. Visible content and cursor survive resize, retained history remains bounded/scrollable/copyable, and exited or disconnected history rejects input. | Functional + performance + usability | Partly after reflow/disconnected slices land |
| TI-06 | Open Inspector over local and SSH sessions; terminal grid does not resize, facts/actions change with active session, outside first click is consumed, Escape restores focus, and diagnostics disclose safely. | Native functional + usability | Yes: semantic tree, grid probe, screenshot |
| TI-07 | Trigger failure, host-key verification, authentication-required, disconnect, and reconnect surfaces; focus, wording, trust facts, secrets, and allowed actions remain state-accurate. | Native functional + usability | Partly: repository SSH fixture, including input/resize/shutdown progress under busy output and a full frontend queue; native surfaces and secure-store prompts remain platform/manual |
| TI-08 | From Quick Connect, Advanced Connect, and a saved SSH profile, leave persistence off and then enable tmux/screen with valid and invalid names. Plain mode opens a fresh shell; durable mode attaches or creates the exact named session; when persisted host trust plus a non-interactive credential allow a background probe, a newly enabled untouched draft defaults to tmux if detected or GNU Screen otherwise without overwriting an explicit provider choice; automatic recovery is separately opt-in; Inspector language says Resume only for durable state. | Native functional + usability | Partly: headless form/command coverage; real-provider create/detach/reattach and capability-failure evidence remain under #49 |
| TI-09 | On macOS, launch the built-in Local Shell from an app started inside Apple Terminal, then launch saved Local profiles with persistence off and with named `festerm-sessiond`/tmux/screen persistence on. Built-in/plain/native-persistent children identify `TERM_PROGRAM=fesTerm`, clear an inherited `TERM_SESSION_ID`, and show no inherited “Restored session” transcript; multiplexer-owned children retain their provider identity, and only explicitly persistent saved profiles attach or create durable state. | Native functional + usability | Mostly: plain and native-persistent child environments plus profile command selection are automated; native Apple zsh startup plus real-provider behavior remains manual |
| TI-10 | Emit explicit HTTP/HTTPS and absolute local-file OSC 8 links whose labels differ from their destinations. Ordinary click retains terminal behavior; Ctrl/Cmd-click and context Open use the browser only for HTTP(S), internal document surfaces only for same-generation local file sources. Copy link preserves the web URL; Copy path preserves the decoded native file path. Remote/serial, stale, malformed, foreign-host, network/device, binary/oversize and alias targets refuse without external fallback. Repeat long/Unicode/space-bearing targets at narrow widths and multiple DPI scales: previews are display-safe, normally spaced single lines with explicit elision, full hover/accessibility targets and unabbreviated action values. | Native functional + security + visual/accessibility | Mostly: parser, UI intent, exact action values, bounded layout, origin/generation and no-follow internal file loading are automated; native browser/clipboard delivery, edge placement, producer-specific behavior, screen-reader delivery and human readability remain manual |
| TI-11 | In a live SSH session with saved and ephemeral local/remote forwards, open Port Forward Manager from both its shortcut and palette entry; verify the list distinguishes saved-profile vs ephemeral state, add/remove loopback forwards, surface per-mapping failures without losing the shell, disconnect to clear the live list, and reconnect to confirm nothing is silently restored. Exercise the shared 128-entry profile/pending/active/failed ceiling: excess additions visibly refuse without evicting a tunnel or losing the draft; remove a failed row and retry. Check message readability/accessibility in a narrow overlay and retained row identity after earlier removals. | Native functional + usability | Mostly: deterministic exact-limit, rollback, generation, same-binding remove/re-add incarnation, production local-listener token lifetime, capacity, snapshot-backpressure and headless stored/direct profile refusal/identity tests plus the owned loopback SSH fixture automate backend boundaries and active-byte preservation. Native end-to-end SSH usability, accessibility and OpenSSH-specific behavior remain manual/opt-in; no acceptance promotion |
| TI-12 | In the scoped, searchable keyboard editor, assign typed and captured chords, unbind/reset application shortcuts, restart an isolated configuration, verify native menu/palette/chrome hints and recovery Ctrl+Shift+F12; select a fake authentication URL and Copy repeatedly, then enter a fake token. Test actual Ctrl+C, Ctrl+A/B prefixes through Screen/tmux, AltGr/Option and IME with terminal/search/forms/menus focused. | Native functional + usability | Synthesized production paths automated by `python3 scripts/check_keyboard_routing.py`; `FESTERM_ISOLATED_TEST_DESKTOP=1 ... --native` adds the existing OS-input drivers and controlled byte/capture sample on a clipboard-isolated test desktop, not the entire matrix |
| TI-13 | In Session Inspector Diagnostics start/stop/clear input recording and explicitly copy its report. Exercise local selection, terminal-owned/unreported mouse motion, reported mouse events, local context/history gestures and subsequent Copy. Inspect a report for absence of fake token/URL/clipboard contents. | Native functional + privacy/usability | Core/queue/selection classification, bounded storage and redaction automated; physical-event attribution and remote-program interpretation remain unknown, not invented |
| TI-14 | In local, SSH, and text-mode SFTP sessions, right-click visible absolute paths, `~/` paths, relative paths, wrapped/Unicode names, and an OSC 8 link near path-like text. Verify **Open in viewer** appears only for the frozen clicked target, opens local files locally, opens remote files only through the same live verified SSH/SFTP transport, keeps OSC 8 actions intact, and explains unknown cwd / disconnected transport / missing subsystem / host-trust limits honestly instead of guessing or invoking a shell. Include long Windows/UNC/remote paths, real repeated filename spaces, combining/emoji names, display controls, and a wide character wrapping with one spare column, both live and in retained history. Preview spacing stays natural and single-line, elision keeps useful filename/root context, the complete escaped target is available on hover/accessibility, and Copy/Open preserve real filename bytes without synthetic wrap padding. | Native functional + security + usability/accessibility | Partly: parser, bounded display/grapheme layout, exact menu-action values, core-owned wrap extents, live/history detection, remote-text-tab routing, live-transport/fingerprint pinning, and unavailable-state coverage are automated. A real loopback SSH/SFTP server covers typed-password/session-only trust, exact file bytes, size limits, missing/non-file targets, stalled/refused subsystems, shell responsiveness, and shutdown. Native GUI end-to-end remote open, edge/DPI placement, screen-reader delivery and refusal-overlay/readability usability remain manual |
| TI-15 | From a live session, an alternate-screen TUI, and an exited/disconnected history, use the command palette and the terminal context menu (with and without a selection) to choose **Open Terminal History in Editor** and **Save Terminal History As…**. Confirm the new editor shows `UNTITLED`, starts dirty, contains logical plain text without ANSI/control sequences, omits synthetic soft-wrap newlines, uses retained primary history plus the applicable visible screen, and stays unchanged while later terminal output arrives or while the saved copy is edited. Confirm plain **Save** / `:w` / `:wq` on the untitled snapshot go through Save As until a destination exists, Save As cancellation/failure is non-destructive, oversize retained history is refused without partial export, and no PTY input is sent. | Native functional + usability | Mostly: core extraction, palette/context routing, disconnected access, immutable snapshot behavior, honest bounds refusal, untitled-save routing, and save-error handling are automated; native menu placement, edge positioning, alternate-screen usability, and cross-platform Save As feel remain human review |
| TI-16 | In primary/alternate screens and disconnected history, choose **Redraw Terminal** from the palette. Confirm content, cursor, modes, selection, reading anchor and zoom remain unchanged, terminal focus returns, and Ctrl+L/Ctrl+R still belong to the TUI. On eligible Windows Direct2D, unchanged regions are repainted once and ordinary reuse resumes. Do not substitute **Reset Terminal**, which changes terminal state. | Native functional + usability | Row-cache, native full-surface invalidation, palette/typed-command routing, core-state preservation, no input/resize and TUI-key coverage are automated; native desktop appearance and cross-platform focus/usability remain manual pending |

| TI-17 | In live local/SSH, alternate-screen and disconnected/history viewports, enter **Bounded rectangle copy** using Primary+Shift+B and the palette. Verify FROZEN indication with the status bar hidden, alternating/reversed/same-cell corners, primary-button drag from either direction, same-cell clicks versus dragged single-cell rectangles, grid-edge clamping, click adjustment after drag, and release finishing drawing without copying. Exercise focus/pointer loss and foreground interruption during drag, Enter/keyboard Copy/Escape including while the primary button is held, and right-click opening a menu without copying. Verify menu Copy with a rectangle, a single corner, and no corner (whole frozen visible viewport); menu clicks must not redraw. Test wrapped local/remote paths, HTTP(S) URLs and OSC 8 metadata inside the rectangle, Copy-only outside it, original full-width wraps with no rectangle, continuing output after capture, and path/link Copy keeping the mode frozen. Exercise trim/preserve spaces, blank/soft-wrapped/wide/combining rows, live resize/full redraw, palette/overlay ownership, tab/recovery cancellation, held terminating keys/buttons, and delayed paste callbacks. Repeat across supported renderers, DPI and Windows/macOS/Linux native input. | Native functional + visual/accessibility + usability | Admission/extraction, frozen-cache stability, click/drag geometry, bounded frozen context capture, shared destination policy, menu/gesture ownership, typed commands, configuration and delayed-paste authorization are deterministic automated checks; native OS clipboard, renderer/DPI appearance, screen-reader delivery and user feel remain pending, not accepted |
| TI-18 | In Copilot CLI and other mouse-aware TUIs, finish Shift-selection, release, then hover before Ctrl+Shift+C / Cmd+C or Shift+right-click Copy. Distinguish content genuinely overwritten by the TUI from idle mouse motion and native clipboard-write failure. | Native functional + compatibility + usability | Shift-drag/release/hover under modes 1000/1002/1003 and continued reporting are automated; actual Copilot mode, physical Windows gestures and OS clipboard failure/delivery remain unmeasured/manual pending |
| TI-19 | On Windows/macOS/Linux invoke Smart Select Sentence/Paragraph/Block from local context menus and Ctrl+Alt+Shift+S/P/B; move the keyboard target with Ctrl+Alt+Shift+arrows. Inspect highlighted wrapped prose, explicit paragraphs, indented error details, bordered/gapped panes and wide/combining text. Verify selection never copies by itself and recognized shortcut key events stay local; on non-US layouts verify any AltGr/Option/dead-key Text or IME payload produced by an overlapping chord still reaches the terminal exactly once. Test Shift local override under reporting, ordinary replacement drag, rectangle-copy transitions, Escape after refusal, native Edit Copy, scrolled/disconnected history, concurrent output/overwrite and resize. Check feedback expiry, narrow/high-DPI views and screen-reader delivery. Verify the menu order (Copy, detected-content actions, Smart Select, Paste), the palette commands, no post-select notice, and Copilot CLI bulleted prose selecting as one paragraph. Evaluate abbreviations, multilingual text, borderless columns and other repainting TUIs as limitations rather than claiming general semantic accuracy. | Native functional + accessibility + usability | Deterministic grid boundaries, Unicode, wrap/newline text, bounded refusal, local key-event versus terminal Text/IME ownership, menu/Copy ownership and live overwrite/history behavior are automated. Native clipboard delivery, accessibility and human boundary-quality assessment remain manual pending on all desktops; no optional model or model-quality evidence exists |
| GFX-01 | In isolated macOS/Linux local-PTY profiles, opt in to inline graphics; separately try the same command in Windows local ConPTY, local persistent/sessiond, SSH, serial, PowerShell, JS-program and multiplexer sessions. | Security + native functional | Opt-in and explicit eligibility are deterministic; all other backend refusals, recording enrollment and authoritative recovery exclusions require manual/native verification. |
| GFX-02 | With a real Kitty-protocol client, run query, direct PNG/raw upload, placement, replacement, deletion and a deliberately malformed/oversize/mid-chunk-aborted transfer. Repeat around ED 2/3, RI/SU/SD, margins and bottom-edge scroll. | Compatibility + security + performance + visual | Portable parser/store/limits tests supply deterministic evidence; real client order, replies, native pixels, clipping and ConPTY/pinned-runtime behavior remain manual. |
| GFX-03 | Select, copy, attempt a link under a visible opaque above-text pixel, test text drawn over lower image layers, right-click opaque and transparent pixels to Copy/Save the topmost image, resize/zoom, switch alternate screen, close/reset, and attempt recording/recovery after a Kitty placement. | Privacy + accessibility + native functional/usability | Above-text coverage suppression, unchanged lower-layer interaction, lifecycle refusal, ordinary Copy omitting image bytes, exact full-source PNG/image clipboard output, Save picker behavior and texture clipping need native accessibility/clipboard/screen-reader and window-lifecycle evidence. Sixel is not an acceptance substitute. |

The combined JavaScript developer feature has automated explicit graphics
refusal and guarded resize-order coverage. Native backend/window/renderer
qualification below remains separate.


TI-14/TI-17 review hardening adds network-free raw/mixed/encoded UNC/device
refusals, actual application capture-before-reconnect/menu-after-reconnect
checks for running and disconnected captures, and measured owned-capacity
admission tests using heap-backed combining graphemes near 16 MiB.
Enter/Escape/reserved Copy followed by configured Paste/paired payload and UI
shortcuts is checked across subsequent application frames: no shell bytes,
clipboard reads or stale UI commands; a later independent paste remains live.
These are deterministic security/reliability regressions, not RSS bounds,
native Windows SMB experiments, OS clipboard delivery or usability acceptance.
Native renderer/input/accessibility and user-feel evidence remains pending.
The open-menu-across-authority-change gap is covered separately: actual
application tests keep a frozen popup open across disconnected-to-connected,
generation, fingerprint and trustworthy-cwd changes, run several frames, then
attempt its real Open action or replay its old button hit. No stale application
open/refusal is dispatched. A view regression also retires queued activation,
context metadata and popup ownership while preserving ordinary live menus.

Windows ConPTY prompt timing qualification is automated by
`python scripts/check_windows_conpty_prompt.py --cycles 20` and the fixed
`windows-conpty-prompt-stress` VM adapter mode. It repeats the exact
prompt-return oracle without increasing its deadline or retrying a failed
attempt.

The #154 review follow-up adds synthesized regressions for chip-rename raw and
semantic clipboard paths, same-batch switch/capture ordering and recorder
targets, Inspector Paste exclusion, eventual pending-write settlement after
stop/clear/eviction/reconnect, effective Markdown toolbar hints, and IME
cancellation by tab click without Commit. These regressions are included in
the final three-platform synthesized runs below; the native sample does not
replace the complete focus/layout matrix. In TI-12, include rename
Copy/Cut/Paste and Settings preedit → terminal chip click → shortcut/recovery.
In TI-13, distinguish initial backpressure from eventual acceptance/rejection
and verify stopped recording can settle retained entries without reviving
cleared ones.

### Keyboard baseline and candidate evidence

The existing routed-character allocation regression runs on a single main
thread, with a known-allocation positive control, exact zero-allocation checks
for 4,096 ASCII and emoji events, and Cargo/nextest discovery/filter validation.
Its process-wide counter no longer shares the measurement with libtest
scheduling. This is an automated CPU allocation check; the earlier CI count remains
unattributed, and native keyboard/latency acceptance below remains separate.

The following-input ordering fix adds ready-callback + Enter/text, unresolved
request + same-batch input, bounded overflow, transport failure, recovery,
generation and confirmation regressions. Verify that a deliberately delayed
read never lets Enter overtake its paste; cancellation must report discarded
input without sending it to the original or a different session. Protocol
replies and mouse/focus reports must remain serviceable. The native smoke
oracle now observes UI bytes accepted by the session, not merely their earlier
encoding order. The existing native reader sample is not a forced delayed-read
or failure-injection test; these new cases remain separately qualified by
deterministic fake-reader/transport tests pending native evidence.
The final Linux native run below includes the revised accepted-byte oracle.

The delayed-paste follow-up adds identified native reads and fake-callback
regressions for tab/ownership/generation changes, replacements, duplicates,
same-batch supplied payloads, context/middle/native-menu/palette surfaces and
confirmation. The revised keyboard native mode sets the isolated
test desktop clipboard to `controlled-clipboard` (does not read/restore its
previous value), invokes palette Paste, and requires that exact prefix in its
controlled input oracle. The final Linux native run exercises this reader.
Native cross-session/reconnect cancellation remains an additional TI-12 check;
the deterministic fake-reader coverage is not OS-delivered proof.

The existing Linux Xorg OS-input baseline passed at `7e93ece` (run
`20260916T002402Z-linux-festerm-dd35f3ad-7af5-4f55-8291-e687b0213761`).
This is not the new keyboard-specific candidate qualification.
The macOS baseline run
`20260916T002533Z-macos-festerm-c846dd64-86e0-4025-b4a6-b03c1b0ecb2e`
built successfully but stopped at the evidence driver's Accessibility consent
dialog: “Accessibility permission is required for macOS OS-input smoke.”
No native input result was produced. Its original generic failure artifact
is retained; triage is **blocked prerequisite**, not a routing product failure.
Do not bypass TCC or count the baseline as passing selected-URL Copy.

Final implementation candidate `eb08168` used the reviewed adapter at
`3ce45cf`. These reruns include the ownership, identified-read, and input-order
corrections:

| Guest | Mode | Result | Run ID |
| --- | --- | --- | --- |
| Linux | `keyboard-routing-check` | Pass | `20260916T042148Z-linux-festerm-a25f51be-1600-482f-a3ae-113f18f3483f` |
| Windows ARM64 | `keyboard-routing-check` | Pass | `20260916T042450Z-windows-festerm-83b378fa-5497-4b32-8548-87717b838395` |
| macOS ARM64 | `keyboard-routing-check` | Pass | `20260916T042835Z-macos-festerm-4b8a1a73-6454-45fc-9e1f-424793b5584f` |
| Linux Xorg | `keyboard-routing-native` | Pass | `20260916T041844Z-linux-festerm-d217cb4b-7ab7-48c3-9055-47bdf7985071` |

The check mode runs synthesized production app/controller/configuration tests
on the actual guest platform, without claiming OS event delivery. The native
Linux run independently injected no-selection Copy, palette open/close, and
palette Paste. It verified session acceptance of `controlled-clipboard`,
then `02 02 09 1b 5b 41`, then `os-input-ok` and carriage return, in that order.
The dedicated Linux guest's shared-clipboard mode was confirmed off before
running the fixture; no host clipboard content was inspected or changed.
This is not real selected-URL clipboard,
Screen gesture, AltGr, IME, or exhaustive native-menu qualification.
The Windows guest's known graphics limitation and macOS Accessibility
prerequisite remain distinct from successful synthesized routing checks.
All dedicated guests were stopped after their runs.

The Windows OS-input driver now enumerates the PID's visible, unowned,
activating application window and excludes tool windows. It does not use
`Process.MainWindowHandle`, which can identify winit's internal event target.
It verifies foreground activation before injecting input; this does not
replace the isolated-desktop requirement for clipboard-specific checks.
Window/activation errors now terminate the driver, and stdout/stderr logs
are retained beside its result. Basic OS-input success requires the controlled
PTY child to acknowledge a complete line ending in `os-input-ok`; startup,
resize, focus reports and ordinary input echo cannot pass the oracle.
ConPTY can send legitimate focus bytes before the keystrokes, so the basic
check verifies child acknowledgment rather than requiring a focus-free raw
byte stream. The optional keyboard-routing check additionally retains its
exact byte and palette assertions. The corrected basic Windows native run
passed; clipboard-mutating mode was not run on the shared desktop.

The candidate's Settings captures use the production `show_settings` renderer
at normal/narrow widths; captures are review artifacts, not new cross-platform
golden baselines. No native user application or ordinary user configuration is
used by the keyboard-routing entrypoint. See the
[canonical inventory and limitations](keyboard-shortcuts.md).

### Paste safety

| ID | Workflow and oracle | Evidence class | VM automation candidate |
| --- | --- | --- | --- |
| PS-01 | In ordinary mode paste one line below the large threshold; it is sent once without a dialog. | Functional | Yes: controlled PTY bytes |
| PS-02 | In ordinary mode paste multiline text; dialog title has exact line count and stable identity, warning explains execution, and preview preserves whitespace. | Functional + usability | Yes, with human wording review |
| PS-03 | In bracketed mode paste ordinary multiline text; it is sent once with protocol markers and no dialog. | Functional | Yes: controlled PTY bytes |
| PS-04 | In bracketed mode exceed either large-paste threshold; confirmation appears and accepted text is one ordered bracketed write. | Functional + usability | Yes |
| PS-05 | Exercise tabs, spaces, CRLF/CR normalization, trailing newline, Unicode, and other control characters; exact counts and escaped preview remain truthful while submitted text is not trimmed or shell-rewritten. Ordinary-mode breaks send one Enter in source order; bracketed payload is unchanged by the core. | Functional | Core and headless clipboard matrices automated; native PowerShell 7/ConPTY order regression automated on Windows; other native applications and OS clipboard routes remain pending |
| PS-06 | At narrow and scaled sizes inspect the bounded preview and exact omitted-line/character counts; all actions remain visible and keyboard reachable. | Native visual + usability | Screenshot automation plus human review |
| PS-07 | Press Enter immediately; Cancel owns initial focus and no paste is submitted. Move focus deliberately to Paste and activate it once. | Native functional | Yes |
| PS-08 | Escape or Cancel dismisses without terminal bytes; clicking outside does not dismiss or interact with terminal. | Native functional | Yes |
| PS-09 | While dialog is open switch/close/disconnect/reconnect or transition the bound session; pending paste cancels and never follows another chip or transport generation. | Functional | Yes |
| PS-10 | Exercise OS clipboard delivery from menu, shortcut, context menu, and accessibility action; only captured repository-owned text enters the target and no clipboard content is retained in artifacts. | Native functional + privacy | Yes with sanitized byte hash/count oracle |

The PowerShell order regression launches `pwsh.exe -NoProfile` with an isolated,
non-saving PSReadLine history path and verifies actual output from three owned
commands. It does not read the desktop clipboard or exercise a GUI paste
gesture. PowerShell 7 is provided by Windows CI and is required for that native
test locally; native OS clipboard delivery and confirmation usability remain
separate PS-02/07/10 evidence.

### File-drop path insertion

| ID | Workflow and oracle | Evidence class | VM automation candidate |
| --- | --- | --- | --- |
| FD-01 | Drop one file, and separately multiple files in a deliberate order, from Finder/Explorer/file manager onto the active local live session. Preview shows the exact unquoted, space-joined, drop-ordered absolute path text; confirming inserts exactly that text as typed input with no trailing Enter; Cancel inserts nothing. | Native functional + usability | Automate the ordering/text/Cancel oracle; native drag-from-Finder/Explorer gesture remains manual |
| FD-02 | Drop a file onto an SSH session, a serial session, a disconnected/exited session, and Launcher/Settings with no active session; every case is rejected with a factual transient notice and no dialog, and no client-local path is ever inserted into a remote transport. | Native functional + privacy | Yes: fixture matrix over transport/session state |
| FD-03 | Drop a path containing control characters; the bounded preview escapes them for display (matching the large-paste preview's escaping) rather than silently rewriting or truncating the path that would actually be inserted. | Functional + usability | Yes: fixture path with embedded control bytes |
| FD-04 | With the confirmation open, initial Enter activates Cancel and inserts nothing; Escape and outside-click behave the same as the paste/close confirmations. | Native functional | Yes |
| FD-05 | In the GUI SFTP file manager (issue #137): drag selected item(s) between the local and remote panes and confirm the same transfer requests the toolbar/rail buttons would queue are enqueued; drag files from Finder/Explorer onto the remote pane and confirm they upload into its current directory; drag files from Finder/Explorer onto the local pane and confirm the drop is rejected with a factual notice; attempt to drag a remote item out to Finder/Explorer/Desktop and confirm the current, documented limitation (no native OS drag-out; use the transfer buttons to download first). | Native functional + usability | Payload plumbing, enqueue rules, and connection/writability gating are automated; the native Finder/Explorer drag gesture itself (both directions) remains manual |
| FD-06 | In the GUI SFTP file manager's local pane only, right-click a single item and a multi-selection, choose "Reveal in Finder"/"Show in File Explorer"/"Open Containing Folder", and confirm the OS file manager opens focused on the expected item (single selection) or the first selected item (multi-selection); confirm the action is absent from the remote pane's context menu. | Native functional | Per-platform command construction is automated; actually observing the OS file manager focus/selection remains manual |

Pane-header layout has an automated production-widget check for long host
identities at 280/460/900 logical-pixel pane widths, both connected and
disconnected with Reconnect visible. Native Windows/macOS/Linux text scaling,
full-value hover hints and screen-reader delivery remain unqualified; the R36
Files captures below retain the older client’s actual overlapping header.

Selection-footer fixtures cover known zero/complete totals and omit bytes for
unknown, stale, mismatched or overflowing sizes while retaining the selected
count. Native Files metadata completeness and footer/help accessibility remain
manual; no new metadata query or permission follows from this presentation fix.

### Ordinary HOST rooted files server

The reviewed ADR 0067 HOST Files role is a bounded server/protected-consent
increment. Source fixtures cover distinct signed role 2, host/installation/
lifecycle scope, off/read-only grants, current-policy cutover and shared native
job bounds without selecting a daemon session. The typed configure/Enable path
retains exact consent and ordinary Disable preserves it. Desktop Settings now
offers default-off explicit folder/read-only/write consent and shows the exact
folder/permissions in foreground Enable review; edits require Disabled. Generic
and headless surfaces still refuse implicit hidden-policy changes. The shared
direct client connector is described below; top-level desktop/iOS file tabs
remain a separate tranche.
The Desktop composition and separate reviewed-delete increment are described
below. Rename, permissions, links and full SFTP-style parity remain queued;
existing v1 write permission does not grant those operations.

DT-05/DT-07 native acceptance remains pending: validate signed grant enable,
Disable/review/Enable root and write-mode changes, disabled/read-only refusal,
no session/terminal ownership effects, and in-flight publication whose response
is lost at cutover. Already admitted OS work can finish after revocation; retain
unknown publication/recovery evidence and never replay finish or infer rollback.
Exercise Windows reparse/Unix link boundaries and filesystem stalls with owned
fixtures when native resource admission permits. These source tests do not
qualify deployed helpers, packaged UI, accessibility or crash recovery.
DT-05 desktop consent usability/native: verify readable folder and permission
labels, spacing/keyboard access, default off and empty folder, exact existing
folder/write reload, no automatic account-mode widening, Dismiss/Cancel without
a new grant, Disabled-only edits and explicit review after folder/write changes.
Use actual compatible signed helpers for enable/re-enable; older helpers must
refuse file-enabled setup/update with actionable guidance. Keep off-consent
legacy setup unchanged. Static capability output is not endpoint readiness or
native file-transfer qualification.
Protected owner status/settings JSON can contain the private root; keep it out
of published qualification artifacts and retain only finite outcomes/public scope.

A [pinned native Mac-to-Linux read/write check](../validation/dev-tunnels/linux-files-native-readwrite.json)
qualifies normal Disable43→Disabled44→separate Enable45 with only the reviewed
write grant changed, Delete off and the same public test root. The Linux F9
foreground owner uses the existing authenticated HOST19/source566 bundle;
the Mac client is signed GUI777. Normal provider discovery, root enumeration,
readme preview, one new directory and a 1,872-byte upload/preview/download passed;
source, server and downloaded bytes have the same SHA-256. Selected remote Delete
remained disabled. Both GUIs exited normally; all 20 retained actors, catalog
records and original fixture entries were preserved. These mixed, pinned sources
qualify this functional increment only and do not add a desktop matrix case. The original captures retain the remote-header overlap and
missing remote size/modified metadata (selected footer shows 0 B). Direct native
Files delete refusal, root escape, revocation/cutover, uncertain or interrupted
publication, larger/recursive transfers, other OS combinations and packaged
accessibility/usability remain open; no mobile/MCP or full-release claim follows.

A separate [pinned native reviewed-delete check](../validation/dev-tunnels/linux-files-native-reviewed-delete.json)
keeps its first owner failure distinct from its client result. Normal
Disable45→Disabled46 and a delete-only grant Enable47 left the Linux HOST
Listening47, but the older F9 owner reported `after_manager_fence` Busy through
`service_start`; no Refresh, Start or Enable was replayed. After that captured
failure, a separately reviewed client-only phase used signed Mac GUI777 against
the already-running grant. Four server-backed entry reviews displayed the exact
owned R36 file and then its empty parent: Cancel initially had focus, explicit
Cancel preserved each target, and a fresh review/Confirm removed only that target.
Native readbacks preserved all 20 actors, full catalog and original three fixture
entries; both owned GUIs exited normally. This qualifies the bounded client
Cancel/Confirm function, not a successful owner first result or native execution
of the later source fix. The older client’s header overlap remains visible.
Direct denial, boundary/revocation/interruption, other OS combinations and broader
usability remain open; the desktop count stays eight, with no mobile/MCP or
combined-release claim.

### Rooted Dev Tunnels client engine

The ADR 0067 portable client and shared ordinary Files connector are bounded
prerequisites for #778 file transfer. Duplex fixtures cover the file engine;
actual SSH fixtures inject a provider route and exercise direct Files proof,
fresh lifecycle scope, Off/read-only, stale/pinned scope, account cancellation,
sibling isolation and aggregate permits without daemon/Control inventory.
Scripted account cutover prevents upload chunks/finish and preserves uncertain
late finish without replay. These fixtures do not authenticate with the real
provider or native vault. The separately published Desktop records below cover
selected real-provider, native grant and file-manager paths on attributed
cohorts. Mobile Files and wider staging, publication and revocation qualification
remain open. Before marking DT-07
client integration accepted, validate those separate boundaries with owned
roots, including cancellation and uncertain publication without replay. These
source fixtures do not change existing native evidence or complete #778.

### Desktop Dev Tunnels Files client

DTFILES-01 missing-folder recovery (native evidence pending): after a successful
allowlist listing, enter a missing location-relative folder. The folder error
must keep allowed-location navigation available, preserve the account/host
scope, and block upload/new-directory/Delete from the stale snapshot. An explicit
location selection or refresh must obtain a fresh successful listing before
mutations become eligible. Separately verify true transport loss and account or
HOST retirement still withdraw readiness and physical labels. No automatic
retry, grant change, physical-label authority parsing or transfer replay.


`DTFILES-01`–`04` / DT-07 cover the Desktop composition separately from the
portable connector. Desktop 0.17.27 includes the host's reviewed folder
grant and the client’s Dev Tunnels Files profile. The [graphical components](../validation/dev-tunnels/files-native-0.17.24.json)
record pinned native transfer, mkdir and preview results across Linux, macOS and
Windows hosts. The [provider boundary components](../validation/dev-tunnels/files-provider-native-components.json)
add read-only and write-with-Delete-off refusals on those three host platforms.
Each record identifies its exact GUI, HOST and SDK sources and retains its
first results.

On a server advertising display-root metadata, verify the remote breadcrumb
shows its full physical root plus child names. Up is disabled at the configured
root, while breadcrumb requests and the inline path editor stay virtual. An
older server shows Shared folder; ordinary SFTP labels are unchanged. Retire
the account and verify stale labels/readiness cannot return. These corrected
presentation checks remain native-pending.

The remaining combined-release qualification includes the no-daemon host
baseline, broader recursive bounded plans and exact reviewed replacement.
Exercise create/Keep Both races, explicit Skip/cancel, owner-close while Finish
is held, account/scope retirement, late completions and disconnected workspace
restore.
Do not retry an unobserved publication. Confirm that remote delete is unavailable under an old write-only grant,
rename and permissions remain unavailable, and old terminal/Control behavior is
unchanged.
Wait beyond the server's 30-second idle deadline while browsing/previewing,
then start the first transfer. Verify both independent streams stay live. Lose
a transfer Ping while a collision is pending: only that Files tab should become
disconnected, with queued/collision work cancelled, siblings preserved and no
automatic reconnect/replay. Paired actual-server and held-Pong CPU regressions
cover this boundary; source-current packaged/native repetition remains open.
Capture actual queue/error/read-only UI, keyboard/accessibility and narrow
layouts; automated fixtures/builds are not packaged/native acceptance. Full
remote command parity needs additional explicit consent/protocol work; Mobile
and the wider #778 queue remain open.

### Reviewed Desktop Files deletion

DTFILES-04 / DT-05 / DT-07 have pinned native file and empty-folder
Cancel/Confirm evidence on [Linux](../validation/dev-tunnels/linux-files-native-reviewed-delete.json)
and [macOS and Windows](../validation/dev-tunnels/files-native-0.17.24.json).
The [provider boundary components](../validation/dev-tunnels/files-provider-native-components.json)
also record Delete refusal when write was granted with Delete off. The broader
multi-entry and packaged matrix remains open. With owned roots only, verify the
separate default-off delete toggle, read/write prerequisite, exact
root/read/write/delete foreground review and Disabled-only changes. Existing
write-only grants must not delete. The separate authenticated
static helper feature probe must refuse unsupported helpers before setup/update
effects; it proves compiled support, never a permission grant or endpoint readiness.

On Windows/macOS/Linux select mixed regular files and empty folders (maximum 8).
No confirmation appears until every exact entry/parent is retained; Busy or any
partial-review failure closes all prepared handles and leaves transfers usable.
Verify actual reviewed metadata and initially focused Cancel, cancellation during
preparation, changed folder/selection/account refusal, and no late dialog after
retirement. Confirm once, then inspect only reviewed objects removed, nonempty
folders/new children refused atomically, links/reparse points refused and unrelated
siblings preserved. Exercise changed public names, reserved-capture substitution,
restore collisions, root/scope cutover and lost result after native removal.
Retain confirmed count, unknown current target, untouched remainder and bounded
virtual recovery locator separately; never replay an unobserved delete. Unix
reserved captures/trusted parents are the namespace boundary, not an atomic
identity-conditional unlink guarantee against arbitrary same-user OS writers.
Native permissions and ACLs must not be repaired to pass a fixture. Confirm old
Open2 clients still browse/transfer and cannot invoke deletion even when the host's
new policy permits it. No automatic downgrade/reconnect/fallback is permitted.
Portable/framed/rendered fixtures and Windows metadata compilation do not qualify
native Windows execution, packaged UI, accessibility or usability. Full remote
rename/chmod/link parity, larger/recursive delete and Mobile remain queued.

### SFTP owner cancellation

Windows local-download cleanup is a scoped part of #778 item 17, pending native
qualification. Using ordinary owned download folders, interrupt a GUI and text
download before publication and confirm the exact created output disappears;
a similarly named unrelated file and replacement leaf/ancestor must survive.
Interrupt publication separately: preserve either the temporary or already
published output and report uncertainty. Retain original copy/cancel outcomes
when cleanup fails and the existing two-second teardown bound. Portable
regressions cover publication fencing and error preservation; Windows fixtures
cover exact handles, replaced leaves, Windows refusal to rename an ancestor
while the download handle is retained, and canceled creation handoff. Remote uploads and
crash/restart cleanup remain open; no suffix/age/size-based scavenging is allowed.

Unix local downloads additionally use a retained parent and exact file identity
for cleanup before publication. In an owned ordinary download directory, cancel,
fail or close a GUI/text download: the owned partial must disappear while a
similarly named sibling survives. Replace the leaf with a regular file or symlink:
preserve the replacement and moved original, and report unconfirmed cleanup.
Move the selected ancestor and create a replacement directory: cleanup must touch
only the retained original directory, and the publication fence must refuse the
changed public path. Change only the owned test parent's trust permissions:
creation remains usable but cleanup must preserve/report the uncertain partial;
never repair a real user's permissions or ACL. Compare an ordinary same-parent
exclusive creation with completed downloads under real umask/default-ACL settings.
A canceled creation handoff must wait for actual owned cleanup, bounded by the
existing two-second owner deadline. Unix native/default-ACL and packaged UI
qualification remain pending; automated owned-filesystem fixtures do not prove
atomic deletion against hostile same-user/root writers. Remote uploads,
unprovable parents and crash/restart recovery remain open under item 17.
Do not count these source fixtures as packaged native or accessibility evidence.

For remote uploads, lose the OPEN reply after an owned server has created the
file. Text SFTP must retain the original failure with the exact uncertain path;
the GUI queue must show cleanup uncertainty before the original item failure.
No REMOVE or retry may occur. Repeat with an explicit permission refusal: do
not claim owned output. In-process protocol tests cover lost replies, generic
server Failure, definitive refusals and cancellation while OPEN is pending,
including preserved partial/sibling bytes. Native notification visibility
remains unqualified; verified remote deletion/resume and crash recovery remain
open under item 17.

| ID | Workflow and oracle | Evidence class | VM automation candidate |
| --- | --- | --- | --- |
| SFTP-01 | Using owned local/remote files, close GUI and text SFTP during connection/trust, browsing/metadata/Markdown reads, copying, and approved replacement. Keep a sibling shell usable. Verify interrupted operation handles retire, cleanup has a two-second grace, uncertain local/remote partials are preserved and reported for manual inspection, and uncertain replacement output remains recoverable. Introduce a destination during copying: its preserved-temporary notice must not prevent Replace, Skip or Keep Both. Move a GUI SFTP tab between windows before closing it: an incomplete-cleanup dialog must reach its current window without replacing another active error. Exercise replaced leaves/ancestors, stalled blocking filesystem work, full notice queue, whole-window close and final packaged process quit; distinguish requested cleanup from confirmed completion and check content-free diagnostics when no window remains. | Automated ownership/model + real loopback; native functional + accessibility/usability pending | Connect wait/observation drop, trust rejection, stalled text download/transport close with a reported partial, queue-independent cancellation, replaced local leaves and Unix ancestor symlinks, retained local/remote partials, late-collision choices without losing recovery output, interrupted replacement, unrelated-work continuation, two-second timeout, non-waiting text runtime retirement with a real blocked task, moved-window notice delivery and bounded notification fallback are automated. Windows reparse-point fault injection, packaged close/quit ordering, surviving shell/window behavior, diagnostic visibility and error-dialog keyboard/screen-reader usability remain manual on Windows/macOS/Linux. Process exit and already-sent server operations cannot be treated as rollback guarantees. |

### Text-mode SFTP input

| ID | Workflow and oracle | Evidence class | VM automation candidate |
| --- | --- | --- | --- |
| SFTP-02 | In an owned text SFTP session, paste a command above 256 KiB, including one whose trimmed prefix would be valid. Finish with CRLF or Ctrl+C, then run a small valid command. No prefix or fragment may execute; refusal must be visible without disconnecting. Exercise a chunk-split CRLF and UTF-8 scalar, Backspace/Delete, cancel after a large paste, and briefly blocked frontend delivery. Confirm SSH-shell input is unchanged. | Automated byte/state, metrics/notifier and owned real-loopback; native keyboard/refusal visibility and usability pending | Exact 262144-byte acceptance, overflow/refusal across 64 KiB chunks, allocation release, UTF-8 byte accounting, bounded scalar lookback, backspace reclamation, retained/coalesced notice identity under a full event queue and retry during awaited I/O are automated. The real loopback records remote mkdir requests and proves only the next valid command executes. Native paste/keyboard gestures, transcript clarity and accessible refusal feedback remain manual on Windows/macOS/Linux. |

### File-manager breadcrumb bounds

`SFTPG-01` / `SFTP-03`: long Local and Remote paths must remain inside the
fixed-height toolbar, above the filter and New directory/Delete controls. The
horizontal viewport initially shows the current end; ancestor navigation and
full-path editing retain their existing actions. Empty-background double-click
still opens the full path editor. Headless production-pane checks cover both
panes at 280/330/460 logical pixels and 1×/2× scale, including that pointer action.
The old native Linux 752×516 Files capture demonstrated wrapping over the lower
controls; it is a retained counterexample, not acceptance of the correction.
Native horizontal-wheel/touch, keyboard reachability and narrow-pane visual
qualification remain under the existing SFTP scenarios on each desktop OS.

### SFTP directory creation and deletion

| ID | Workflow and oracle | Evidence class | VM automation candidate |
| --- | --- | --- | --- |
| SFTP-04 | On Local and an owned SFTP Remote, use New directory with a Unicode/spaced child name, invalid traversal/reserved names and an existing destination. Review actual side/endpoint/parent. Select owned files, symlinks and empty folders; Delete must focus Cancel and list exact paths, with no operation before confirmation. Cancel leaves them intact. Confirm removes only reviewed leaves, preserves link targets and refuses non-empty directories. Change selection/folder/connection during review; it must refuse rather than retarget. Saturate command admission, lose the connection during an operation and close the owner: inspect explicit partial/uncertain results, refresh/reselect/reconfirm without automatic replay. Local operations must still work while Remote awaits retry. | Automated owned filesystem/UI and in-process SFTP + native functional/visual/accessibility pending | Production modal geometry covers 320/460 logical-pixel windows with long folder/target names and retained button padding. Portable tests cover child admission/no-overwrite, real Local file/empty-dir/link semantics, observed changed-target refusal, stale directory events/selection/connection, both production buttons/dialogs and inert Cancel/full admission. The in-process SFTP fixture covers LSTAT and one link removal preserving target bytes. Native OS permissions, packaged keyboard/screen-reader/DPI behavior, real remote disconnect/partial-batch presentation and concurrent external path replacement remain manual; no atomic inode-conditional delete or rollback claim. |
| SFTP-05 | Using owned GUI SFTP fixtures, interrupt an upload after exclusive OPEN and during publication, then restart the packaged app. Review the saved verified endpoint, temporary path and optional final path without connecting. Copy the report, close/reopen the list and dismiss a live notice; verify retention. With another window/process owning an active upload, acknowledgement must refuse; after owner exit, confirm local acknowledgement and verify no server operation. Fill the bounded report store and verify new upload refusal before OPEN without evicting old reports. | Portable report store/process-kill, protocol/headless checks and pinned Linux development / packaged macOS and Windows orderly-recovery components; wider native qualification pending | Automated checks cover atomic checkpoint refusal, zero OPEN and zero publication effects, cancellation, retained uncertainty, no-overwrite local reports, capacity/byte limits, endpoint separation, active cross-process locks, crash/reopen, report-only central UI actions and unchanged Completed after retirement failure. Other packaged restart/failure cohorts, real server loss, short-window path/copy readability, multiwindow interaction and accessibility remain manual. Reports do not establish safe remote delete or resume. Explicitly inspect a saved report with no connected SFTP tab, the wrong selected endpoint/key, an active owner, and a changed generation: require clear guidance or refusal and no new connection. With the exact selected connected endpoint, inspect a normalized absolute parent, and require copy/manual guidance for relative, drive-only or ambiguous server paths, then require the exact unique visible regular file to be selected and revealed without changing the filter. Missing, duplicate, directory, symlink, other or filtered targets must clear unrelated selection and retain the report with guidance. Navigate while the report reloads or its listing is pending, including away and back: late inspection must not replace newer folder/history/selection. Separately review ordinary confirmed Delete and explicit local acknowledgement. One pinned Linux development-cohort kill/restart → report → same-key inspection → manual confirmed deletion → separate local acknowledgement passes in the native record below. Packaged all-platform qualification, physical keyboard/accessibility, actual server failure and path-replacement behavior remain open. |

### Linux SFTP native component record

The [23 November record](../validation/sftp/linux-native-recovery-2026-11-23.json)
qualifies Local/Remote New directory, Delete Cancel and separate Confirm, plus
two-file Skip All and independent Replace All batches. One real mid-write GUI
crash retained an 83,034,112-byte partial. A second GUI using the same private
recovery-data root showed its original inactive report before connecting.
Normal same-key SFTP connection and explicit inspection selected that partial;
a named ordinary Delete removed it while retaining the report, and a separate
local acknowledgement cleared the report. Original screenshots remain private;
the public record identifies their hashes.

This is a Linux development-build component against the existing system SFTP
server in the same VM. The first GUI was deliberately killed; the second exited
normally. It qualifies neither server-loss/publication-time failure nor automatic
cleanup/resume, packaged all-platform recovery, clipboard/accessibility checks,
or Dev Tunnels Files. The wider `SFTP-04`/`SFTP-05` inventory above remains open;
the earlier unqualified profile-picker attempt and original harness refusals are
retained in the attributed private receipts. The screenshots predate the
breadcrumb correction and do not qualify it.

The [packaged Mac26 forwarded-SFTP component](../validation/sftp/macos-forwarded-native-controls-0.17.26.json) qualifies a 24-byte download, Unicode/spaced folder creation and reviewed Delete Cancel/Confirm with normal cleanup. It uses a temporary loopback SSH forward; direct LAN and the narrow toolbar remain unqualified. Its original images retain the long-path/status overlap and do not qualify the later layout fix.

The [signed Mac27 orderly-recovery component](../validation/sftp/macos-orderly-recovery-native-0.17.27.json) qualifies ordinary Cancel and normal restart against an isolated forwarded SFTP fixture. An 8 MiB upload left a stable 2,359,296-byte partial and no final file. The restarted app showed its original report before reconnecting; Inspect selected the partial, a separately confirmed Delete removed it, and separate local acknowledgement cleared the retained report. Both app instances exited normally. The original display was restored, and the protected host state was preserved.

This Mac component does not qualify abrupt process failure, lost publication completion, server loss or direct LAN transport. Its retained validation images are derived target-window crops; full guest frames were not retained. It does not qualify full-desktop or pixel fidelity.

The [signed Windows ARM64 0.17.27 orderly-recovery component](../validation/sftp/windows-orderly-recovery-native-0.17.27.json) covers ordinary Cancel and normal restart with an isolated, forwarded SFTP fixture. An 8 MiB upload left a stable 4,325,376-byte partial. The final file stayed absent. The restarted app displayed its saved report before reconnecting. Inspect selected the exact partial, and a separate confirmed Delete removed it. The report stayed visible until local acknowledgement cleared it. Both signed app instances exited normally. The fixture and forwarding listeners closed, and the protected Windows host and sessions were preserved.

The signed macOS and Windows results cover orderly cancellation before publication. Forced crashes in packaged cohorts, actual server loss, interruption during publication, lost publication acknowledgement, direct LAN, accessibility, and the other SFTP-05 refusal cases retain their own qualification status.

This Windows result qualifies its attributed signed desktop cohort, not the new mobile Files client.

The [packaged Windows24 direct-SFTP component](../validation/sftp/windows-direct-native-controls-0.17.24.json) separately qualifies an exact 24-byte download, Unicode/spaced directory creation and Delete Cancel/Confirm over the direct VM LAN route. The disposable key and temporary public grant were removed after normal app/job drain; original three-VM state was preserved. Full-background screenshots remain private. Narrow layout and interruption/recovery are not qualified by this component.

### SFTP GUI backlog and transfer history

For `SFTPG-02`, the production drawer paint regression checks both percent and
byte bars at 320/640/1180 logical-pixel widths and 0/25/50/100% progress: finite
panel bounds, retained inner padding, contrasting remaining tracks and correct
filled widths. The long-path paint regression also checks non-overlapping state/path glyph bounds inside the padded drawer at 180/320/780/1076 logical pixels, including the stacked fallback. Review the normal and narrow transfer gallery captures; native
Windows/macOS/Linux DPI, short-window scrolling and live-transfer visual
usability remain manual. This layout fix does not change transfer admission,
collision decisions or partial-file ownership.

`SFTP-03` also covers the shared per-worker recursive-planning allowance:
with owned directory trees, pause one copy at a collision, exhaust admission
with another, and verify visible failure without disconnecting browsing or
discarding the existing paused decision. Progress/resume/cancel followed by
Retry must work. Aggregate limits, actual-owner release, bounded local
enumeration, real in-process paged SFTP refusal/closure, sparse capacity
retirement and changed-row snapshot work are automated. Native failure/Retry
presentation, keyboard/focus and assistive-technology behavior remain pending.
The 64-MiB metadata proxy does not establish total process/RSS bounds or
ordinary browsing-snapshot admission.

For remote-to-local name refusal, `SFTP-03` also checks that the failed root
row has a readable, actionable reason without a collision prompt or cleanup
notice; an ordinary queued transfer and subsequent browsing must still work.
Use only owned fixture names and destinations, never real system directories.
Filename and checked-join safety belong to deterministic backend coverage;
native failure/Details readability and keyboard/screen-reader delivery remain
pending on Windows/macOS/Linux.

Explicit batch conflict actions reuse the existing engine: portable GUI tests
exercise Skip all/Replace all versus single-item scope in upload and download,
backend type/batch filtering, and direction-correct Local/Remote labels. An
engine fixture resolves both paused conflicts with Skip or Replace while an
already-paused separate batch requires its own decision in both directions.
For `SFTPG-03`, native narrow-dialog layout, keyboard/screen-reader clarity and
full/closed admission remain manual `SFTP-03` qualification; partial cleanup
and restart/resume behavior are unchanged.

| ID | Workflow and oracle | Evidence class | VM automation candidate |
| --- | --- | --- | --- |
| SFTP-03 | With owned files, finish more than 128 GUI transfers, including failures, while another item remains running or collision-paused. Retain the latest 128 finished records by finish order, preserve ongoing decisions, and show the retired-record count. Verify pre-start collision/Skip/failure rows remain visible. Scroll to recent failures and use Retry/Cancel/Clear in wide, narrow and short windows. Saturate the command bridge: navigation must preserve path/history/scroll/loading, a rejected reconnect must preserve connection/spinner state, a rejected drop must not claim success, a rejected Markdown read must preserve its previous request, and a refused collision decision must remain available. With more than 64 pending or paused rows, header Cancel must refuse the whole action when full and retry using one free slot. Close with the event bridge full; owner cancellation and the documented cleanup policy still apply. | Automated storage/admission/order/lifetime; native functional + accessibility/usability pending | Exact 64-command/128-event bounds, 64-event polling with repaint continuation, 256/257 batch admission, failed-history retirement, late completion, active-row preservation, duplicate finish/index consistency, exceptional capacity release, progress identity/barriers, refused navigation/reconnect/drop/Markdown state, queue-recovery navigation, full-event-queue owner cancellation and local-producer receiver retirement are automated. Compositional admission/history and real engine collision-before-start/Skip regressions cover missing-row paths; backend refusal creates no phantom history. A production header click covers whole-action refusal/one-slot retry for 96 rows, real engine cancellation covers 96 paused collisions, and manager-state admission covers 1,024 items across batches plus later-work ordering. Native long-history drawer reachability, collision-decision interaction under saturation, OS drop gestures, short-window/high-contrast notice readability, keyboard and screen-reader delivery remain manual on Windows/macOS/Linux. Rows are bounded and scrollable, not virtualized; queue counts do not prove total payload-byte bounds. |

### Interactive-surface performance

The [interactive-surface performance probe](../validation/terminal-performance/README.md#editor-markdown-and-sftp-ui-construction)
automates synthetic release UI-construction and tessellation measurements for
the editor, Markdown Preview/Source and both SFTP panes. Deterministic
regressions cover virtualized directory scrolling through the last row,
whole-list selection/filtering, Open File activation, Save As selection and
overwrite wording, editor syntax/Find formats and clipped wrapped line numbers,
and Markdown source-cache reload/UTF-8 behavior. Markdown Find additionally
checks complete ordered Unicode/multiline positions and indexed
Preview/Source highlighting against a full-scan format oracle. The release
probe includes both Find-heavy views and a separate 20,000-match single-line
query measurement; no Markdown matches are discarded to achieve the result.
Four further scenes isolate Preview headings, prose, code and tables. A
complete constrained-layout oracle checks table-galley reuse across fractional
wrap widths, DPI, Unicode, empty cells, styles and Find; ordinary table width
and wrapping regressions remain in place. Separate production-widget gallery
comparisons cover visible presentation, not native latency.
The render-local code-header Copy caption has an ordinary/prepared oracle over
the actual outline-disabled 400-section fixture: complete clipped shapes,
accessibility nodes and live response IDs/rectangles, cold/warm and
width/font/theme/scale/content changes, selection, tail navigation and exact
distinct-fence Copy payloads. This extends CPU evidence for MD-04 and EDIT-09.
The matched synthetic comparison and adverse controls are recorded in
[`milestone-progress.md`](milestone-progress.md#preparing-a-repeated-code-header-caption-without-retaining-document-layout);
actual input identity and final shape/vertex parity are not pixel or native
input/clipboard/screen-reader qualification.
This extends automated evidence for SFTPG-01, EDIT-04/05/06 and MD-04/06;
it does not qualify native scroll/input latency, GPU presentation, transfer
throughput, screen-reader navigation or the FD-05/FD-06 native drag/reveal
gestures.

The outer editor surface also uses the existing guarded textureless panel
painter on eligible WARP frames. A deterministic regression compares the actual
editor with ordinary rendering at two sizes and 100%, 125%, and 200% scale,
and verifies callback execution and opacity fallback. These deterministic
comparisons passed locally, preserving layout and pixel semantics;
it does not establish native responsiveness. A live release-mode Markdown
probe on the devbox has reproduced slow scrolling and view changes, but its
screen-capture/WM_NULL observation intervals are upper bounds, not exact
input-to-display latency. Native matched before/after, full selection, About,
accelerated-device and mixed-DPI follow-up remain required.

An additional root-panel route now covers the actual multiline widget's large
opaque untextured backgrounds: clipped coverage must reach one eighth of the
root viewport, and each pass admits at most sixteen callbacks. Small controls
and terminal cells remain ordinary. A real 200-line text-editor framebuffer
comparison proves plugin execution, pixel equality at 100%, 125% and 200%, and
opacity fallback. About/Open File/Save As reuse their ordinary Modal widgets
while guarded owned dimming/shadow/frame geometry uses the existing painter.
Modal comparisons preserve pixels and response identities across scale,
colored dimming, transforms, nonzero origins, absent renderers, translucent or
shadowless frames, and ambiguous candidates. These add automated fidelity
evidence for WIN-05, LAUNCH-11 and EDIT-09; native usability remains open.

App-level terminal-history regressions now cover Escape cancellation of Save
As on a 200-line synthetic frozen snapshot, both with and without focused
filename input; reopening and explicit Cancel; and abandoning a dirty-close
Save As continuation without discarding or publishing the snapshot. These
cover the recovered cancellation path for PAL-05 and EDIT-09, not native
responsiveness. Native WARP follow-up must include this small plain-text
history workflow, Save As open/readiness/navigation, Cancel and Escape, and
usable editor input afterward. A forced process disposal is a failed recovery,
never successful dialog dismissal.

The checksum-pinned shared egui selection repair adds automated exact
anchor/endpoint and semantic Copy evidence for EDIT-09 and MD-04: 70 cases
cover separate/combined within-widget events, forward/reverse/Shift drags,
Unicode/translation, disabled/clipped/modal ownership, real Preview/Split
prose/table cells and ordinary cross-paragraph selection. Native drag delivery,
OS clipboard routing and complete cross-widget batching remain manual/open;
the deterministic evidence does not qualify near-idle WARP responsiveness.
The fresh optimized post-repair probe is blocked at native foreground/cursor
readiness on the current desktop; neither attempted setup reached interaction.
No new Save As dismissal or native selection acceptance is claimed.

An optimized native WARP probe now also exercises the actual history-export
command from an owned 200-row PTY child (10,600 bytes, plus a final empty line).
With ordinary-coalesced native movement packets, semantically inspected
captures verify owned-directory navigation/Up, Cancel, reopen/Escape and
post-dismissal input while preserving the dirty untitled snapshot. Earlier
cursor-teleport navigation/Cancel failures are retained as adverse harness
evidence, not accepted product defects or dismissal. Two matched pairs,
repeated in reverse order, observed approximately 2.1-5.0 seconds for history
Save As controls versus 0.28-1.08 seconds with guarded painting; both preserve
navigation, cancellation and post-dismissal input. These observer-inclusive
upper bounds do not qualify final usability. Inspected About captures verify
opening, mouse Close, Escape, license expansion and license scrolling; the
unexpanded content fits and is not expected to scroll. One short plain-text
drag retains three characters through release in widget-state diagnostics;
exact anchor/endpoint and clipboard acceptance remain open.

A separate 114-line Markdown native control verifies Preview/Edit/Split and
actual source/preview scrolling with table content visible. Candidate/control
intervals overlap, with adverse outline positioning and short-drag evidence
retained rather than accepted. Host attribution separates approximately 1-2 ms
UI construction from recurring 80-130 ms active surface acquisition, but does
not identify GPU work or reproduce the owner's near-zero-CPU freeze. This
does not establish overall responsiveness, clipboard behavior or
accelerated-device equivalence. A subsequent actual-history first-save probe
entered a fresh owned filename and clicked Save: inspected captures show the
sheet closed and editor Saved, and independent readback exactly matches the
controlled 200-row, 10,600-byte snapshot. This adds native fresh-local-file
evidence only; protected replacement and remote publication remain open.
Forced test-process disposal afterward is not a modal-dismissal or clean
application-shutdown oracle.

The same probe now retains preparation and all eight warmup-frame timings,
plus a separate warm Rust syntax-constructor diagnostic. This exposed repeated
query compilation during fenced-code loading, rather than steady rendering.
Per-language query reuse, independently compiled span equivalence, document
revision/bound isolation and fenced-block isolation extend automated evidence
for EDIT-16 and MD-04. The recorded Markdown improvement follows Rust editor
initialization; first-ever language compilation and native open latency remain
unqualified. A control-first reverse-order attempt stopped on the editor's
`ParseFailed` guard and is retained, not counted as a successful unhighlighted
sample. See the probe record for both completed and aborted sequences.

Full in-memory fenced-document loading is measured separately at 200, 2,000
and 4,000 JSON entries, with every entry required to retain string and number
highlighting. Forward line projection is checked against the former full scan
for Unicode, multi-line spans, newline boundaries and real grammar output.
The larger 8,000-entry stress series remains separate: it stopped on a
highlighting guard, and a syntax-only diagnostic reproduced `ParseFailed`
without invoking the Markdown projection. The existing parse budget remains;
these results neither qualify that stress case nor native document-open
latency.

### Terminal-content search

| ID | Workflow and oracle | Evidence class | VM automation candidate |
| --- | --- | --- | --- |
| SRCH-01 | Open find via `Ctrl+Shift+F`/`Cmd+F` and via the command palette ("Find in Terminal…") on an active session with scrollback and live-screen text; query focus is granted immediately and typed input reaches the query field rather than the PTY. | Native functional | Yes |
| SRCH-02 | Search a term present in retained scrollback and a term present only on the live screen; both are found without spanning a row boundary; case is ignored; navigate forward/back with Enter/Down and Shift+Enter/Up, including wraparound past the last/first match. | Functional | Yes |
| SRCH-03 | Search a term with no matches; the bar shows `No matches` rather than a fabricated `0 of 0`, and Copy while a match is current still requires an explicit terminal selection (no implicit copy of the match). | Functional + privacy | Yes |
| SRCH-04 | While in alternate-screen mode (e.g. a full-screen pager), confirm search only covers the visible alternate-screen content and does not surface primary-buffer text. | Functional | Yes: fixture with alt-screen program active |
| SRCH-05 | With a match selected, produce new output that grows and then saturates scrollback, plus live-screen-only edits; confirm results refresh after output settles and during sustained output, surviving selections retain their content row through eviction, and navigation reveals the current result without sending input to the PTY. Repeat after output in an unfocused split pane and after buffer replacement. | Functional | Yes |
| SRCH-06 | Press Escape while the find bar has focus; query and result state clear, terminal keyboard focus is restored, and no Escape byte reaches the PTY. | Native functional | Yes |
| SRCH-07 | Confirm there is no in-grid highlight of matches (disclosed scope reduction); the only indicators of match location are the `N of M` counter and auto-scroll-to-match. | Visual + usability | Human judgment of documented gap |

### Native platform, appearance, and accessibility

macOS interactive evidence uses
[`run-macos-development.py`](development-handoff.md#macos-interactive-development).
Its opt-in `--check` automates exact owned development identity, non-generic icon,
visible window, normal Launcher-only Quit and surviving-helper detection, with
retained JSON/log evidence. It does not inspect unrelated windows/process
arguments. A timed-out readiness probe may inspect the same owned process again
within the original startup deadline; it never relaunches the app or retries
identity failures. Normal Quit retains its separate bound. It does not grant
permissions or qualify signed packages, dirty/live-session
consent, Services, or resolution of background/App Management notifications
([#631](https://github.com/fes/fesTerm/issues/631)). `NP-03`, `CP-09` and `CP-11`
retain their remaining native/manual boundaries.

| ID | Workflow and oracle | Evidence class | VM automation candidate |
| --- | --- | --- | --- |
| NP-01 | Drag, double-click, minimize, maximize, restore, snap/tile, system-menu, and close custom chrome on each supported compositor. | Native functional | Partly; OS window-state APIs provide oracle |
| NP-02 | Move through scale factors and monitors; chrome, menus, modals, icons, text, and terminal remain aligned without clipping or unintended resize. | Native visual + usability | Screenshot sequence plus window/grid metadata |
| NP-03 | Verify macOS native menu dynamic labels/states, responder-chain Copy/Paste, Services/Hide/Quit, and absence of duplicated in-window native controls. | Native functional | Yes with Accessibility API; Services remains manual |
| NP-04 | Traverse every surface keyboard-only and with UIA/Accessibility/AT-SPI; names, roles, states, focus order, restoration, and icon tooltips are accurate. | Accessibility | Partly automated semantic assertions; screen-reader comprehension human |
| NP-05 | Review compact blue-graphite palette, active/inactive contrast, status semantics, icon legibility, embedded JetBrains Mono and the three downloaded optional terminal families with ligatures off/on at supported scales, owned monochrome/color emoji fallback boundaries, and Inter application typography. Confirm Agency-style emoji remain aligned next to ASCII at each scale and that the color/monochrome control is understandable. | Visual + usability | Unicode 15.1 corpus tests, presentation-policy and cache-work tests, cold/warm Criterion workloads, reviewed Windows/Linux snapshots, and scheduled three-platform native emoji smoke automate geometry and color-texture submission coverage. Smoke startup/persistence regressions protect the controlled fixture from workspace restoration; CI isolates configuration and imposes an external deadline. Native pixel-level color appearance, scale judgment, optional-font acquisition presentation, and control comprehension remain human |
| NP-06 | Use IME composition and representative non-Latin/fallback scripts; composition commits once to its owner and cancels on session/focus changes without leaking pre-edit text. | Native functional | Platform-specific driver possible; human confirmation retained |

### Configuration, persistence, and future transports

| ID | Workflow and oracle | Evidence class | VM automation candidate |
| --- | --- | --- | --- |
| CP-01 | Load valid, missing, and invalid configuration; reload reports truthfully while existing sessions remain alive. With a rejected startup file, let an automatic update check finish and change workspace metadata: the original file must remain byte-identical. Repair it externally and restart before saving; stale defaults must not overwrite the repaired profiles. | Functional | Yes: isolated fixture files; rejected-startup save admission is automated |
| CP-20 | With a disposable configuration and controlled post-install save fault, observe an unknown-outcome warning in every live window, including one opened after earlier notices were delivered; verify a later automatic save is blocked and inspect the file and retained candidate resources. Exercise busy and poisoned gates, a closing origin, and failed destination cleanup separately. Reconcile manually and restart the entire application. Never fault or delete a real credential. | Native functional + usability + storage safety; pending | App-level deterministic fixtures model faults and notices, not native filesystem namespace, secret-store lifetime, restart recovery, or alias safety. |
| CP-02 | Save/restore workspace metadata; tab order/focus/profile identity restore, SSH requires authentication, and no runtime state, terminal content, or secret is persisted. | Functional + privacy | Yes: artifact inspection |
| CP-03 | Exercise native secret store available/locked/unavailable/failure states; saved-password and saved-private-key flows store only opaque references and expose actionable non-secret feedback. | Native functional + usability | Disposable put/get/update/delete lifecycles are scheduled for Keychain, Credential Manager, and Secret Service; locked/unavailable presentation and saved-profile usability remain manual |
| CP-04 | Configure/discover/open/close/reopen Serial devices including missing, busy, and permission-denied adapters; history, inspector line settings, and exclusive ownership follow session rules. | Native functional + hardware/permission validation (config parsing, app-layer failure paths, and Linux `socat` loopback are automated) | Linux virtual tests cover ordered bidirectional traffic, bounded shutdown/reopen, disconnect, busy/non-TTY/missing failures; Windows/macOS hardware and native permission states remain manual |
| CP-05 | In signed packaged builds, review Check for Updates, current/available/failure states, explicit download and install/restart transitions, restart consent with live sessions, signature rejection, and package-managed guidance. Publish a newer release after discovery and again after download: each action must refresh, display and directly select the latest eligible version, verifying new bytes before install. Same-version refresh reuses verified bytes. Offline/withdrawn/older/invalid releases or verification failures must leave sessions running, with a retryable error and no cached-version install. Cancelling restart consent must leave the verified update installable; confirming must install, exit once without a second quit prompt, replace, and relaunch. Developer/incompletely configured builds must expose no network action. Track native release/update evidence in [#62](https://github.com/fes/fesTerm/issues/62). | Native functional + visual + security | State-machine freshness, same-version reuse, fail-closed refresh/verification, live-session consent/cancellation, one-shot authorized close, and eligibility rules automated; signed cross-platform replacement/relaunch and failure evidence pending |
| CP-06 | Validate the standalone Markdown viewer against `docs/markdown-viewer-design.md` using GUI SFTP: open a bounded remote Markdown snapshot tied to the verified host identity; exercise Preview/Source, Find (including offscreen fenced code), outline, inert raw HTML/resource policy, accessibility/focus, return-to-prior-surface behavior, and truthful unsupported reload after reconnect. Saved-local opening, editing, reload/conflict, and relative images belong to CP-15. | Native functional + visual + accessibility + security | Remote fixtures, bounds, host identity, error-state probes, and shared-renderer regressions are automated where transport ownership permits. CPU regressions cover offscreen code-byte/Find navigation, wrapped-code geometry/offset, selection, raw Copy payload and keyboard activation. Bounded outline preparation compares visible wrapped ink, response/accessibility identities, unchanged/scroll/width/scale/font/revision controls, cap overflow and offscreen navigation; shared Preview heading-position reuse is structural evidence only. Retain human review for native clipboard delivery, readability, focus, and screen-reader behavior. Native latency/GPU Markdown drawing is not qualified by these CPU counters. Table-cell byte navigation remains a separate unimplemented gap |
| CP-07 | In two live sessions, zoom each to a different size through shortcuts and palette, switch repeatedly, reset one, move across DPI scales, and confirm only the active terminal grid changes while chrome, profile configuration, bottom/history anchoring, and the other session remain stable. | Native functional + visual + usability | Automate point-size/session-state assertions and resize-probe sequence; retain multi-DPI visual review |
| CP-08 | Enter and exit Focus Mode from the palette with a live session; confirm chrome/footer hide and restore without changing the active session or zoom, the hint is readable, Escape reaches the terminal without exiting, exceptional overlays remain available, and switching to a non-session surface exits safely. | Native functional + visual + usability | Automate state/focus/grid assertions and screenshots; retain native window-control/accessibility review |
| CP-09 | Open About from Launcher, Settings, and a live session at ordinary/narrow sizes; verify exact version/build/OS/architecture copy text, source link, license disclosure, no session/path/host/settings leakage, installation-appropriate update controls, keyboard reachability, and Close/Escape focus restoration. On each platform, quit normally and relaunch to verify the reason. With two isolated test-owned packaged instances, finish one, forcibly terminate only the other, and relaunch: the abandoned run remains unclean/unknown despite the unrelated clean exit; still-live instances are not classified as failed. | Native functional + visual + accessibility | Automated semantic content, redaction, update eligibility, journal transitions, same-process and concurrent owned-child lifetime locks, killed/abrupt child recovery, active retention/log protection, panic preservation, nonblocking hooks, atomic-write failure and unavailable-diagnostics initialization, narrow geometry, and screenshot. Cross-platform child regressions run in CI; they do not launch packaged GUIs. Retain native packaged teardown/relaunch and About presentation, power-loss/native-fault boundaries, link handoff, and screen-reader review |
| CP-10 | Review the Profiles editor (create/update/delete/reorder for local and SSH profiles, including stored-password/private-key and persistence-provider fields) and Settings' supported terminal font/ligature selection for native keyboard/focus/error-presentation behavior and visual correctness at supported scales. In Local Shell and Local Profile forms, check autocomplete popup placement in narrow/scrolled viewports and single-click Save while search feedback is visible. For `PROF-07`, Connect each saved profile type with other tabs open: the active Profiles chip becomes the new session in place; GUI SFTP Back/Escape and global Open Profiles return to Profiles before connecting, a different profile reopened in that chip has empty credential fields/default password mode, Undo cannot restore the previous profile's password/key/passphrase, and failure/retry plus reopening Profiles remain usable. | Native functional + visual + accessibility | Field validation, command dispatch, stable Save geometry across pending/results/focus loss, profile replacement identity/order, startup-failure preservation, form-local GUI SFTP credential cancellation, and the production global Open Profiles A-to-B credential/undo-state reset are automated; retain native keyboard-traversal, focus/clipboard-independent usability, popup placement, and visual review |
| CP-11 | From a signed native package, confirm the platform's `festerm-sessiond` helper is installed beside `festerm`. Start a uniquely named session, detach while output continues, reattach and verify the bounded authoritative snapshot matches a fresh frontend state (including scrollback, modes, and local clear/reset or scrollback-limit effects), then attach a second client and verify the first receives the takeover notice and closes while only the second receives subsequent output. After transport loss, use Reconnect beside Open Diagnostics (or Inspector Resume) and verify the same tab resumes the existing shell without replaying pending input or terminal replies, and that the first post-reattach resize reflects the live window size without losing the detached terminal state. If the daemon is gone, recovery must report failure instead of starting a replacement shell. Verify natural shell exit and `kill` remove only the matching registry record, the daemon survives its launching terminal/application, and stale records are pruned. On Unix verify runtime directories are `0700` and registry/socket/lock files are owner-only. On Windows verify the named pipe rejects another local user's token, the daemon breaks away from the launcher's Job Object, and the trusted ConPTY runtime is selected or safely falls back to inbox ConPTY. With a live 0.2.0 legacy daemon, install the first signed release-versioned package without terminating it; verify install/relaunch succeeds and the old session reattaches to the same shell. Repeat with a daemon from the private release-versioned helper copy; verify a new session uses the new helper identity and superseded copies are removed on a later fesTerm/helper launch after their final daemon exits, including the first launch after reboot. Explicitly incompatible registry protocols and recovery snapshot schemas must remain intact and fail attachment with actionable version guidance. | Native functional + security | The native daemon IPC/input/snapshot-recovery/takeover/kill flow and Unix modes/launcher independence are automated in `native_daemon_survives_launcher_and_supports_input_replay_and_takeover` plus the large-output recovery smoke; helper resolution/staging/pruning, live legacy side-by-side installation, explicit protocol rejection, snapshot-schema rejection, and malformed-snapshot refusal have deterministic/native coverage. Windows package smoke installs the signed v0.2.0 package, starts its legacy daemon, installs the unsigned candidate side-by-side, verifies the old process and registry survive, terminates it through the new helper, and verifies the next helper launch prunes the unlocked legacy image. Signed-candidate reconnect/focus acceptance, Windows launcher independence, cross-user DACL rejection, explicit Job Object breakaway, and natural-exit/stale-prune evidence remain pending |
| CP-12 | Enable Running Sessions. Create unique test-owned native and available local tmux/screen sessions, detach the GUI, then verify provider/metadata/count/order and reattach a fresh challenge to the same shell PID/state. Native attached entries disappear; attached tmux/screen entries remain annotated. Delete/exit/recreate while refreshing; a stale click stays on Launcher with an actionable error and never creates a shell. Confirm empty groups disappear, unrelated sessions remain usable, and a large inventory scrolls/refreshes without stalling the window. | Native functional + usability | `python3 scripts/check_running_sessions.py --batch 8 --cycles 3` automates isolated native and Unix-provider process/state continuity, create/attach/detach/exit/delete/recreate, identity/count/order and stale-click refusal; both optional runners include it. `--batch 32 --cycles 10` increases stress. Missing binaries/native Windows tmux/screen are explicitly skipped, not passed; WSL remains separate Linux evidence. Native GUI interaction/focus and large-inventory feel still require recorded platform evidence; this does not close CP-11 package/security obligations or SSH recovery #49 |
| CP-13 | Open a second window from File ▸ New Window, the command palette, and the keyboard binding. A distinctly titled native OS window must appear on the Launcher, render its own content, and leave the first window's tabs, active tab, focus, and scroll position untouched. With both windows open, commit an interface setting, a profile edit, and a keyboard rebinding in one window and confirm each reaches the other without a restart while its focus, scroll offset, and in-progress text entry survive. Closing a later window confirms only its own live sessions and leaves the application running; closing the first window quits with the usual aggregate confirmation. | Native functional + visual | Automated coverage is headless and stops at the Application/Window model (ADR 0032); native multi-viewport window lifecycle, macOS menu-bar ownership, and window chrome still need recorded platform evidence |
| CP-14 | With two windows open, drag a live session's chip onto the other window's chip row and body, confirming the running shell, its scrollback, and its state survive the move and land where dropped. Drag a chip clear of every window and confirm a new window opens under the pointer owning that tab, sized like the one it left, and that detaching a later window's only tab does nothing. Move a later window's last tab away and confirm that window closes with no confirmation; do the same to the first window and confirm it falls back to the Launcher and keeps the menu bar and quit path. With workspace restore enabled, quit and restart and confirm both windows reopen with their own tabs and positions. Confirm the Launcher, Settings, and Profiles chips cannot be dragged into another window or detached into one. On macOS confirm that dragging a chip in a *later* window drags the chip rather than moving the window itself. On Wayland confirm a cross-window drag degrades to an in-window reorder rather than dropping a tab somewhere unexpected. | Native functional + visual | Automated coverage drives real press/move/release gestures against published window footprints and the Application-level move/detach/collapse and multi-window workspace round trip (ADR 0033); real cross-window pointer capture, native placement of a detached window, and Wayland's geometry refusal still need recorded platform evidence |
| CP-15 | Validate the native text editor against `docs/text-editor-design.md` and ADRs 0034/0047. Create two documents through New File and confirm each is a separate blank, dirty `UNTITLED` editor, Auto-save is unavailable, and the first Save opens Save As. Open one file through direct and symlinked names and confirm one shared document, then open it into two views in two windows; type in one and confirm the other shows the text, the unsaved marker, and a single shared undo history. Change the file underneath a clean view and confirm it adopts; repeat dirty and confirm Conflict offers Compare, Reload, Keep my version, and Save As without losing either version. Replace All, then undo with a toolbar button still focused. Narrow the window until the Find verbs collapse and confirm every action is still reachable. Set a fixed column count and confirm by reading the file on disk that no newline was written. Save As onto a new name, then create/change that destination after confirmation and confirm refusal before displacement and automatic folder refresh. Save As onto an already-open dirty and conflicted file and confirm disk and both buffers/histories remain unchanged with actionable guidance; repeat with a clean destination, including one deleted after opening and confirmed absent, and confirm its recorded state gates the write, the saving view follows it, other source views stay on the original, and source undo remains available. Save As onto a final symlink/reparse point and confirm refusal leaves that entry untouched. On Unix, save a fixture with a nontrivial ACL and inspect the in-progress owner-only staging directory and final owner/group/mode/ACL/xattrs; confirm a restrictive or self-only macOS ACL remains supported, while a shared-writable parent refuses unless it is sticky and current-user- or root-owned, and an extended ACL mutation grant to another account refuses before staging. On Windows, rename/substitute staging pathnames while exact handles remain open and verify native handle-relative creation never follows them; inspect every exact staging/child handle before content for non-reparse type, destination volume, current-user owner, and protected current-user-only DACL, and confirm ACL-less/cross-volume objects refuse before bytes. After applying a shared target DACL to the staged payload, confirm a second read/write open is denied until a transient identity-checked move publishes it, then confirm both publication and successful rollback hold a final pathname lock that rejects delete access through verification and private-staging cleanup. Through a pre-opened original handle, concurrently change its DACL or attributes after capture and confirm the save retains a restricted displaced original plus an independent private original byte copy rather than reporting success with stale metadata. Confirm replacement preserves target owner/group/DACL, audit SACL, mandatory integrity labels, resource attributes, scoped policy and file attributes; without `SeSecurityPrivilege`, confirm existing-target replacement refuses before staging while Save As to an absent target remains available. Confirm refusal before publication when a scoped policy cannot be reproduced; an NTFS EFS-encrypted target, any target with a named stream such as `Zone.Identifier`, a target carrying integrity-stream/no-scrub attributes, or one with NTFS extended attributes such as WSL `$LXUID`/`$LXGID`/`$LXMOD` metadata likewise refuses before staging with explicit protection guidance. Replace the target immediately before and after publication; confirm no later version is deleted and manual-recovery failure retains private prepared/displaced copies, names their exact directory, remains visible after polling, and immediately becomes an application notice even while its document view remains open. Force process termination and power-loss-equivalent failure in the brief absent-name publication window; confirm `original` and `prepared` remain private in staging and can be recovered manually, noting that startup discovery is not implemented. On FAT/exFAT and an unsupported network/FUSE volume, confirm Save and Save As refuse with the dedicated safe-filesystem explanation rather than suggesting retry or weakening privacy. Exercise every state with a screen reader and a high-contrast theme, confirming shape and words alone carry it. | Native functional + visual + accessibility + security | New-file identity and first-save routing, document sharing, freshness/conflict transitions, typed Save As destination expectations and stale-list refresh, dirty/conflicted/recovery-pending open-destination refusal, history-preserving clean rebinding, bounds, unpredictable owner-only staging, native Windows handle-relative creation and pre-write exact-handle rejection, exclusive staged-payload sharing, transient move identity, metadata-only no-delete pathname locking, audit-SACL and mandatory-label preservation, EFS and alternate-stream refusal, Unix and Windows security-snapshot retention/race detection, non-destructive conditional publication/recovery, persistent exact-path document and application recovery notices, Windows current-user DACL retention, Find behaviour, bounded body-widget history, view-scoped text-widget teardown, and sibling widget-state survival under repeated open/close are automated; retain human review for packaged/native filesystem integration, crash/power-loss staging recovery, native NTFS/adversarial substitution execution, resource/scoped-policy fixtures, privilege-unavailable refusal, unsupported-volume refusal, readability, caret and focus behaviour, screen-reader wording, conflict comprehension under time pressure, and the honesty of disabled-control explanations |

CP-06/CP-15 rich clipboard qualification: select formatted Unicode text across
paragraphs, links, tables and code, copy, and paste into a rich-text application
and a plain-text editor on macOS, Windows and X11. Check formatting, visible
spacing, Unicode and exact plain fallback. Ordinary right-click offers rich
Copy only; Shift+right-click also offers selected original Markdown, including
fully selected inline delimiters but no unselected repeated text. Partially
transformed text without exact source mapping must explain disabled source
Copy. Reparse, hide or close the pane with its menu open and verify stale
payloads cannot be copied. Source-mode and explicit code-block Copy stay plain.
Current Wayland/Smithay is explicitly text-only; do not claim rich delivery.
Headless tests cover output commands, selected source bytes, HTML escaping,
backend fallback and lifecycle, not native format delivery, target-application
interoperability, readability, focus or screen-reader wording.

CP-06/CP-15 now have renderer-independent complete-table/editor-body preparation
oracles with warm job/text-copy counters, exact width/font/theme/atlas,
Find-range/current-match and revision invalidation, bounded-capacity fallback,
offscreen heading/code-byte navigation, live Unicode selection/Copy and
same-pass editor typing/IME. Every selectable widget remains live; table-cell
byte navigation remains unimplemented. These are deterministic CPU/shape/
accessibility-tree checks, not native clipboard delivery, IME/caret usability,
screen-reader qualification, GPU timing or end-to-end latency. CP-06, CP-15 and
CP-18 native/manual acceptance and existing renderer-specific gates stay open.

CP-06/CP-15 path Copy: on owned local and remote fixtures, right-click the
document path in standalone Preview/Source and editor Edit/Preview/Split,
including narrow windows and long paths with spaces/Unicode. **Copy path** must
deliver the full path to the native clipboard, matching the viewer overflow
action; hover/accessibility must expose the full label. Opening the menu or
dismissing it with Escape must not write to the clipboard or change the
document. Untitled editors must not offer a file-path action. Deterministic
headless tests automate the real menus, exact clipboard output requests,
dismissal, mode stability and the untitled guard; native clipboard delivery,
secondary-click conventions and screen-reader/tooltip presentation remain
manual evidence.

CP-06/CP-15 selection-edge scrolling ([#632](https://github.com/fes/fesTerm/issues/632)):
on native macOS, Windows, and Linux, drag forward and backward beyond each
scrollable edge in the viewer and editor, including overflowing tables/code
where supported. Confirm the anchor and offscreen selection survive, scrolling
stops on release or return inside the viewport, and unrelated panes do not
move. Right-click the selection and verify Copy delivers the selected text to
the native clipboard without terminal input. Headless regressions cover
viewport ownership, bounds, both directions, Source/Preview and code selection,
horizontal table selection, and editor Copy; native pointer and clipboard
delivery remain platform evidence.

On macOS 27.2 arm64, a debug build was exercised with synthesized native mouse
events: forward drags in Edit and Preview scrolled beyond the viewport, and
each right-click Copy delivered the original anchor and later paragraphs to the
native clipboard. The previous clipboard was restored. Other directions,
horizontal overflow, and Windows/Linux still need native evidence.

The draft-consolidation Windows run retains an explicit environment boundary:
the interactive account lacks `SeSecurityPrivilege`. Its 32 application and
four Windows-security failures exactly match the unchanged `c333013c` main
baseline; all other workspace targets pass. This is baseline-matched failing
local evidence, not a passing suite or permission to weaken save assertions.
Privileged hosted Windows qualification remains required.

CP-15 conditional-publication regressions now automate short-name native
no-overwrite moves through a retained directory, refusal without replacing a
collision, retained-payload digest verification against a metadata-only
pathname lock, and Windows save-parent rename prevention. Source-parent tests
first prove the live Windows identity pin blocks rebinding, then explicitly
retire the test-owned pin to exercise independent parent-identity refusal.
The shared security-capture access recipe also has an unprivileged displaced
original regression for private restriction, exact owner/group/DACL and
attribute restoration, handle-relative rollback, and final pathname locking.
Inherited-Modify and protected descriptor copies now exercise the production
owner/group/DACL setter without audit privilege; comparison permits only the
observed automatic-inheritance completion marker difference and rejects
access-bearing mutations. The saved-authority fixture proves live pin
protection before test-only retirement and independent parent rejection.
An unprivileged explicit-low-label copy separately reproduces the SACL
completion-marker difference; component tests preserve integrity SID, policy,
ACE and SACL protection/defaulting/inheritance-request distinctions. The
thread-scope fixture checks native privilege denial 1314 rather than Rust's
version-dependent error-kind mapping.
An SDK-built current-user audit descriptor additionally verifies that the
completion-marker exception preserves capture presence, audit principal,
success/failure and inheritance flags, access mask and SACL controls.
This in-memory comparator evidence is not a privileged filesystem-copy
measurement; the native low-label fixture reports only lengths, control XOR
and bounded differing indices to establish that separate copy gate without
exposing SID or ACE contents.
Privileged CI then measured a canonical empty audit ACL versus present null
SACL (28 versus 20 bytes, completion-bit XOR `0x0800`, differing indices 3
and 12). SDK-built empty/null regressions prove the narrowly audit-only
representation exception preserves capture presence, all other controls,
nonempty/noncanonical ACLs and the stricter DACL/LABEL/ATTRIBUTE/SCOPE routes.
Actual full-copy preservation remains a separate privileged native gate.
The real unprivileged LABEL-copy fixture also measured ATTRIBUTE and SCOPE
captures: both remained 28 bytes with only control XOR `0x0800` at index 3.
Those individual selectors now share the completion-marker-only comparison,
not the audit empty/null exception. The fixture verifies application leaves
both source and copied descriptors unchanged; opaque policy-byte and other
control mutations remain refused. Actual domain/resource-policy preservation
and privileged full-copy evidence remain separate native gates.
SDK-built nonempty resource-attribute and scoped-policy ACEs additionally
verify claim-value/CAP-identifier and control changes remain significant,
combined selectors stay strict, and a real policy difference refuses before
mutation. These are in-memory/parser and refusal checks, not domain-policy
deployment evidence.
These unprivileged checks do not establish audit-SACL preservation, ordinary
Cloud Files hydration, crash/power-loss recovery, or native GUI acceptance;
those platform prerequisites remain above.

CP-06/CP-15 native SVG and HTML anchor additions (ADR 0048): in remote viewer
snapshots, saved-local editor Preview/Split, and untitled Preview, check intrinsic
SVG, transparency/viewBox, bundled-font substitution, and literal Source/Find.
Saved-local `.svg` links must retain source-generation/directory authority;
remote and untitled documents must never fetch relative or network image files.
Navigate `<a id>`/`<a name>` using native links without phantom outline entries;
blocked rooted/UNC links must explain refusal without filesystem/network access.
Edit inline XML at the same source offset, reparse/reload/rebind/close while work
runs, saturate the allowance, and explicitly retry a repaired failed image.
Projection, exact pixel/source-span checks, unsafe XML/reference rejection,
inclusive/+1 admission limits and overdraw/glyph-work refusal before painting,
shared worker/budget ownership, fresh-payload invalidation, real editor mode
transitions and link command/refusal tests are automated. Cross-renderer/DPI
appearance, font fidelity, native external-link handoff, keyboard/screen-reader
comprehension and usability remain pending; no native acceptance is claimed.
The owner accepted ADR 0048 on 2026-10-14 after resource-policy and navigation
repairs. Deterministic regressions now also refuse repeated-vertex markers
before parser admission (direct/inherited/CSS/nested definitions) and prove
actual offscreen empty/plain-anchor target visibility and request consumption
in shared standalone/editor rendering, with real editor Preview/Split link
activation. Markers remain unsupported pending bounded expansion; native
fidelity, accessibility and DPI checks above are still pending.

CP-15 background-local-I/O additions (ADR 0047): controlled rendezvous tests
block metadata/load/save execution while registry frame reconciliation returns,
prove unchanged and ineligible documents do not schedule UI timer repaints,
bound queued/running/completed work, preserve newer edits and exact undo saved
points, cancel closed/reloaded/disabled work, report genuine worker/save errors
once, retain recovery notices across reopen, and exercise exceptional manual
Save/Save As retry. Three continuously due freshness requests and an autosave
exercise fair queue rotation through real-worker rendezvous. A real owned
transactional save is held after publication, its last view closes, ambiguity
finishes and is drained **before** reopen/acknowledgement/edit: Save, same-source
Save As and autosave still refuse, original identity aliases remain protected,
and the exact private recovery directory/bytes remain unchanged. Synchronous
Save/Save As also retain protection after close/acknowledgement. The 64-record
recovery bound has a fail-closed overflow regression independent of notice
acknowledgement. Controlled save completion otherwise writes only owned
fixtures; it does not substitute for native transactional-publication evidence.
Existing explicit-operation transition tests remain, separately from
real-worker tests.

Native evidence still required: use **test-owned** local files and a deliberately
slow supported network/volume fixture; verify metadata revalidation, external
clean reload and debounced secure Auto-save do not stall terminal input, resize,
or another document. With two idle windows, verify completion wake updates both
views, focus regain revalidates without a poll-timer redraw, and Untitled/remote/
conflicted views alone do not wake periodically. Interrupt a running autosave
with edits, Auto-save off, close/reopen, and a newer explicit Save/Save As; only
an already publishing write may ask to wait and Retry, while ordinary freshness
must not interfere. Confirm the retry preserves newer text, a committed older
history point stays correctly dirty, and there is no repeated refusal on a
timer. Open more than 16 eligible files and verify truthful capacity guidance
and recovery after closing another. Retain packaged UX/accessibility review,
privileged Windows replacement, real Unix metadata/ACL publication, ambiguous
publication/recovery and crash/blocked-I/O teardown checks. No native latency
improvement or new acceptance status is inferred from CPU tests. Retained
native identity-handle release during completion adoption/discard can still
run on the app thread and is part of slow-volume native qualification.

CP-15 parent/notice additions: open one file through symlink and hard-link
aliases and confirm every spelling reuses one document; after Save As rebinding,
retarget an old alias and confirm it is revalidated rather than returning the
old document. Repeat while the original generation is stale and confirm it
cannot establish a new alias; verify retained identity handles prevent deleted
file identifiers from being recycled into equivalence. Save As through a
different hard-link pathname and confirm only the saving view follows the new
destination while sibling views remain on the original; repeat with pending
manual recovery and confirm refusal preserves its exact breadcrumb. On macOS, separately grant another account
child mutation, ACL mutation, and ownership-change rights and confirm every
case refuses before staging. On Windows, confirm an untrusted parent owner or
a DACL granting an unprivileged principal child deletion, DACL mutation,
ownership mutation, or generic all refuses before document bytes; the current
user, LocalSystem, and Builtin Administrators are the explicit trusted set.
On Unix, make the destination folder private beneath a non-sticky
shared-writable ancestor and confirm Save refuses before staging; a sticky
current-user/root-owned chain remains usable. On Windows, confirm the retained
non-delete-sharing parent lock rejects a concurrent parent rename until the
save finishes.
Confirm add-file/add-directory, inherited Modify/generic-write, and
parent-delete grants alone remain usable because protected staging and new
payload DACLs do not inherit them. Mutate the owner/DACL after private staging
is retained and
confirm coherent-snapshot revalidation refuses; Windows removes only the exact
empty stage by handle while Unix may preserve it for inspection, and neither
deletes through the untrusted pathname.
Confirm a stale Save As
explanation survives the automatic refresh until the next explicit Save press
but clears on navigation. Queue two manual-recovery notices behind an
unrelated visible modal; neither may replace it, and both must appear after
dismissal in insertion order with the exact recovery paths. Exercise every
blocking modal/picker state. Overflow the bounded recovery queue and confirm
the first 80 exact paths remain visible plus a counted latest-path notice
points to logs for all further paths. While a recovery notice is queued or
displayed, native menu Quit, shortcuts, and the OS window close button must
cancel close until the notice is explicitly acknowledged. Complete several asynchronous remote-open
refusals through worker-result channels while that modal remains visible and
confirm their bounded FIFO delivers each refusal rather than overwriting an
earlier one.
Press Escape on an unrelated confirmation while a recovery notice is queued;
the first Escape may cancel only that visible confirmation, and the newly
promoted recovery notice must remain until a later explicit acknowledgement.
Keep a dirty document or live session only in a secondary window, and keep a
second dirty document open in multiple views; primary-window Quit and updater
install/restart must include the secondary session and refuse the unresolved
documents rather than closing the process.

CP-15 editor formatting preparation: the streaming-boundary regression
compares complete layout jobs with the sorted-cut oracle, including Unicode,
empty text/ranges, coincident boundaries and stale endpoints after an edit.
Syntax ink and Find backgrounds/underlines remain independent. These CPU
controls automate formatting equivalence, not native caret, screen-reader,
scroll/input latency, first-ready or cold-process startup acceptance.

CP-06/CP-15 table preparation: ordinary/current CPU controls retain all 1600
live cells in the 400-section Preview at normal/narrow widths, across cold/
warm/scroll/Find and width/font/options/scale/theme/revision changes. They
compare complete clipped shapes, responses and accessibility, Unicode Copy
and offscreen heading navigation. Actual unwrapped requests are 1600 versus
403 (802 when Find highlights every `Item` cell); the ordinary constrained
layouts remain unchanged. The frame-local 32-entry/256-byte-input/64 KiB
accounted-payload limits have exact-ceiling, spare-capacity, refusal and
recovery controls. Fixed entry/key metadata and Arc/allocator overhead are
separate from the payload; these counters establish neither total UI speed,
native clipboard/screen-reader delivery nor GPU drawing. No native scenario
or capability status is advanced, and table-cell byte navigation remains open.

Actual cumulative `46eb139`/`f51c88f` now adds six balanced process pairs:
all four 400-section Markdown controls preserve 24 encoded PNG comparisons,
240 measured original-renderer guards and identical submitted work. Pooled
Preview construction observations are 8.7/3.6% lower at normal/narrow widths;
two drawing pairs at each width are adverse. Unchanged Source has higher
pooled drawing medians (303.626 to 451.110 ms and 100.286 to 104.343 ms),
retained rather than dismissed as a proven host cause. The source-bound WARP
record separates this shared-host execution from the CPU mechanism and all
native/manual/resource gates.

CP-06 Source preparation: ordinary/candidate CPU checks cover the same owned
400-section fixture, all live labels/accessibility nodes, Find and offscreen
byte navigation, wrapping across width/font/scale/theme changes, Unicode/CRLF/
trailing-space selection/Copy and bounded snapshot-owner release. Cached jobs
retain formatting instructions with bounded offscreen geometry. Focused CPU
controls compare full clipped shapes,
intrinsic sizes, interaction senses, accessibility, long wrapped Unicode/CRLF
selection/Copy and offscreen navigation against descriptor-cached ordinary
labels, including dependency invalidation and overflow fallback. The actual
400-section warm layout requests fall from 4800 to 31/34 at narrow/normal
widths while every row remains live. Cloned buffer capacities and additional
geometry/key metadata are reported separately; they are not total allocator
or process-memory evidence.
Dependency-key admission now covers both Source and Outline: at most 128
entries per font/family map, 8192 cumulative String-capacity/custom-family-name
bytes and 256 family-reference capacity slots. Earlier 140/168 fixture byte
observations did not prove those limits. CPU controls compare font-map/name/
reference overflow, live Unicode Copy, cold recovery and exact-ceiling warm
reuse with the ordinary renderer. Rejection releases the key/stale geometry
without hiding text; key-clone capacities and invalidations are distinct from
layout counters and no old/new cloned keys overlap within an owner.
These preparation counters do not qualify native clipboard/screen-reader
delivery, input-to-display latency or GPU drawing; those statuses remain pending.

CP-06 outer-frame rendering: Windows DX12 CPU caller comparisons cover actual
Preview and Source at 430/1180-point widths, 1/1.25x scale and fractional clipping.
All eight opaque controls execute exactly one shared frame callback and retain
identical pixels; the two 0.5-opacity controls execute none and remain identical.
Live accessibility and Source response geometry are also compared. This is
automated fidelity evidence, not completed Markdown draw timing or native
clipboard/screen-reader usability; those pending statuses are unchanged.

CP-06/CP-15 table borders: native visual/readability checks remain pending
for the single-stroke internal column dividers in standalone Preview and editor
Preview/Split. Compare tall, header-only, empty-cell and ragged-source tables
at normal/fractional scale, including horizontal scrolling and selection.
CPU regressions inspect actual segment counts, clipping, cell responses and
overlay order; they do not establish native pixels or responsiveness.
Removing repeated antialias blending may lighten border edges, so exact
overdrawn baseline pixels are not required.

CP-15 saved-local images: open owned local Markdown fixtures in Preview
and Split, exceed 64 automatic references and explicitly load the next image.
Across windows, lower **Image memory budget** below admitted usage, check that
existing images remain and new growth is explained, then increase it and verify
recovery. First Save/Save As must use the new real parent; remote, untitled and
terminal-history labels must never grant local image reads. Inspect rooted and
canonical traversal/symlink refusal, symlinked Markdown filenames, changed
source-root/image/intermediate names, source retarget plus reload, and Windows
reparse points, final source name surrogates, and parent replacement containing a hard
link to the same source. A source that cannot be resolved must keep its text
Preview and explain image refusal. Save and Save As must capture the destination
parent identity before writing and perform temporary creation/replacement
through that retained directory capability. Ordinary Save of a file opened
through a symlink must update the loaded canonical target without replacing the
alias or granting its lexical parent, and its new generation must discard old
image approvals, decoded textures, pending receivers, errors, and retries
without resetting Preview scroll/find/outline presentation; Save As
intentionally captures the newly
selected destination. Inability to establish authority refuses before mutation
rather than recovering against a later replacement parent.
Review keyboard retry after repairing a failed file and screen-reader/refusal
wording. Shared allowances/workers, actual
read/header limits, real editor/button routing, stale results, reparse/close,
settings/save/restart/reset/failed-save, loaded-generation authority, reload
invalidation and Unix FIFO refusal are automated. Deterministic
production-route tests cover Unix symlink-file authority, source-generation
replacement, final/intermediate symlink races, captured-root rebinding and
supported in-root aliases. Unprivileged Windows junction tests cover
intermediate and root-acquisition races; portable tests cover visible
source-resolution refusal, generation mismatch and directory-handle release
after successful/refused reads. Windows CI now owns a file-symlink fixture and verifies alias reuse plus
retargeting when Developer Mode or symlink privilege is available; the test
fails rather than silently skipping when the runner's
`FESTERM_REQUIRE_WINDOWS_SYMLINKS=1` capability contract is unmet, while an
ordinary unprivileged developer run may skip only error 1314. Native
visual/focus/accessibility and filesystem-permission review remain pending;
this is not total-RAM/VRAM or long-running RSS acceptance.

CP-15 undo retention: exercise an owned large multiline file with widget
paste, vi edit and toolbar/colon substitution. A whole change whose undo
record exceeds 8 MiB must leave text, revision, dirty/saved state, undo and
redo intact and visibly state the required bytes, limit and smaller-change
recovery. Find calls this **Change refused**, not **Invalid pattern**. Small
typing remains usable when optional coalescing reaches its budget; no-ops
preserve redo and match counts. New File and terminal snapshots start dirty
without fake undo entries; undoing their real edits does not announce a
never-saved document as saved. Deterministic regressions cover actual
descriptor/string/slot capacity, exact-byte boundaries, churn/clone/clear,
saved/base identity, atomic admission and production refusal routes. Native
keyboard/paste/IME, caret/focus, narrow-window readability, high contrast and
screen-reader delivery remain manual/native/usability evidence. Retained
history bounds do not certify transient peaks, allocator fragmentation or RSS.

CP-15 ordered rewrite: automated 2,000-edit actual-call controls, exact result
write counts, Unicode/coincident-edit old oracles, in-place replay ownership
and byte-refusal/redo checks prove localized construction work. Existing
document/history limits are unchanged; multi-edit undo/redo may own a temporary
extra bounded result, whereas single/equal-length replay stays in place.
Native caret/focus/IME, replacement responsiveness and human readability
remain open; no total-memory, fragmentation or #297 attribution is inferred.

CP-15 vi motion work: ordinary ready/Normal motion and count-prefix full-index
capacity is automated, with bounded instrumented local scans, frozen Unicode/
caret/count oracles and mixed-mode/register/recording/repeat churn. Streaming
repeat diffs equal the former char-array result without those two temporary
indexes. No persistent text/revision cache or limit increase; operator,
Insert/Replace, pending and Visual fallbacks remain keystroke-local. Native
key/IME/caret/focus, perceived responsiveness and readability remain open;
construction capacities are not total allocator traffic, RSS or fragmentation.

CP-15 vi repeat budget: enable vi keys on an owned fixture and exceed 8,192
recorded keys in one Insert/Replace change using typing/Backspace churn. All
accepted edits remain; the command area visibly says **Repeat unavailable**,
states the limit and says editing continues. Finish the change and press `.`;
it must refuse without replaying a prefix or an older change. Complete a
smaller edit and verify **Repeat available again**, working repeat and shared
undo. Long Visual navigation followed by Escape or yank must retain the
previous repeat without warning; a subsequent oversized Visual edit must warn.
Exact limits, bounded key storage, capacity retirement, production-view
warning/refusal/recovery and undo are automated. Real keyboard/paste/IME,
narrow-pane readability, high-contrast presentation and screen-reader delivery
remain native/usability/accessibility evidence, not passed by headless tests.

CP-09 diagnostic boundaries: the About semantic test verifies the warning that
raw local reports/logs can contain sensitive paths or secrets and are not
uploaded. Only the lifecycle support summary is metadata-only; these tests do
not establish comprehensive artifact redaction. Owned-child tests also verify
native-smoke diagnostic routing beside the configured result and refusal to
fall back to the user journal when that result path is missing. Native packaged
teardown and visual/accessibility review remain separate.

The pinned VM adapter exposes `running-session-stress` with an empty payload
and fixed 8-by-3 bounds. It calls the same CP-12 harness without a GUI, so
native Windows ConPTY evidence can run independently of a guest's GPU support.
The guest log records unavailable providers explicitly. Backend success does
not establish native-window, keyboard/focus, or usability qualification.

CP-12 automated evidence, 2026-09-15: macOS 26.6.2 arm64 developer builds
passed the full required CI commands, all four native-daemon smoke tests,
and the final default 8×3 churn run for sessiond, tmux 3.7c and GNU screen
4.00.03. A 16×3 run also passed during implementation. These are automated
native-process/headless results, not signed-package, native-window visual,
Windows, Linux, WSL, or VM acceptance evidence.

The subsequent 32-by-10 host run initially failed on screen's bounded `ps`
query. Instrumentation reproduced a live, zero-output `ps` at its deadline;
sampling identified accumulated detached-client PTY control workers spinning in
`wait4`, not a completed child awaiting an async notification. Shutdown now drains
and discards final client output, and disconnected controllers do not busy-poll.
The churn harness also requires each detached/exited client's reader and control
workers to complete. A controlled drop regression records the former timeout,
and a separate deterministic discovery test makes a real subprocess timeout
visible before coalesced explicit Refresh restores a known inventory. Unexpected
provider errors in foreground churn remain failures, not hidden retries.

After the correction, the same macOS host passed all three providers at
32-by-10 with no command-error diagnostics. Across 4,609 screen identity queries,
`ps` had a 25 ms median and 120 ms maximum; 113 full 33-PID queries had a 40 ms
median and 59 ms maximum. The owned test process sampled after the first tmux
cycle fell from 917% CPU before the fix to 4.2% afterward. The full required CI
commands and four existing isolated native-daemon smoke/churn tests also passed.
This follow-up is host backend/headless evidence only; parent-owned candidate
VM and native GUI qualification are separate.

The macOS provider-PATH regressions distinguish a bare executable found on
inherited PATH from an absolute executable using normal login-environment
correction. A controlled login shell with a deliberately different PATH
reproduced the former required-CI assertion failure; the corrected tests also
check that discovery actually executes with the PATH retained for attachment.
The login-environment probe is interactive as well as login-scoped so paths
configured by the user's interactive startup files, including `~/.local/bin`,
are available to packaged Finder-launched sessions. Its three-second deadline
still bounds startup files that prompt or hang.

The macOS VM backend failure at `59ba3b7` exposed a separate checkout-depth
problem: its generated native socket pathname was 106 bytes, beyond macOS's
103-byte pathname limit. A host reproduction exposed `SUN_LEN` from the daemon;
the old `start` helper had reported only its exit status. Startup now surfaces
the invalid address, byte count and shorter-state-directory guidance.
The harness creates a private `0700` temporary namespace under `/tmp` on Unix
(normal temporary storage on Windows), independent of checkout and macOS's
potentially long `TMPDIR`. Native registry/socket, tmux socket and screen socket
isolation all remain within that owned namespace. Direct native smoke tests
also default to short private roots; explicit overlong test roots fail with
an actionable diagnostic. Success and ordinary runner failure clean owned
resources; incomplete cleanup retains and reports only the owned namespace.
All three providers passed 8-by-3 through a controlled 188-byte checkout path
on the macOS host, and all four native smoke/churn tests passed with their new
default roots. These are host backend results, not a rerun of the failed VM.

Set `FESTERM_DISCOVERY_TIMING=1` when running `check_running_sessions.py` to
record command argv, owned child PIDs, spawn/total elapsed milliseconds and
exit statuses. This opt-in log includes local session names; it does not dump
command output or environment values. Deadline diagnostics include stdout/stderr
byte counts, EOF state and whether exit-wait started. The two-second provider
I/O/exit deadline is unchanged; runtime/spawn overhead is measured separately.

Reviewer-correction evidence on the same macOS host: all six ignored native
daemon tests and default 8-by-3 churn passed. The native additions pin reconnect
to a nondefault registry and generation, reject a replaced generation while its
new client stays usable, and assert socket/lease removal after kill, natural
exit and forced-death pruning before deleting fixture roots. A nonignored
startup-failure regression also checks artifacts directly. Screen 4.00.03
coverage now includes an already-attached session and a delayed/failing new
client through the actual Launcher command, useful failure diagnostics, explicit
Refresh/retry, and fresh same-shell PID/state proof from the recovered client.
That intermediate candidate inspected the server's exact new terminal using
bounded macOS `lsof` or Linux `/proc` descriptors. The Fedora follow-up below
replaced the modern Screen inspection requirement with a public query.
Earlier guest results on `59ba3b7` did not establish coverage for these corrections.
The corrected candidate also passed sustained 32-by-10 host churn for all three
providers (30 provider cycles), including the failing-client/recovery regression,
with no command-error diagnostics and complete owned-namespace cleanup.
Its 4,663 `ps` queries peaked at 70 ms and 337 `lsof` queries at 37 ms; the
multiplexer test completed in 643.26 seconds. The owned test process sampled
during Screen churn used 3.7% CPU rather than accumulating spinning workers.
All required repository checks passed on the host. This remains backend/headless
evidence, not updated guest or native-window qualification.

The subsequent Linux VM at `7321011`, using actual Screen 4.9.1, failed after
successful discovery, client confirmation, Launcher recovery and fresh state
challenges: shutting down the recovered client left no Screen session for the
original client. This was not an initial-list parser or startup-readiness
failure. A retained-terminal PTY regression reproduced the dependency writer's
destructor injecting newline/EOF after client exit. Unix writer teardown now
uses a safe owned descriptor that sends no bytes. The deterministic regression
failed with the old writer and passed with the correction; all 12 PTY tests and
macOS 8-by-3 churn passed, including a new fresh challenge from the surviving
Screen client after the recovered client shuts down. Actual Linux Screen 4.9.1
must be rerun on this corrected candidate; earlier host passes are not that
evidence. Discovery parsing, provider deadlines and Windows writer behavior are
unchanged.

Fedora portability follow-up: normal setgid Screen can be nondumpable, making
`/proc/PID/fd` unsuitable as a required attachment check. Modern Screen now uses
`-Q @echo` from the exact owned terminal, requiring initial terminal context and
frontend PID to agree. It does not fall back to descriptor inspection after query
failure. The old Apple `-Q`-unsupported case retains explicit `lsof` compatibility.
Quiet-query tests reject another display's PID and a missing initial context,
even when fallback returns the expected PID. A timeout regression checks removal
of private query reply sockets while preserving the selected server socket.

Actual source-built GNU Screen 4.9.1 and 5.0.1 on the macOS host passed 8-by-3 churn with
`--deny-screen-process-inspection`, including delayed/failing attachment,
Launcher recovery, no query messages on another display, fresh same-shell state
and last-client detach. This switch injects denied inspection only into the Rust
test binary, not production. Screen's graceful hangup handshake also resolved a
last-client failure reproduced independently with the old inspection path;
ignored hangups receive bounded escalation within the owned process group.
These are host/provider and modeled-permission results, not an actual Fedora
setgid-package or new VM qualification. Run
`python3 scripts/check_running_sessions.py --batch 8 --cycles 3 --deny-screen-process-inspection`
where the installed Screen supports public queries. Default runners retain old
Screen compatibility; the fixed VM adapter requires no registration changes.
Screen 5.0.1 places cursor-control sequences immediately after challenge text,
which exposed a harness assumption that the response occupied an entire raw
line. Explicit end markers now delimit the exact state/PID/challenge response;
a deterministic regression rejects partial or mismatched replies while allowing
the trailing terminal controls. This does not change production discovery or
terminal parsing. Public-query authentication/permission failures stay on Launcher
with diagnostics rather than publishing an unconfirmed client.

CP-12 candidate VM evidence, 2026-09-15: exact source
`9ba4563f5dc0013a3ebbd4074598ea6e46918e02` passed the fixed
`running-session-stress` mode on all three dedicated guests, using reviewed
shared controller `f93d6b0` and adapter `59ba3b7`. Each native run includes the
generation/root reconnect and artifact-cleanup regressions, plus 8-by-3 churn.
Provider-level logs were recovered in addition to the aggregate manifests.

| Guest | Native sessiond | Multiplexer coverage |
| --- | --- | --- |
| Ubuntu Noble ARM64 | Three native tests passed; 8-by-3 churn passed | tmux and GNU Screen 4.9.1 each passed 8-by-3, including failed-client recovery and surviving-shell challenges |
| Windows ARM64 | Three native ConPTY tests passed; 8-by-3 churn passed | tmux and Screen explicitly skipped as non-native providers; this is not WSL or GPU/window qualification |
| macOS ARM64 | Three native tests passed; 8-by-3 churn passed | Apple Screen 4.00.03 passed 8-by-3; tmux was absent and explicitly skipped in this guest, with separate host coverage above |

Private manifest and guest-log run identifiers:

- Linux: `20260915T231031Z-linux-festerm-94cbebde-b855-4918-8356-7a9ac35a3c01`
- Windows: `20260915T231340Z-windows-festerm-a63c8b58-3842-449a-8578-a047aada87d7`
- macOS: `20260915T231546Z-macos-festerm-e2bcb324-24d1-45f6-8e9e-3871719f8360`

Earlier failures remain recorded, rather than being replaced by successful
retries. Missing guest Python and Screen prerequisites were supplied in
user-owned locations with separate task baselines; original snapshots and
privilege policies were preserved. The macOS guest's original Parallels Tools
update reboot interrupted a run after its native cases passed; the successful
run used an explicit post-update baseline. All three guests were stopped after
evidence collection.

These results establish native-process/backend coverage, not signed-package,
Launcher focus/usability, native keyboard delivery, or actual Fedora
setgid-package qualification. The latter remains distinct from the real-provider
modeled-denial tests above. Those remaining checks stay in CP-11/CP-12 and #43.

The saved-profile conversion also opts into graceful Screen shutdown, covering
configured launch, relaunch and workspace restoration rather than only Running
Sessions. The same isolated provider harness now exercises
`StartConfiguredLocalProfile` twice, checks last-client detach and verifies the
original shell PID/state from a subsequent inventory attachment. A configuration
regression asserts that only Screen receives this policy and that working
directories and other providers retain their existing behavior.

CP-11 recovery ordering now also has deterministic saturated
output/control/resize/exit, failed-candidate rollback, maximum-frame boundary,
frontend resize deferral, and CLI acknowledgement/query-suppression coverage.
The owned native daemon suite exercises large snapshots and takeover on the
host platform. Signed-package reconnect/focus, native Windows acceptance, and
visual recovery during rapid resizing remain native evidence, not implied by
these tests. A replacement handshake can pause daemon processing for up to
15 seconds; CLI attach is a text projection rather than full styled rendering.

CP-11 snapshot-buffer ownership now has portable deterministic evidence:
large old/new payloads are byte-identical, the encoder owns one full wire
buffer, the receiver retires its decoded payload before restoring terminal
capacities, and exact-size admission plus malformed/trailing/truncated
refusals remain enforced. Source-reviewed lifetime observations count known
wire-vector capacity only before encoder handoff and during payload decoding;
they are not process-memory or allocator-fragmentation measurements.
The mirror and sanitized clone remain, and signed-package/native visual
recovery and a total attach-memory budget remain separate acceptance work.

Windows attachment-backlog checks are now automated with the production
broker and owned local pipes: 16 waiting connections, EOF/refusal on the 17th,
unchanged active bidirectional bytes, admission after consuming a slot, and
queued-handle closure with normal broker exit. Portable regressions cover
1,024 refusal/consume/retry cycles, immediate ownership release, one adoption
per turn under refill, independent bounded listener-failure delivery, and
early-recovery disconnect guidance without adopting a snapshot. A production
GUI regression now proves the guidance is visible in the viewport overlay and
Inspector state message with Diagnostics closed, both Reconnect and Resume
dispatch the same-tab recovery command, and accepting recovery removes stale
guidance while preserving history. Only the known content-free recovery
message is promoted; arbitrary backend details remain in Diagnostics.
CP-11 still requires signed-package reconnect/focus, cross-user isolation and
native usability evidence, including narrow-window readability of the retry
guidance. These checks neither remove the existing 15-second adoption wait
nor prove a global daemon RSS or recovery-snapshot peak budget.

CP-11 upgrade compatibility has automated released-schema-2 wire fixtures:
primary/alternate buffers, fragmented CSI/UTF-8, continued output,
resize/history and current-schema round trips. Malformed, queued-reply,
mislabelled and oversized payloads remain refused before capacity restoration.
The existing daemon record remains schema 2 rather than falsely promising
schema-3 writes. Signed native package evidence must still attach to a live
v0.10.4 helper after upgrade, including through the saved profile, and confirm
that its shell PID/state survive.

An isolated source-built Windows cross-version run additionally attached the
unmodified v0.10.4 daemon with the patched client, adopted its schema-2 snapshot,
initialized the frontend screen generation to 1 without rewriting the payload,
continued live input/output and reused it through the saved-profile start path
without changing its PID, state or schema-2 registry record. The same run
refused attached/stale termination requests, then terminated and pruned the
exact unattached generation. This does not substitute for signed-package or
macOS/Linux native evidence.

`LAUNCH-22` native termination has automated overflow/right-click command
dispatch, Cancel/Escape/focus, coalesced worker/failure and locked exact-generation
guards. CP-11/CP-12 native/usability follow-up uses an isolated disposable
session: cancel first, then terminate from each menu route, verify the shell
tree ends and the row disappears without deleting its saved profile. Attach
or recreate the session while confirmation is open and verify refusal rather
than termination of the new/attached generation. Review keyboard navigation,
focus and narrow-window wording on each native platform. These are additions
to the existing inventory, not claims that signed-package/native gates passed.
Also verify that ordinary reattach never displaces a concurrent client, that
explicit takeover defaults to Cancel, and that stale generations and changed
hosted profiles/consent are refused before a client is disconnected.

### Small-font truecolor terminal runs

A controlled signed GUI26 local capture at 54×24, 11 pt and 1× retained the full
public MCP/CWD suffixes while the corresponding pixels were absent. Private
recording replay found normal attributes and distinct foreground/background
colors. A public ASCII+SGR fixture reproduced a second shaped galley row,
clipped by the terminal's existing single-row boundary. The source correction
keeps wrapping in the terminal grid and preserves its native cell clip.
Automated pixel checks cover both known RGB rows, normal/faint/concealed text,
cold 11 pt and a 14→13→12→11 transition. Corrected native GUI rendering remains
unqualified; historical mixed-cohort visual evidence is not relabeled fixed.

### Rendering performance

`TERM-01` presentation-cache allocation/lifecycle coverage is automated:
portable tests preserve copied cell values, row revisions, backing reuse and
dimension-change retirement; the CPU-only system-allocator oracle measures
steady refresh calls and actual long-text freeing. Existing rendering
snapshots retain both platform baselines. This internal representation change
adds no GUI workflow or new native acceptance claim; CP-18's visual/resource/
latency obligations and #297's multi-day investigation remain open.

Issue #327 and proposed ADR 0044 track the macOS ordinary-row-cache repair.
Its isolated synthetic profiles use no personal shells, remote accounts,
clipboard or secrets. Native qualification requires matched binaries, actual
grid/window identity and geometry, output delivery, foreground/background/idle
and high-mutation CPU samples. Preliminary results are mixed and are not accepted
performance evidence on their own; the completed cleanup disposition follows
below. Matched high-resolution-bundle comparisons while the
owner's macOS display is locked are recorded separately, never as foreground
qualification; this repair does not unlock the screen or restart the live app.
An authorized unlocked 14-case ABBA comparison at source `6f3667a` found
consistent localized/Unicode savings but about 8% higher shaped foreground
full-mutation CPU. Extending the full-mutation bypass to shaping required fresh
native qualification; the adverse receipts remain preserved, not superseded
by a passing source regression.

The exact integrated source `58c5cd684885a9d30d44a9b384d26ff6bd8814dd`
(release-binary SHA256
`0ed4e813b0c2aab915a1f63211307de68ee47c6cff85ed0a021d229299309521`)
has now completed all 56 unlocked runs. Each receipt passed copied-binary,
on-console/foreground/unlocked, stable 1280x860 logical bounds, 2x scale,
150x42 foreground grid and complete 10 Hz producer-delivery checks. Runs used
15 seconds of warmup and fifteen 2-second CPU intervals. Localized/Unicode
cases improved 14-30%; shaped full foreground was 7.863% baseline versus
7.698% candidate (-2.1%), improving in both pairs. Visible-cursor quiet
controls remained about 0.1-0.2% CPU; their relative percentages are not useful
at the process-clock resolution.

Unshaped full foreground was 5.875% versus 6.320% (+7.6%), with paired changes
of +19.1% and -2.1%. These contradictory samples are retained, not averaged
into a claimed gain or accepted as a tradeoff. Eight longer ABBA/BAAB controls
on that exact binary used 30 seconds of warmup, thirty 2-second CPU intervals
and a bounded 1,200-frame producer. All eight receipts passed the same native
and geometry guards, with at least 975 producer frames and p99 intervals below
110 ms. Baseline CPU averaged 5.763% versus 6.466% candidate (+12.2%);
paired changes were +57.2%, +3.1%, +0.8% and +3.2%. The first baseline's
4.124% CPU was lower than later baselines (6.239-6.352%), despite consistent
producer delivery; its CPU intervals oscillated between about 2.5-3% and
5-7.5%. Neither the low first baseline nor the remaining smaller differences
has an established cause. Those controls did not clear native acceptance,
and none of their intervals or runs is discarded.

Local workspace/portable/vendor gates, independent security/reliability/scope
reviews and all 11 integrated-head GitHub checks passed. CI success does not
resolve the remaining native CPU uncertainty.
Issue #334's owner-authorized cleanup removes per-rebuilt-row revision
allocations and unconditional capture bookmarks without changing retention
eligibility or atlas invalidation. Batch/independent-cache/clone identity and
row-position mesh regressions pass; restoring both old policies fails four
focused regressions.

Cleanup source `86e4274bb5ebbbe5cb8423cbb24d0db34688c62c` (release-binary
SHA256 `2e4b5f8bc88d0945cab2c3f685d254c7405e4bc46ee37d0725a0231e068f6a6b`)
completed 52 isolated unlocked runs. Original baseline remains `d67aee3`
with binary SHA256
`60c9adf5b10519409a9f1994ca138094fdcb2bf00832b3c5851fd9797cdfca35`.
The predeclared 36-run plan comprised eight longer unshaped full-foreground
controls against the previous candidate, eight against the original baseline,
and five focused four-run cases. Eight current-source quiet controls and,
after the mixed short shaped-full result, eight longer shaped-full controls
were each predeclared before launch. Candidate-first BAAB/ABBA order reversed
the earlier first-baseline ordering; no result was removed or replaced.
Longer runs used 30-second warmup, thirty 2-second CPU intervals and bounded
1,200-frame producers; focused/quiet runs used 15-second warmup, fifteen
2-second intervals and bounded 600-frame producers.

All 52 receipts passed exact copied-binary, foreground/unlocked/on-console,
input and stable 1280x860 logical bounds/2x scale/150x42 foreground-grid guards.
Both 10 Hz producers spanned measurements, with at least 979 frames in longer
controls and 516 in standard controls; worst per-run p99 interval was 109.93 ms.
No app error/panic/device-loss matches were found. Background output means an
inactive synthetic tab in the foreground owned application, not an inactive app.

| Comparison / workload | Baseline CPU | Cleanup CPU | Relative change / paired changes |
| --- | ---: | ---: | --- |
| Previous candidate, unshaped full foreground (eight longer) | 6.475% | 5.807% | -10.31%; -33.14%, -2.81%, +0.24%, -6.15%; first-run confounded, not a causal speedup |
| Original baseline, unshaped full foreground (eight longer) | 6.433% | 6.404% | -0.46%; +4.26%, -0.02%, -1.31%, -4.46%; approximately neutral, not parity on every run |
| Original baseline, unshaped localized foreground | 5.524% | 4.811% | -12.90%; -20.52%, -3.94% |
| Original baseline, unshaped localized background tab | 5.506% | 4.645% | -15.65%; -16.15%, -15.14% |
| Original baseline, shaped localized foreground | 5.390% | 4.164% | -22.74%; -23.33%, -22.16% |
| Original baseline, shaped full foreground (four standard) | 7.899% | 8.114% | +2.72%; -2.08%, +7.60%; retained mixed result |
| Original baseline, unshaped Unicode foreground | 6.369% | 5.110% | -19.76%; -23.66%, -15.94% |
| Original baseline, unshaped quiet visible cursor | 0.133% | 0.133% | unchanged low absolute CPU; relative percentages not meaningful |
| Original baseline, shaped quiet visible cursor | 0.133% | 0.133% | unchanged low absolute CPU; relative percentages not meaningful |
| Original baseline, shaped full foreground (eight longer) | 7.850% | 8.051% | +2.56%; +2.82%, +1.75%, +2.04%, +3.65%; all pairs adverse |

The direct previous-candidate comparison includes a low first cleanup run
(4.216%); that reproduces low-first-run behavior with the candidate first,
but does not establish its cause. Its aggregate is not a causal 10% cleanup
speedup. Current original-baseline controls show 13-23% savings in the tested
localized/Unicode cases, approximately neutral unshaped heavy redraw, and a
remaining 2.56% shaped-heavy cost (about 0.20 CPU percentage points).

On 2026-10-05 the owner explicitly accepted this documented shaped-heavy
tradeoff for PR #328 and retained #334 for residual cost and first-run variance.
This clears that owner's native-performance decision, not a no-regression
claim, external PR approval, deployment or general platform/latency acceptance.
All 11 checks on measured source `86e4274` completed/SUCCESS after one bounded
retry of jobs that never acquired hosted runners; original infrastructure
failures remain preserved. Subsequent evidence-only heads require their own CI
conclusions and do not change the measured source/executable identity.
The shaped/unshaped static/localized/full-mutation CPU-stage diagnostic is in
both optional runners under `FESTERM_RUN_ROW_CACHE_PROFILE=1`.
Existing CP-16/17/18 and mixed-DPI/native-input/physical
latency gates remain unchanged.

| ID | Workflow and oracle | Evidence class | VM automation candidate |
| --- | --- | --- | --- |
| CP-16 | On a Windows software-rendered desktop, leave a maximized Launcher with unchanged Running Sessions idle, then leave a second maximized window on Launcher with an idle background PowerShell tab that has unread startup output. Confirm low CPU, preserved session discovery, and a visible static ring-and-dot unread cue. On accelerated displays, including macOS, confirm the same static cue regardless of focus and immediate clearing on tab activation. Confirm Settings has no unread-pulse control. Compare chrome, text, and window geometry before/after at ordinary and high DPI. | Native performance + visual + usability | `scripts/check-windows-idle-rendering.ps1` (also in the opt-in Windows suite) measures both cases with isolated configurations and a default 5% total-machine CPU ceiling; `-RequireSoftwareRenderer` rejects hardware-only evidence. Deterministic tests assert no animation repaint scheduling, fixed color/geometry across time and focus, activation clearing, and retired-setting migration. Native readability, mixed-DPI appearance, and accelerated-device behavior still require visual review. Sustained-output rendering cost is covered separately by CP-17, not this idle budget. |
| CP-17 | On a Windows software-rendered desktop, run the controlled 10 Hz foreground-output fixture in a maximized window without interacting with it. Confirm reduced CPU while output keeps updating and the terminal background, text, cursor, clipping, overlays and window transparency remain correct. Repeat moving between DPI scales and opening another window. | Native performance + visual | `check-windows-idle-rendering.ps1 -IncludeSustainedOutput -RequireSoftwareRenderer` measures CPU and GUI frame construction (defaults: at most 30% total CPU and at least 5 GUI frames/s). Headless GPU readback compares native and ordinary painting pixel-for-pixel, with a visible colored-text oracle, at 100%, 125% and 200% scale, clipped/unclipped and enabled/disabled, including a translucent overlay. sRGB/other formats retain the ordinary path. Native multi-window/mixed-DPI interaction and dense-output workloads remain additional evidence; the frame counter is not an OS presentation-latency measurement. |

The #242 hot-stack follow-up identified WARP pixel-rasterization work continuing
after GUI construction stopped. The two large Launcher panels now have a
textureless fill path on Windows DX12 CPU adapters, using the same rounded
geometry, clipping and dithering. Full pixel comparisons and backend/fallback
policy tests cover this path; the opt-in `replay_large_warp_panels` test
reproduces its draw cost without desktop input. Native measurements and their
limits are in `validation/windows-warp/README.md`. This does not replace CP-16's
accelerated-device, mixed-DPI or usability review.

The same path now covers bordered Settings/Profiles panels, connection forms,
and running-session groups. `replay_warp_ui_surfaces` renders the real
application UI at 3548 x 2150 pixels, separately times UI construction and
completed drawing/readback, and can compare every pixel against a preserved
baseline. `textureless_bordered_panels_match_pixels_across_dpi` covers border
geometry in normal CI. Native Settings scrolling, profile interaction, window
drag/resize responsiveness, and Windows Terminal comparison remain additional
evidence: an offscreen replay does not establish their latency or parity.

The shared Markdown renderer additionally retains bounded fenced-line formatting
instructions and final galleys with each immutable parsed snapshot. Automated
ordinary/prepared oracles keep complete clipped shapes, label IDs/bounds/intrinsic
sizes/sense, accessibility, live selection/Copy and navigation equal across
width/font/options/scale/theme/Find/snapshot changes and actual atlas reset.
Warm and newly revealed 400-fence controls require zero full-job layout requests
and clone payload, with exact galley pointer reuse; entry/payload-cap fallback,
unsupported placers, failed reload and successful replacement/close retirement
are deterministic evidence. Fonts/atlas and exact wrapping/alignment invalidate
retention while every selectable Label remains live. These counters do not
qualify native latency, clipboard delivery, readability or screen-reader
behavior under CP-06/CP-15; no native/manual gate is closed.

The bounded Inspector/SFTP pane-and-table coverage adds complete widget
pixel comparisons and an opt-in completed-render replay. Windows correctness
and all 20 paired framebuffer comparisons passed; matched draw/readback
improved while UI construction increased slightly in absolute cost. Raw
repeats, adverse control samples and limits are in
`validation/windows-warp/README.md`. This changes no native/manual
classification: TI-06 still owns native Inspector focus/selection behavior,
FD-05/FD-06 still own OS drag/reveal, and CP-16's mixed-DPI, accelerated-device
and usability evidence remains open. Transfer/collision painting and styling
are not part of this change. The offscreen same-executable renderer
differential is not shipping before/after or native presentation evidence.
The bounded non-terminal expansion adds production-widget menu/About/safety/
picker fixtures to those same opt-in probes and gallery, not to the native CPU
oracle. Its [reconciled matrix](../validation/windows-warp/surface-matrix.json)
retains 33 families, all audited state groups and named native prerequisites.
Earlier bounded construction/completed-render coverage is retained in #349;
the source-bound picker/Markdown comparisons below qualify only their selected
controls, not a rerun of every family on the newer head. Even completed
offscreen reports cannot qualify About/menu
idle CPU, input-to-display, native clipboard/link handoff, packaged updates,
mixed-DPI or platform menus. CP-16/17 budgets and all native/manual checks remain
unchanged; no new latency budgets are implied.

The CPU semantic fixture test now includes both widths for all 52 bounded
variants. Chip targets are settled and revealed through the real scrolling
controls when present, with unchanged active identity and zero terminal input.
The single first-chip menu has no movement actions, the inactive-middle menu
has both directions, and the read-only-last menu has only Move left; all retain
Close.
This automates fixture reachability, not native chip interaction or completed
WARP rendering. AS-03, native narrow-window/animation usability and the
matrix's remaining platform prerequisites stay pending.
The 2026-10-06 release comparison at clean cumulative `5fa487c` preserves all
eight picker PNGs against `cbdc2aa` and passes forty measured original-renderer
pixel guards. Each Save As control executes one additional eligible editor
panel paint, with shared-host completed draw/readback medians 22-34% lower.
Open File's unchanged route has opposing normal/narrow timing movement, not
an established gain or regression. See the
[source-bound scene record](../validation/windows-warp/README.md#2026-10-06-source-bound-picker-and-markdown-observations);
no native row or latency budget changes.

A separate `textureless-black` opt-in adds same-frame picker backdrop attribution
to that eight-scene selector on Windows x64. It requires an exact unique black
translucent full-root untextured rectangle, retains every pixel across six
balanced ordered pairs and observes the one additional executed callback.
Invalid or ambiguous candidates fail; the production shader/guards and native
classifications are unchanged. Clean `90c0ed5` completed all eight actual controls:
eight preserved PNGs, forty ordinary and ninety-six paired measured pixel guards,
original alpha/geometry and exactly one additional executed callback passed.
Six balanced pairs observed 22.8-62.7% lower completed draw/readback medians.
This establishes a shared-host backdrop-route/batching contribution, not native
latency, a shipping optimization or native/manual acceptance; see the
[completed attribution record](../validation/windows-warp/README.md#2026-10-06-completed-same-frame-picker-attribution).

The measured route is now narrowly wired to the exact owned Open File/Save As
backdrop while retaining the ordinary Modal and all live content/responses.
Full pixel/response and unsupported/origin/transform/colored-fallback controls
cover the two-scale renderer slice; the opted-in attribution retains an
explicit test-only ordinary route. Clean `675a007` completed all eight actual
default controls, preserving eight reference PNGs/forty measured guards and
observing one additional executed callback per draw. Completed draw/readback
medians are 21.7-46.8% lower while construction medians rise 0.067-0.313 ms.
The same-binary legacy attribution also preserves its forty ordinary and
ninety-six paired guards. See the
[default-path record](../validation/windows-warp/README.md#2026-10-06-default-picker-backdrop-observations);
native input/presentation, hardware/mixed-DPI and resource evidence remain
separate. No native/manual classification or accepted budget changes.

A further explicitly opted-in picker-frame diagnostic retains the current
default backdrop and converts only one unique complete opaque frame plus its
original black shadow. Full-frame pixel and actual callback/order controls
cover the two-scale path; selection/geometry rejection is device-free.
It records unchanged fill/stroke/rounding/blur and requires six balanced pairs,
without accepting native latency or removing a visual effect. Clean `2056b48`
now passes all eight actual picker controls with eight encoded predecessor
PNGs, forty ordinary and ninety-six paired guards: drawing/readback medians
are 53.0-68.5% lower and all 48 converted draws are faster within their pairs.
The same binary preserves all eight legacy backdrop controls and their
forty/ninety-six guards. These are shared-host whole-frame route observations,
not production enablement or native acceptance; no manual classification changes.

The seven application confirmation/refusal paths now also use the existing
shared modal painter. `safety_modals_preserve_pixels_focus_and_cancel_with_shared_painting`
compares the actual live-close, risky-paste and final dirty-document prompts at
normal/narrow widths and scales 1/2: off/on exact pixels, safe default focus,
two additional executed backdrop/frame paints, real Cancel and zero transport
input. Other confirmation policies retain their existing deterministic tests;
the three representative prompts do not qualify every native/modal variant.
AS/PS/FD/CP-15/CP-16/CP-17 native, accessibility, hardware, mixed-DPI and
physical-latency evidence remains separate. No manual classification changes.

Port Forward Manager and SFTP collision decisions also use that same guarded
modal painter. `port_forward_modal_preserves_pixels_focus_and_close_with_shared_painting`
and `sftp_collision_modal_preserves_pixels_focus_and_choices_with_shared_painting`
compare ordinary/optimized full pixels at normal/narrow widths and scales 1/2,
require executed backdrop/frame conversion (with ordinary frame fallback when
the original frame extends beyond the viewport), preserve focus and exercise
Close/Cancel/Escape, permitted choices and batch-only scope. The forwarding
dialog's nested popup stays ordinary; the explicit outer-frame selector still
rejects duplicate owned candidates and preserves the original strict ambiguity
fallback. Existing admission and transfer-authority
tests remain required. TI-11/SFTP-03/CP-16 native accessibility, adapter,
mixed-DPI, input/display and resource evidence remains open; these controls are
not new measured latency gains or native acceptance.

The separate production successor now converts only the owned
Open File/Save As complete opaque frame and original shadow on the installed
eligible panel renderer. Device-free controls cover normal/narrow same-call
selection, ambiguous/clipped refusal, independent test-only frame/backdrop
controls and live no-renderer Modal input/responses. Its focused two-scale pixel,
response, callback and frame/context/other-modal fallback regression now passes
on explicit DX12 CPU rendering. The first parent run failed because the test
reused an already-used RenderState; fresh ownership for each comparison arm
repairs that fixture without changing production or weakening any guard.
Clean cumulative `b262aa4` now passes all four release GPU controls and the
actual eight default pickers: eight encoded predecessor PNGs, eighty combined
before/after measured guards and one additional executed frame callback.
Drawing/readback observations are 53.7-70.7% lower, while six UI construction
medians rise by 0.015-0.096 ms and two fall. Both same-binary frame/legacy
diagnostics retain eight PNGs and forty ordinary/ninety-six paired guards each.
The `2056b48` result remains separate diagnostic predecessor evidence.
CP-06/CP-15/CP-16/CP-17 and native/hardware/mixed-DPI,
physical latency, accessibility and resource acceptance remain unchanged.

Four opt-in large Markdown WARP controls now use the actual Preview/Source
viewer at normal/narrow widths, with 400 owned sections/fences and no external
resources. CPU readiness proves the rendered heading or raw Source marker and
final section's code. The replay preserves exact original-renderer comparison,
draw/readback buckets and observed production panel paints; it is not a
surrogate editor fixture. This automates bounded `MD-04` construction/rendering
evidence only. Find, real scrolling, native screen-reader delivery, physical
input-to-photon and CP-06/CP-16/CP-17 evidence remain separate and unmeasured.

The same dated cumulative comparison preserves all four Markdown PNGs against
pre-optimization `abb4a01`, passes twenty measured original-renderer guards and
observes exactly one outer-frame panel paint per current draw. Completed
draw/readback medians are 52-66% lower, but normal-width Source UI construction
is effectively unchanged. This is combined shared-host offscreen evidence,
not isolated preparation-cache attribution or native presentation.

The bounded Source-geometry successor at clean `a295d65` also preserves those
four current `5fa487c` PNGs and twenty measured original-renderer guards.
Normal/narrow Source UI medians are 3.684/2.766 ms versus 5.774/5.101 ms,
but all four completed draw/readback medians increased. The Preview construction
controls also moved, so this shared-host comparison is not isolated net-speedup
or native-latency evidence. The
[complete Source record](../validation/windows-warp/README.md#2026-10-06-bounded-source-geometry-observations)
retains the adverse observations; CP-06/CP-16/CP-17 classifications stay unchanged.

Six subsequent alternating source-frozen process pairs preserve 24 matched
encoded PNGs and 240 measured pixel guards with identical submitted work.
The earlier large adverse Source drawing movement is not consistently
reproduced: normal/narrow candidate drawing is slower in two/one of six pairs.
All samples, the adverse Preview construction observations and the invalid
first launcher attempt remain in the
[balanced Source record](../validation/windows-warp/README.md#2026-10-06-balanced-source-controls).
This is additional automated offscreen evidence, not native/manual acceptance
or proof of a host cause; existing classifications and budgets are unchanged.


`TYPE-01`/`TERM-01` glyph-layout retirement has automated survivor, hot-set
churn, bounded slot, forced-collision, owner-drop and reset checks, alongside
existing both-platform rendering baselines. The 4,096-entry limit is unchanged;
tracking adds bounded metadata and avoids wholesale invalidation, not a
lower-retained-RAM guarantee. No new GUI/native workflow is introduced. NP-05
appearance/usability and CP-18 native resource/latency obligations remain open.

### Experimental Direct2D qualification

`TERM-01` unchanged-frame preparation now has deterministic native work-count
and exact-pixel controls at 100%, 125% and 200% scale. Within an additional
1-MiB complete-source payload bound, exact warm frames skip native conversion
and region materialization; atlas identity/equal replacements, unused vertices,
aggregate budgets, refusal/recovery and explicit redraw remain covered.
Over-budget snapshots keep ordinary preparation. See the
[work control](../validation/direct2d/README.md#unchanged-frame-preparation-work-control).
This automates avoided-work evidence only, not paired CPU/timing, total
resources, native-window or physical-latency qualification. CP-18 remains open.

`TERM-01` atlas preflight has automated copy-refusal, font-delta, replacement,
snapshot-owner retirement and recovery evidence. Backend-owned admission
preserves the existing single-texture/aggregate limits; eligible zero-retention
controls still capture, and ordinary fallback remains the pixel oracle.
Accepted ADR 0045 changes only ADR 0043's oversized capture ordering. CP-18
resource/presentation/latency and #297 attribution remain open; no native
evidence is relabeled.

Native quad preparation has a device-free deterministic allocation control in
`crates/festerm-windows-direct2d/native/quad_tests.cpp`. It compares the actual
production predicate and complete prepared operations with the frozen former
predicate over cold/warm/mutation/refusal, exhaustive topology and dense glyph
cases. Two heap allocations per valid quad become zero, with at most two
borrowed stack pointers and no retained allocation. Windows CI's existing
Direct2D self-test includes this control; `-QuadSelfTestOnly` runs it without GPU
work, timing or Python image dependencies. Exact native framebuffer tests remain
the separate automated pixel/lifetime oracle. This allocation evidence does not
advance CPU, native-window, sustained-resource or latency acceptance and does
not attribute #297; a baseline/candidate coordinator slot must include actual
capture/preparation as described in `validation/direct2d/README.md`.

Issue #298's font-atlas copy mechanism has deterministic coverage for trusted
revision invalidation, same-frame glyph pixels, DPI/font changes, unchanged
snapshot identity, preserved ordinary font deltas, 64 MiB retention and painter
teardown. Native upload/retained-frame tests cover equal-Arc adoption and changed
alpha pixels without changing older surfaces. The opt-in
`profile_native_font_atlas_capture` compares cache-disabled and cached capture
at identical 20 Hz cadence with small/grown atlases, actual native frames,
capture bytes/time, uploads and process CPU. It is offscreen mechanism evidence,
not a native-window comparison, sustained resource acceptance, physical latency
or attribution of #297. CP-18 and those remaining native/manual checks stay open;
see ADR 0043's accepted snapshot ownership/vendoring contract and
`validation/direct2d/README.md`; that disposition accepts no native
performance/resource/presentation gate.
The 2026-10-03 source-bound eight-case offscreen control passed copy/upload,
pixel and unchanged-cadence checks, but failed the external quiet-host guard.
Only its deterministic mechanism evidence is recorded; process-CPU improvement
remains unqualified pending an exclusively quiet host.

**Window-identity correction (#242):** The Windows CPU and OS-input probes
share `scripts/windows-application-window.ps1`. A native Win32 regression
(`test_windows_application_window.py`, run by Windows CI) covers visible helper,
hidden, owned, wrong-PID, stale and ambiguous windows without desktop input.
CP-16/17/18 CPU samples require the actual application HWND to remain
foreground, responsive and maximized at unchanged physical size/DPI.
Desktop input during the fixed warmup or measurement is recorded as
`invalid-input`, not a pass or a confirmed CPU regression. JSON includes
window identity and approximately one-second CPU/GUI-frame intervals.
`-DebuggerPath <path-to-cdb.exe>` optionally captures thread times and stacks
after a budget failure, before cleanup; a post-sample capture may already be
cold and must not be described as a hot stack. No warmup or CPU/FPS budget
has been relaxed. Forced cleanup after a pending close is reported explicitly.

Earlier native results did not record this window identity and are not
complete maximized-window qualification. Fresh observations are recorded in
`validation/direct2d/README.md`. A verified-window 10.638% background-idle
failure was unresolved at the probe-correction stage; correcting the probe
alone was not a rendering fix. The later hot-stack investigation and Launcher
rasterization mitigation are documented separately in
`validation/windows-warp/README.md`, without retroactively classifying that
older sample.

**Active TUI versus quiet terminal:** `replay_terminal_tui_workloads` adds real
Copilot/Vim/htop/tmux captures and four shared synthetic workloads with actual
completed rendering and the existing two-level per-channel native pixel
tolerance. Repainting the quiet fixture in this offscreen test is deliberately
forced; it is not an idle-CPU observation. See
`validation/terminal-performance/README.md` for opt-in execution.
The separate native comparison uses two isolated applications, temporarily
registers the bundled font with explicit consent, verifies Windows Terminal's
reported face and both 120x40 PTYs, and requires quiet warmup/sample intervals.
Unlike the maximized-window budget probe above, these windows are sized to a
matched grid; their different physical client/chrome dimensions are recorded.
Producer write completion and GUI frame counts do not prove displayed updates
or presentation latency. Native image/interaction review, mixed DPI, device
recovery, and issue #263's dragging investigation remain separate evidence.

Retained native rendering adds automated multi-frame pixel comparisons across
100%, 125% and 200% scaling, fractional clipping, erase/recolor/underline,
cursor, emoji, disabled-painter transitions and overlays. Native texture tests
also preserve older frame pixels after changed/erased regions and reject invalid
geometry before reuse. The optional TUI replay requires late localized updates
to redraw less than one quarter of the terminal surface. These checks are not
native CPU or presentation-latency measurements. Use the native driver's
`-FesTermOnly` mode for matched baseline/candidate binaries without starting
Windows Terminal or registering fonts; JSON records CPU capacity, memory
snapshots and whether geometry setup required a forced redraw.

Narrow-damage coverage additionally compares native partial/full pixels exactly
at 100%, 125%, 150% and 200%, including resampled glyphs, feathered/translucent
overlap, erasure, clipping, texture replacement, resize and immutable older
frames. Original-frame geometry limits and aggregate padded-raster fallback
remain enforced. A preparation-count regression covers 4, 8 and 31 separated
changes in a full-frame-clipped mesh at 1024- and 4096-pixel heights: each
retained update performs exactly one native geometry preparation, replaces a
small area, matches a complete native render exactly and preserves older
published pixels. This bounds preparation work independently of scratch area;
it does not eliminate per-patch drawing or final composition.
The [narrow-damage campaign](../validation/terminal-performance/README.md#narrow-damage-and-native-draw-culling)
initially completed a guarded 16-sample native ABBA sequence: localized mean CPU
fell 32.1%, with unchanged producer bytes/cadence; streaming/full-redraw remained
variable and have no claimed improvement. A fresh Windows Terminal comparison
completed all four workloads and the requested full-repaint control, but active
parity remains far off. All fesTerm workload windows still required forced
cleanup. Damage counters describe pixels replaced in the result, not temporary
raster padding or presentation. This evidence does not close CP-18, qualify
hardware/monitor transitions, establish physical latency or fix #263 dragging.

The optional `profile_terminal_residual_cpu` measures process-wide CPU with a
persistent offscreen target and completed submissions, excluding screenshot
readback from timing. It can include the real app chrome around a deterministic
fake session, but does not measure ConPTY or native presentation. Its solid-fill
omission and nearest-sampler cases are explicitly diagnostic. The probe also
isolates image copying, native solid patches, UI capture and unchanged
retained validation. `FESTERM_TUI_PROFILE_CASES` selects named cases with strict
validation. `FESTERM_TUI_PROFILE_COPY=1` adds a BGRA direct-copy compositor
experiment that requires exact initial/final pixels and owns the target outside
the production callback. The same-format shader is its control; cadence and
CPU-ms/frame must be reviewed, not CPU percentage alone. These additions do not
qualify native presentation or change the production renderer.
`FESTERM_TUI_PROFILE_SCENE=application-palette` opens and asserts the real
command palette over that synthetic terminal, retaining the original
application/terminal controls and reporting ordinary mesh bounds and solid-fill
triangle counts. This is optional offscreen attribution; removal of overlay
fills is still a pixel-changing diagnostic, not an accepted rendering change.
Native palette appearance, focus, input, presentation and CP-18 remain manual
or separately qualified evidence.
The palette's graphics-only textureless frame/shadow and opaque untextured
search/selection-rectangle paths have automated exact
RGBA comparisons for dark/light/short/query states at 100%, 125%, 150% and
200%, plus root opacity, nonzero origin, palette transform, secondary viewport
and translucent-frame fallback. Candidate geometry, invisible/root-transform
guards, current-renderer reinstallation and absent-renderer fallback are also
deterministic. Existing palette focus/navigation/dispatch tests remain separate
from graphics. `FESTERM_TUI_PROFILE_PALETTE_FRAME=0|1` is an opt-in test-only
same-source comparison; unset uses the production path. Automatic copy and
retention must still decline the overlay. Offscreen savings do not replace
native visual/input, sustained-resource, graphics-recovery, mixed-monitor or
physical presentation-latency evidence.
The rectangle extension additionally rejects textured/translucent candidates
and requires the same eligible opaque window frame. A same-source release BAAB
control preserves all four initial captures and each case's final pixels across
1,200 completed measured frames while reducing CPU work by roughly 49-52%. A separate
guarded native shipping/candidate/candidate/shipping series observed about 42%
less app CPU, with all output, overlay-ineligibility and ordinary-cleanup guards
passed. One candidate had lower GUI frame rate than its preceding baseline;
all four scores remain explicit. See the
[complete records](../validation/terminal-performance/README.md#opaque-palette-rectangle-follow-up).
These are shared-host efficiency observations, not physical display FPS,
latency, a resource budget, hardware qualification or complete CP-18 acceptance.

The separately guarded 2026-10-04 release BAAB comparison adds actual native
palette-open efficiency observations: approximately 44% less app CPU and 2.49x
constructed GUI frame rate on this Windows CPU adapter, with all four strict
desktop/input/foreground/geometry/output/fallback and ordinary-cleanup guards
passed. Source/binary identities, ordered output, host load and external final
captures are preserved in the
[complete record](../validation/terminal-performance/README.md#2026-10-04-guarded-native-palette-comparison).
This is one shared-host series, not physical presentation FPS, interaction
latency, sustained-resource acceptance or complete CP-18 qualification.
The fresh post-chrome native pair still measures 8.602% versus 0.446% localized
CPU; its campaign stopped at a later foreground-activation failure. Streaming,
full-redraw, force-full-repaint control and repeated parity evidence remain
incomplete. The measured renderer-host boundary and rejected experiments are
recorded in the terminal-performance README and #267; CP-18 remains open.
The fesTerm samples required forced cleanup after the graceful-close timeout,
so sample validity does not qualify shutdown behavior.
The production chrome/status-bar fill optimization has exact framebuffer
comparisons at 100%, 125% and 200%, including fractional clipping and translucent fallback. Native
before/after qualification still uses the isolated `-FesTermOnly` driver and a
fresh quiet-desktop interval; no installed application is changed by these tests.

**Owner-approved automatic WARP rollout (2026-10-03):** the supported Windows
x64 DX12 CPU/BGRA gamma, compatible opaque-root pipeline uses host-copy and
retention without on/off settings. All three former environment switches are
ignored. Policy matrices and a real Windows installation regression cover
automatic eligibility, hardware/platform/backend/format exclusions and
copy/retention activation. Target/lifecycle/error fallbacks remain required.
The owner accepts repeatable material process-CPU savings despite recorded
shared-host noise; exact percentages and broad native/resource/latency claims
remain unqualified follow-ups in #282/CP-18. The historical receipts below
are preserved, not relabeled as new-binary or default-smoke results. Native
A/B/C runs require their pinned historical driver/binary; current native probes
measure the automatic route and reject removed controls before desktop access.

**Historical default-off host-copy prototype (ADR-0040):** with owner authorization,
`FESTERM_EXPERIMENTAL_HOST_COPY=1` adds a final-target copy on the eligible
Windows x64 WARP/BGRA path only. Unset/`0` and all unsupported app routes retain
existing behavior. Deterministic exact-pixel coverage exercises DPI changes,
resize, fractional clipping, overlays, opacity fallback, screenshot-target
usage transitions, and older immutable callbacks after subsequent frames;
MSAA/depth and incompatible targets are rejected.
The real-app off/on plus reversed localized campaign passed desktop guards
and verified actual copy counters: localized mean CPU 8.448% to 5.158%,
streaming 5.246% to 3.520%, full redraw 11.805% to 9.152%, quiet counter-rounded
to zero. Producer completion and frame cadence were retained, but individual
displayed frames and latency were not measured. An initial input-contaminated
attempt was rejected; every accepted CPU sample required forced cleanup.
See the terminal-performance README for hashes, memory snapshots and all
result ranges. This does not close CP-18, approve the vendored architecture,
or qualify mixed-monitor DPI, native screenshot/overlay presentation,
multiwindow/transparent surfaces, device recovery, hardware-negative routing,
latency or graceful shutdown. That historical qualification planned both
host-copy settings and verified fallback rather than assuming a request executed.

The final prototype's isolated native-window self-smoke also passed with
host copying off and on: observed focus, four resize generations, real PTY
output continuity and CSI 6n recognition. Enabled logs contain actual copies
at changed sizes; disabled logs contain none. Both self-smoke processes exited
normally, unlike the separate CPU workload windows. This adds native
focus/resize evidence, not native screenshot, independent OS-input or general
shutdown acceptance.

**Historical default-off retained-prefix prototype (ADR-0041):** the owner separately
authorized retaining unchanged preceding window/chrome pixels. Its old controls enabled both
`FESTERM_EXPERIMENTAL_HOST_COPY=1` and
`FESTERM_EXPERIMENTAL_RETAINED_COMPOSITION=1`; isolated prefix experiments compare
against host-copy alone, while #282's native default-on qualification must also
compare the shipping shader path. The cache owns one immutable image up to
64 MiB and up to 1 MiB of exact signatures. Pixel regressions cover panel input
changes, DPI, terminal movement, clear color, clipping, overlays, disabled
painting, capture targets, full/partial texture changes, removal, renderer
replacement, actual managed-texture exports, external bindings and unkeyed
callback side effects. Additional regressions submit an older queued copy only
after rebuilding and destroying the cache, require ordinary pixels and recovery
after an oversized signature, and count both callback preparation phases on
cache hits. Separate pure tests cover exact bounds and identity keys.
The cache-owned limits exclude temporary capture/rebuild allocations and
images retained by recorded or in-flight GPU work.

The optional completed-work probe rejects missing reuse and mismatched initial
or final pixels. The native comparison driver records reused and rebuilt frame
rates and rejects active samples with no actual reuse. These safeguards do not
replace remaining native visual/lifecycle checks or qualify mixed-monitor,
transparent/secondary-window, recovery, memory growth, physical latency or
hardware-negative-routing behavior. Default enablement and architectural
approval remain separate from this prototype's implementation and measurements.
Separate offscreen ABBA/BAAB series on `8721b0b` and `d868509` completed with
exact pixels, bounded current cache resources, actual reuse and approximately
10 Hz cadence; source hashes, variable controls and results remain separately
documented in `validation/terminal-performance/README.md`. The later series
predates #280's syntax/fenced-loading merge. Native qualification is still incomplete:
an initial foreground failure produced no sample, then a separately authorized
attempt completed four off-mode workloads before desktop input invalidated the
first on-mode quiet sample. No matched native active-workload comparison exists,
no native improvement is claimed, and neither failure was retried automatically.

On publication commit `55db377`, both retained-prefix off/on native-window
self-smokes subsequently passed focus, four resize generations, PTY continuity
and CSI 6n, and exited normally. Enabled logs prove 93 prefix reuses and 12
rebuilds; disabled logs contain none. A newly authorized native CPU series
again completed only four off-mode controls before input invalidated on/quiet,
so no matched active comparison exists. Its five CPU windows needed forced
cleanup; this does not replace the normal-exit self-smoke evidence or qualify
general shutdown. All attempts remain separately recorded. The reusable
offscreen ABBA/BAAB runner and artifact validator are checked in, with synthetic
CI coverage rather than flaky timing assertions. Explicit default-on gates for
both copy experiments are tracked in
[#282](https://github.com/fes/fesTerm/issues/282).

The current-source Windows qualification driver adds a predeclared balanced
shipping/host-copy/combined series, a changing-title control and an opt-in
palette fallback control, with portable saved-evidence rejection tests.
Per-second process resources and external owned-client captures complement
the existing application counters; neither proves total in-flight memory or
displayed-frame cadence. The release-capable OS-input driver can independently
exercise maximize/minimize/exact restore without rebuilding during a run.
Restoring a minimized maximized window first recovers its maximized geometry,
then a separate restore recovers the original normal geometry. Activation and
every native CPU interval require a still-active, unlocked desktop; a
disconnected RDP session remains unavailable rather than a background pass.
CPU-window cleanup explicitly answers the ordinary primary Quit confirmation
and verifies the captured child tree, rather than counting a forced kill as a
successful shutdown. These are automation seams, not a declaration that CP-18
or #282 has passed. Mixed-DPI hardware, other architectures/GPUs, genuine device
loss, complete all-view interactions, independent latency, resource budgets and
architectural/default-on approvals retain their native/manual boundaries.

The 2026-09-30 final-source `5f2d601` qualification completed separate offscreen
ABBA/BAAB, saved-evidence, release routing/lifetime, ConPTY resize/shutdown and
controlled TUI/Direct2D replay checks. External initial/maximized WARP captures
are partial evidence: restore/focus failed, and the subsequently authorized
native A/B/C series stopped before launch on WTSDisconnected. No native CPU
comparison or independent latency result exists. CPU-fixture Quit confirmation
still needs native verification; the inhibitor was released. The
[sanitized report and raw evidence](https://github.com/fswiderski/fesTerm/releases/tag/qualification-x64-20260930-5f2d601)
preserve these failures and leave every compound #282 gate open.

On 2026-10-02, connected Windows DevBox functional input runs passed the
maximize/minimize/exact-restore sequence in shipping A (`0`,`0`) and requested
combined C (`1`,`1`), with real PTY acknowledgment, four resize generations,
eight reviewed owned-client captures and normal descendant-tree exit.
The OS-input fixture now uses its ordinary mouse-input path at a bounded,
physical-DPI, process/root-verified visible terminal point after restoration;
fully occluded points are refused. This addresses the background driver's
foreground assumption without changing the application's focus behavior or the
shared no-input CPU helper. Evidence is limited to that connected host at 200%
scale: mixed-DPI transitions, cache eligibility/native CPU comparison, the
CPU-fixture Quit path and the broader CP-18/#282 matrix remain unqualified.

The subsequent first native A quiet interval passed its strict interval guards
but failed normal Quit cleanup: the unique owned UIA invocation focused the
button without activating it. The failed series is retained, not a native
performance result. An untimed observer and two failing headless accessibility
tests established that terminal modal blackout removed accessibility requests
before foreground confirmation widgets rendered. The corrected view defers
those requests until after its own controls, preserving terminal blackout and
the ordinary confirmation policy. A clean committed `537bbcc` release then
passed a shipping-A (`0`,`0`) untimed native proof on the same connected 200%
DevBox: one owned UIA invocation was followed by exit code 0 in under one second,
without a second close request or forced termination. Both actual before-close
and confirmation captures were reviewed, and the app and two captured descendant
PIDs were independently absent. This qualifies that local-process Quit route,
not the full AS-08 platform/transport matrix or a balanced native CPU comparison.

The later clean `483ae06` / unchanged `AF411D78...` release completed all 60
balanced native A/B/C cases on that connected 192-DPI Windows x64 WARP host.
Both saved-checker invocations passed; 60 captures were covered by 14 reviewed
full-resolution unique images with exact SHA256 duplicate links. All 61 apps,
including the first failed palette control, exited normally and all 183 old
app/child identities were independently absent. The palette control stopped
before sampling because its case-sensitive UIA query used **Command palette**
instead of the actual **Command Palette** title; an untimed owned-window tree
and actual capture proved the mismatch. The corrected query has a portable
regression. Its fresh replacement completed A but stopped in B on new input
with foreground/geometry unchanged; the incomplete 2/12 control was rejected
and preserved, with both process trees normally exited and independently
absent. A later separately authorized fresh `fd9dd14` / unchanged application
control completed all 12 palette cases with strict guards and both saved
validations passing. All 12 owned trees exited normally and 36 old identities
were independently absent. Twelve captures were reviewed through six
full-resolution unique images and exact duplicate hashes. B/C host-copy frames
and C retained reuse/rebuild frames stayed zero while the palette was open,
qualifying that single-host ineligibility fallback. The high ordinary-
composition CPU cost is retained; producer completion/captures do not establish
settled presentation or displayed-frame cadence. See the
[single-host record](../validation/terminal-performance/README.md#2026-10-02-connected-single-host-balanced-evidence)
for raw-series boundaries and adverse results. CP-18/#282 remain open for
broader equipment, recovery, resources, latency and maintainer decisions.

**Unsupported-frame recovery (2026-10-02):** deterministic native integration
covers palette-budget refusal with unchanged ordinary-frame pixels, followed
by executed native painting when supported terminal content returns. Typed
SDK/Rust classification distinguishes a refusal from a real native failure
even when both use the same HRESULT; device/allocation/submission failures
still retire the painter. Retained native pixels are invalidated on refusal.
Strict CPU probes reject any refusal instead of accepting mixed paths.
Repeated native-window transitions and sustained unsupported-content resource
and CPU behavior remain CP-18 work, as do real device-loss recovery and
issue #297's degraded-process attribution. No broader acceptance is advanced.

| ID | Workflow and oracle | Evidence class | VM automation candidate |
| --- | --- | --- | --- |
| CP-18 | On supported Windows x64 WARP, verify automatic root-terminal/native copy/retention selection without settings. Exercise sparse/dense/scrolling/colored output, resize, selection/copy, cursor, emoji, overlays, mixed-DPI monitor transitions, secondary/transparent windows, initialization/render failure and device recovery. Confirm unsupported paths keep ordinary pixels, no blank/stale frame appears, all retired variable values are ignored, intrinsic fallback works, and hardware rendering is unchanged. Historical off/on comparisons require pinned historical binaries/drivers; only offscreen test executables expose feature controls. | Automated framebuffer + native performance + manual interaction; broader qualification remains open | Integrated GPU comparisons cover 100%, 125%, 200%, clipping, opacity and palette-budget fallback. `validation/direct2d/run.ps1` provides isolated replay through `FESTERM_RUN_DIRECT2D_PROBE=1`. On a known eligible WARP host, use `check-windows-idle-rendering.ps1 -IncludeSustainedOutput -DenseOutput -RequireSoftwareRenderer -RequireDirect2D`; actual native frames are required and CPU/FPS budgets remain unchanged. The aggregate optional runner includes sustained output without a retired-variable gate; dense/native-required checks are explicit CLI requests. The current native comparison driver builds its clean checkout and measures only automatic mode; A/B/C fails before desktop access. Owner-approved ADRs 0039/0040/0041 accept bounded rollout, not all CP-18 qualification. #244/#282 retain mixed-DPI, multi-window, device-loss, physical latency, sustained resources and representative-hardware follow-ups; #242 retains idle failures. |

The separately opt-in six-session aging probe under CP-18 automates a bounded,
owned fresh/churned/rebuilt GUI comparison, exact normalized pixels, native
damage, atlas/prefix reuse, completed CPU and sampled private bytes/working
set/handles/threads. Only idle demand is event-driven; active/frozen/background
frames are forced and paced. Public wgpu ID/vacant-slot snapshots and separately
held renderer/context teardown windows add bounded retirement discriminators,
not complete native/GPU allocation accounting or an approved resource budget.
This replaces no degraded-user-process capture:
multi-day behavior, native presentation, real persistent-shell reconnect,
WARP thread-stack attribution and complete GPU resource accounting remain
manual/native evidence under #297/#282. It never operates installed sessions.
See `validation/terminal-performance/README.md#bounded-six-session-aging`.
The additive short whole-owner loop (default three, bounded to eight rounds)
also drops the reporting instance before each held process-resource window.
Device-free automated regressions cover six-session backlog retirement and
stale clipboard completion/cancel after generation retirement; checker tests
reject incomplete new lifecycle, submission and process-memory declarations.
New Windows captures require OS-maintained lifetime peak commitment
(`PeakPagefileUsage`), not only sampled private bytes/peak working set, and a
final acknowledged process sample. Current caches, temporary CPU pixel-oracle
arrays and completed host submissions are classified separately; neither these
nor vacant registry slots count driver allocations or queued/in-flight bytes.
The implementation has deterministic automated coverage. On 2026-10-06 the
revised release probe completed all twelve phases and three whole-owner rounds
at exact clean cumulative `5fa487c`, with byte-identical normalized scenes,
completed submissions, expired weak repaint owners, dropped reporting
instances and the final acknowledged sample. The lifetime commitment peak was
588.672 MiB, versus 586.984 MiB maximum sampled commitment; final commitment
was 20.328 MiB. Zero public allocated/kept IDs do not erase the held whole-owner
post-drop observations of 142.543/144.055/148.203 MiB and 24/25/26 threads.
These remain adverse observations, not a leak diagnosis or complete driver
retirement. See the
[short resource record](../validation/terminal-performance/README.md#2026-10-06-cumulative-short-retirement-observations).
Native device recovery and multi-day attribution remain qualification work;
no process-resource acceptance cap or native/manual row is closed.

An additional explicit `-ThreadOwnership` aging-supervisor discriminator can
correlate sampled TIDs with real creation FILETIMEs, existing thread CPU and
bounded owned-child description/start-module labels across complete UTC-clipped
sampling intervals. Unavailable, unnamed, unmapped and raced metadata remains
explicit; it samples no foreign process and changes no core/GPU lifecycle path.
Description admission inspects at most 257 UTF-16 units before an explicit
maximum-256-unit managed copy; a longer prefix remains unavailable without
copying the full description. Inventory/label limits are admitted-output bounds,
not total native/transient allocation ceilings: OS description buffers and
thread/module API collections are materialized before their admission checks.
Historical undeclared captures lack that identity/metadata evidence. Inspection
of the existing short capture found new TIDs `42692` and `39200` still present
at completion and zero matched held-window CPU deltas; those unlabelled,
creation-identity-free observations do not demonstrate an app-owned causal root.
On 2026-10-06 the separately authorized labeled capture completed at exact
clean cumulative `8f4b874`, after #367/#368. All twelve six-session phases,
three whole-owner rounds and normalized pixels pass. Independent raw
correlation confirms 99 samples, 2,487 known creation-bound thread observations,
41 distinct identities and all seven complete held windows. The first two
whole-owner windows each add one unnamed identity labeled `ntdll.dll`;
the third adds none, and both new identities are observed at final
acknowledgment. All admitted held identity CPU deltas are measured zero.
Public allocated/kept IDs again drain, but held commitment remains
144.605/143.457/145.254 MiB with 25/26/26 threads; these are a separate
capture, not improvements attributed against the earlier unlabelled run.
Descriptions/start modules are not stacks or private-byte attribution, and
no leak, driver-allocation or resource-cap acceptance is implied. See the
[owned-thread discriminator](../validation/terminal-performance/README.md#optional-owned-thread-identity-discriminator)
for schema, inventory/payload bounds and optional-suite invocation, and the
[actual labeled record](../validation/terminal-performance/README.md#2026-10-06-cumulative-owned-thread-observations)
for source-bound execution. CP-18/#297/#282 and native/multi-day qualification
remain open.

The same source's fresh-build OS-input/lifecycle attempt stopped at initial
foreground activation before any input or external captures. The existing
separate-GUI-thread/no-input activation calibration independently failed with
the same error, despite passing active-RDP/default-desktop preflight. The
failed receipts are preserved; the owned app and descendants closed normally,
without forced termination. Native lifecycle, automatic-route CPU observations
and physical latency remain unqualified in this attempt. No safety guard was
weakened or failed attempt replaced.
The 2026-10-04 source-pinned 120/400-cycle runs passed all 24 phases and exact
normalized pixels, without reproducing the multi-day plateau. Moderate process
memory growth remains an observation requiring separate attribution; no
native/multi-day acceptance row is closed.
The subsequent optimized 400/1,200-cycle matrices added all 23 public registry
reports and four independently clipped held-teardown windows each. Counts stayed
flat through churn; full fixture/context destruction cleared public IDs and most
private memory, while renderer-only destruction did not. Early release spikes
and remaining workers are recorded. This is partial ownership/lifetime evidence,
not complete GPU retirement, a leak finding or a resource-budget acceptance.

### Desktop Markdown file associations

| ID | Scenario | Evidence class | Current evidence / remaining acceptance |
| --- | --- | --- | --- |
| CP-19 | Install the direct-distribution macOS app, current-user Windows NSIS package, or Linux Debian/integrated AppImage. Choose fesTerm in Open With for `.md` and `.markdown`, cold and warm, including multiple files, spaces/Unicode, a blocking dialog, an existing dirty document in another window, and a missing file. Also launch the Linux desktop entry/AppImage with no files: the main application must open without a document error. Confirm document tabs, no terminal input/upload, unchanged default handler, and clean upgrade/uninstall association behavior. | Automated routing/packaging + native lifecycle + usability | Deterministic application, ingress and packaging coverage accompanies the implementation. Native installed-package menu discovery, OS foreground/focus restrictions, upgrade/uninstall and AppImage desktop integration remain qualification work; no Store/mobile document-access claim. |

On 2026-09-28, an isolated macOS bundle with private configuration/runtime paths
received a cold LaunchServices `.md` open, a warm `.markdown` open, and a real
secondary-process CLI open in the same responsive frontend. The secondary
exited without creating its configuration file. The temporary process and
LaunchServices registration were removed afterward. The committed main-thread
AppleEvent harness separately covers the AppKit launch/handler-replacement
interval, cold buffering, warm backpressure ordering and non-file rejection.
Native package smoke asserts generated macOS/Linux metadata and Windows
installed/upgrade/uninstall registration while preserving a sentinel default.
This is not a claim about Finder menu presentation or Windows/Linux foreground
behavior, and does not close CP-19.

## JavaScript terminal program vertical slice (JSP-01)

Deterministic supervisor tests cover final completion arriving across a worker
exit, with malformed/truncated/missing frames, unsuccessful exits, foreign
generation and deadline/disclosure controls. Existing confined-process fixtures
also exercise stale input followed by live input and normal close. These are
component checks; packaged confinement, GUI/native lifecycle and resource
qualification below remain required. The observed CI close `Protocol` failure
does not identify which rejection branch ran.

| ID | Scenario | Evidence class | Current evidence / remaining acceptance |
| --- | --- | --- | --- |
| JSP-01 | Build with `javascript-program-dev`, open the palette, then choose **Start JavaScript Save Fixture (developer)**; commit once, close, and choose **Resume JavaScript Save Fixture (developer)**. For a digest-registered program, verify Settings defaults to save data denied, Allow save data is independent per digest, 4/8/12 KiB limits are exact, and Reveal plus Delete target only that namespace and refuse a live writer. Repeat Start while a save exists, Resume after moving the fixture's data aside, attempt a second concurrent writer, then exercise corrupt/future envelopes and a schema-1 save. Move/adopt a live tab across windows, close the source window, start five programs, close the last window and quit with several workers. Exercise ordinary checkpoint close, privacy cut with a full output queue, hostile input, portable unexpected-exit cleanup and a deliberately stalled local save. Confirm precise quota/existing/missing/busy/corrupt/future/migration/uncertain/unavailable/cleanup failures; stalled I/O keeps quit cancelled and the writer retained, never reporting successful cleanup. No paths/handles reach JS; migration is explicit and recoverable. | Automated desktop + native lifecycle + usability | Portable tests cover digest-bound Settings policy, exact quota refusal/deletion, strict framing, typed storage results, exact operation IDs, explicit mode params, load/commit runtime calls, atomic revisions, conflict/uncertain recovery, exclusive locks, schema policy, recoverable migration, shared four-program/512 MiB accounting, pre-spawn refusal, cross-window adoption, source-window survival, aggregate quit/reap, failure-after-cleanup ordering, an idle-runtime exit wake, storage reopen after release, stale-command/output suppression and privacy termination without checkpoint close. Real process crash/power loss, OS lock/suspend event timing, packaged confinement, real-filesystem stalls/durability, actual aggregate RSS/CPU measurements, keyboard/IME/paste, GUI/native visual/usability and platform lifecycle qualification remain required. |

## Staged MCP and JavaScript automation (AUTO-01 through AUTO-08)

Portable preference fixtures keep pre-save reserved input in all five MCP-disable
or save-failure revocation cases. The successful JavaScript-disable case checks
that the same MCP grant/lease, direct-input binding and metadata remain live,
then reserves fresh ordered input after saving. It does not promise that a
250ms backend reservation survives a configuration save. The six-session aging
notification/drain fixture uses the existing frozen ingest-clock seam with the
unchanged frame budget; a separate tick-clock regression checks budget exhaustion
and progress on the next update. These fixtures add no native acceptance.

Native acceptance remains **deferred**, except for the partial probes explicitly
recorded below. The planning contract is
[ADR 0065](adr/0065-mcp-and-javascript-automation.md) and the
[automation design](automation-design.md). A documentation PR does not prove
confinement, protocol interoperability or native usability. Use only owned
fixtures once the named prerequisite implementation exists.

The P1 implementation adds native settings/pairing, private local transport
and bounded observation (`AUT-05`–`AUT-07`). The owner-accepted desktop beta
activates it on macOS, Linux and Windows behind **Enable local MCP (Beta)**,
with native lock/sleep monitors that fail closed. Deterministic tests are not
native pairing, settings usability, containment or input-ordering evidence.
A separate owner-accepted desktop beta runs JavaScript workflows behind
**Enable JavaScript workflows (Beta)**; see the checks below.

### JavaScript workflow authoring checks

With JavaScript workflows disabled, choose **New JavaScript Workflow** from
More actions (not the command palette). Expect a dirty untitled
`.workflow.json` editor whose bounded template validates without saving and
shows a `WORKFLOW` origin marker. Open an ordinary JSON file and confirm it
has no **Validate** action. Opening `draft.workflow.json` normally marks it as
workflow source. Use **Open JavaScript Workflow Source…** for a local workflow,
edit it without saving, validate both good and malformed buffers, then edit
again before and after validation. Expect the result to become stale or clear,
without blocking the UI. Check validation feedback names the failed field or
manifest/module rule; JavaScript failures show the module line and JSON source
position. At 360 px confirm Validate and Editor actions remain visible while
secondary actions move into the 30 px Actions menu. Duplicate the view, Save As
and move views between windows. At the 360×240 minimum window, confirm the
validation result is visible on the first frame and Esc dismisses it and
returns to the editor. Expect the marker and ordinary editor
undo/conflict/find/Vi behavior to survive. None of these steps may change the Settings workflow selection,
queue a workflow capture, require a preference, execute source, or offer
Run/Stop/status.

Register a saved workflow with **Register…** and reopen fesTerm. Expect the
workflow to appear as registered metadata without automatic execution, and
expect editing/deleting the original file to leave the registered immutable
artifact unchanged. Choose **Review Run**, exercise the existing target,
capability and parameter review, and run only after that native approval.
Delete the registered entry and confirm it is no longer selectable.
Corrupt one private artifact in a disposable fixture and confirm review refuses
it without falling back to the source file.

With both automation opt-ins saved on, launch `festerm --safe-mode` and
confirm the title and Settings identify Safe Mode. MCP and JavaScript must be
effective-off, registry metadata/activation must be suppressed, and editing or
validating a workflow remains inert. Try enabling either preference: it must
not change the saved configuration or escape the process fence. Close and
restart normally; confirm the saved opt-ins return. Also open About, choose
**Restart in Safe Mode…**, exercise Cancel and dirty/live-session protection,
then confirm the replacement process starts with Safe Mode.

### Desktop JavaScript workflow beta checks

Use a disposable configuration as for MCP, with `javascript_enabled = true`
instead, a disposable local shell, and
[`docs/examples/hello-terminal-workflow.json`](examples/hello-terminal-workflow.json).

1. In Settings choose the bundle and review its source. Expect "Start privacy
   monitoring"; start it and expect the Run form with only local terminals.
2. Pick the terminal, enter `hi`, tick the review checkbox and click Run.
   Expect an input review showing `echo hi`, then `Keys: Enter`. Approve both;
   expect exactly `echo hi` to run once and "Workflow completed".
3. Run again and choose Deny for the first input; expect no write and the run
   to end. Run again and click Stop while an input is pending; expect no write.
4. While a run waits for approval, type into the terminal, switch tabs, close
   the tab, disable JavaScript, and lock the screen (separate runs). Expect
   refusal or cancellation and no write after each.
5. Kill the contained worker process (`festerm-automation-js-worker` on Linux,
   otherwise `festerm --automation-worker`) during a run;
   expect a visible failure and no further access.

*Automated (macOS, 2026-11-05):* a real-worker end-to-end test runs the example
through the contained worker, approving both inputs, and observes exactly
`echo hi` and Enter on a test PTY. Linux uses its separately packaged helper;
macOS and Windows use the app's early worker branch. Not yet run: steps 1–5
natively on any platform.

### Desktop MCP beta checks

Use a disposable configuration (`FESTERM_CONFIG_PATH`, plus `XDG_STATE_HOME`
on Unix to isolate the broker endpoint) containing `schema_version = 1` and
`[settings] mcp_enabled = true`, and a disposable local shell.

1. Launch fesTerm, then connect an MCP client to `festerm --mcp` with the same
   environment. Expect `initialize`, `tools/list` and `festerm_pairing_status`
   to succeed and `festerm_sessions_list` to return `NOT_AUTHORIZED`.
   *Partial probe (macOS, 2026-11-05):* passed with a custom JSON-RPC driver
   and the official TypeScript SDK client 1.32.2. Native approval was not
   exercised.
2. Match the verification code in Settings, share one terminal and approve.
   Expect reads of only that terminal; revoke and expect refusal.
3. With controller registration enabled, register, associate one local
   terminal, request input, verify the escaped review text and approve. Expect
   exactly one write; cancel a second request and expect no write.
4. While a grant is live, lock the screen (macOS `Ctrl-Cmd-Q`; Linux
   `loginctl lock-session`; Windows `Win-L`) and separately sleep the machine.
   Expect Settings to show privacy loss, the channel to close and no access
   after unlock until a new pairing and approval. On Linux also try a desktop
   that does not set `LockedHint` and record the result.

Not yet run: steps 2–4 on every platform.

The Windows monitor's ownership model has local fault-injection fixtures for
stalled TLS destruction, a held model admission lock, repeated monitor-slot
reservation, supervisor callback attempts and retained failed-submission
storage. The portable fixtures passed on macOS, and the Windows code was
cross-checked but not run natively. These fixtures are not native cancellation
or UI evidence.
Before qualification, `AUTO-03` must additionally verify real Windows listener
registration/cancellation and pending/unknown cleanup reporting, including
shutdown/restart with a stalled listener. The coordinator now retains cleanup
through join and slot release off the UI thread, blocks restart on unresolved
cleanup, and marks native privacy loss before acquiring admission. It
retains independent blocking paths, so UI responsiveness and a physical
recipient fence remain unqualified. OS lock and client-exit notifications can
arrive without a documented upper delay; verify the event-driven cut after
detection without claiming a cutoff at the actual OS event. Effects admitted
before the cut can complete. The fixtures cannot qualify admission, privacy,
or final-recipient fencing, and
callback delivery is not proof of those fences. Panic hooks may observe caught
callback payloads. The desktop beta accepts these gaps as residual risk;
native privacy remains unqualified.

The record-framing tests cover a writer panic after an unknown partial write
and prevent channel reuse. Qualified native stream disposal and per-write
privacy guards still require the interoperability evidence in AUTO-04.
The experimental direct channel additionally exchanges encrypted frames over a
Unix socket pair after simulated comparisons and separates its handshake from
the stdio adapter. An experimental Unix Rust SDK connector now exchanges MCP
frames with a synthetic protocol host over that socket and exercises cancellation
and bounded queues. It provides no production endpoint; the actual peer, trusted
comparison, relay-resistant caller liveness and physical-recipient boundaries
remain unqualified.
A Windows-only fixture now drives the same experimental SDK and dormant host
through a local synchronous named pipe, including a queued response cut after
simulated privacy loss. It requires execution on Windows and does not qualify a
production endpoint or native authority. Before production use, measure the
20 ms retry loop's idle wakeups, energy and scaling, and qualify actual
client-exit, privacy and recipient fencing; the retry timer is not an
event-driven native lifecycle monitor.
A dormant host bridge now connects the SDK socket to the real coordinator in a
single-process test with simulated comparisons and observation approval. It
retains the original outbound frame and rechecks it through each physical
write, but has no qualified native admission, lifecycle wakeup or listener.
An isolated synthetic queue race also checks that the app holds admission from
its host validation through bounded insertion. It is not evidence that broker
liveness or a physical recipient is fenced.

Terminal-request encoding has deterministic text, key, mode and refusal tests.
The broker's exact direct-input binding, single-request rule and explicit human
takeover cuts have deterministic state tests, with no JS or observation scope.
Approval alone does not transfer another writer. An opt-in protocol catalog
models bounded input arguments and admission/unknown/refusal outcomes, but
the app does not select it and explicitly refuses input in the observation
path. These tests add no native consent UI or input dispatch. Actual queue
publication, takeover and platform behavior still require AUTO-03; P1 remains
observation-only.

The broker now has a separately approved discovery-only metadata slot with
independent delivery liveness, shared quotas and explicit cross-slot closure.
An inactive host seam freezes metadata source and control-sink guards before
synthetic consent and revalidates the combined closure through modeled input
publication. It refuses to compose with the legacy observation adapter until
that adapter has per-slot frame-delivery fences. These tests do not qualify
production metadata UI or implement an MCP route. AUTO-01 must
verify that users separately understand metadata disclosure, every approved
metadata-to-control flow, grant lifetimes and repeatable intentional control.
AUTO-03 must race each slot's expiry, takeover, target replacement and global
privacy/disconnect cuts against real publication, including ordinary-only and
metadata-only revocation while the other slot remains live. AUTO-01 must dismiss
revision-stale approval prompts without replenishing lifetime approval limits.
AUTO-04 must verify original
grant/connection fences at every nonblocking frame write, closure after an
interrupted partial frame and no automatic retry of uncertain input. Native
evidence for these integrations remains uncollected.

Controller enrollment now has a dormant application/native route as well as
non-authorizing kernel and protocol tests. The native Settings opt-in, chooser
and confirmation can be exercised with controlled synthetic peers; production
qualification and private bootstrap are still closed, so no real controller
client is supported. A separate synthetic host review now installs an
exact-enrollment metadata grant only after revalidating its association,
attachment and workspace revision. Tests cover two identically labelled
enrollments, scoped revocation and stale/cross-connection decisions. A new
metadata review still refuses active control and legacy observation. The
dormant metadata-first direct-action review requires the entire active
enrollment-source closure and tests rejection after grant replacement or a
source-window move. Its simulated decision is not a native handoff UI.
A synthetic-only input-review stage shows the complete escaped action and all
metadata sources, bounds each peer to one pending request, and exercises
cancellation, expiry, human/IME and terminal-mode changes, source retirement
and stale pointer/accessibility actions. Synthetic confirmation can admit one
action and retain its original bounded handoff for a later new matching wire
invocation. Tests cover changed actions and fences, original expiry and shared
budgets, queued cancellation, disarm and unknown outcomes without automatic
replay. Native usability must verify that long actions and every source can
actually be read and that repetition, budgets and uncertainty are understood.
A synthetic-qualified
current-window Settings review separately describes label and lifecycle status,
requires explicit confirmation and models cancellation and queued scoped
revocation. Stale snapshot, cross-window and admission-contention cases are
automated; qualified native usability and production metadata delivery remain
unverified. A test-qualified consumer enforces the reviewed label/lifecycle
scope and retains original grant, run, association and attachment liveness.
AUTO-01 must assess whether the exact disclosed fields, client code, target,
lifetime, exclusions and every metadata-to-control flow are understandable.
AUTO-03 and AUTO-04 must verify physical revocation
and recipient fencing, not merely the deferred broker cut.
The separately granted presentation state machine, app-command routing,
workspace revision and presented-input admission seam have deterministic
synthetic-source tests, including original-handoff/lease binding, wrong-backend
reservations and post-publication unknown outcomes. Pending native control
reviews are bound before simulated consent, including first-grant human input,
IME/preedit/paste, replacement and the first fresh proposal after takeover.
Tests also freeze all approved readable-source guards before consent and
exercise unreconciled source disconnect, attachment/lifecycle/registration
changes, publication ordering and unrelated-principal survival after retirement.
The combined opt-in MCP catalog has synthetic tests for current enrollment
capability and refuses production metadata delivery and presentation before
and after a modeled metadata grant. Separately enabled synthetic tests exercise
metadata reads and guarded queued writes. Native selection of identically labelled local
sessions, actual metadata delivery, real attachment/disconnect races,
actual activation confirmation (including Windows refusal), response/input
ordering and explicit human handoff/disarm remain deferred under AUTO-01,
AUTO-03, AUTO-04 and AUTO-05. No supported controller UI, real presentation
operation, direct-input adapter, production metadata consumer or native-platform
evidence is claimed.

Once an authenticated private bootstrap and privacy monitor are qualified, use
two disposable windows with identically named local PTYs and a controlled MCP
peer. With JavaScript off, explicitly opt in for new controller connections,
register bounded malicious labels, and verify registration opens no prompt.
Choose only a candidate marked `This window` in that Settings view, inspect
readable ordinary Unicode, escaped quotes/backslashes and spoofing controls,
bounded labels, and the frozen position, then explicitly confirm. Repeat from
the other window for the same registration and verify its association reference
changes while neither reference enables target metadata, observation,
presentation or input. Cancel from a sibling, unregister, move or close the
target, disconnect and lose privacy while choices/status frames are pending;
verify no stale decision or queued response survives and previously received
status never acts as authority. Test
preference disable and simultaneous actions, including a failed/uncertain save,
against confirmation. Switch away and back between selection and confirmation
and verify the tracked tab change cancels the old review even when the displayed
candidate returns to the same state. Do not infer success from a hidden window
title, physical focus or a device's claimed gesture. The app workspace revision
is not native foreground evidence. These are future native scenarios, not
evidence that the current gate is open.

Scoped creation has deterministic configuration snapshot tests only. Native
review and usability evidence, a shared configuration epoch, privacy and
attachment fences, exact fresh-session attestation, SSH trust/auth fencing,
broker/worker authorization and launch validation are deferred and unperformed.
These tests do not establish executable, device or secret-store pinning.
Capture does not retrieve secret-store contents, but copied profile fields may
themselves be sensitive. Trusted handling, no blind logging and no worker
disclosure remain required; redacted snapshot Debug does not sanitize accessors.

For the `AUT-05` preference owner, use a disposable configuration and two
Settings windows. Disable either enabled feature while the sibling toggles the
other feature or saves an unrelated setting; inspect both windows, restart and
verify that the successfully saved disable remains off. Test the reverse
directions and a sibling close. With a controlled denied pre-attempt write,
verify both live features stop, the warning says disk may remain enabled, and
retry saves the pair without resuming during that process. With an
indeterminate attempted write or poisoned gate, verify retry is unavailable
and manual reconciliation and full restart are required. While another save
is busy, verify retry is suppressed until its outcome is known. If the disk still
contains an enabled value, restart may read it; old grants must not reappear.
Verify same-pass action conflicts/overflow visibly stop rather than approve;
competing workflow selections, including two for the same path, must cancel
the preview and report a conflict instead of choosing a winner. Use the
deterministic multi-window fixture when native timing cannot reproduce this.
Indeterminate outcomes require the deterministic fault fixture if they cannot
be produced safely in native testing. This is not evidence for arbitrary
native storage failures, external writers, filesystem aliases or durable
restart reconciliation.
The local assembly also adds a synthetic preference/reservation regression:
verify a qualified future implementation independently races MCP disable and
indeterminate preference saves against presentation, metadata delivery and
backend input publication; a successful JavaScript-only disable must not revoke
an independent MCP control grant. The existing synthetic test observes metadata
liveness only after direct-input commit triggers coordinator revocation; it is
not independent evidence for a metadata response immediately after preference
change. A future metadata consumer must check shared stop/privacy/recipient and
separate discovery-grant fences at actual publication.

For AUTO-01/AUTO-04, once a qualified direct endpoint exists, compare the
complete fingerprints on the actual independent client and application
surfaces. Verify that Settings requires a complete peer value and a fresh
attestation after every edit, rejects mismatches, and makes a rejected, retired,
stopped or privacy-cut prompt non-actionable across windows. Exercise keyboard,
screen-reader, display scaling and disconnect timing on each supported desktop.
The egui harness and separate-process fixture use simulated human input; they
do not establish independent provenance or native usability.

Linux CI explicitly runs the unfiltered-only native fault-injection test;
ordinary filtered-container runs check inconclusive handling, not the holes.

The Windows inherited-stdout runtime contract test and separate positive-partial
feasibility experiment are not AUTO-03 or AUTO-04 acceptance. On native Windows run
`cargo test --locked -p festerm-windows-security --test windows_stdout_probe -- --test-threads=1 --nocapture`.
Its control-parser tests also run on other platforms with
`cargo test --locked -p festerm-windows-security --test windows_stdout_probe_control`.
The helper is job-contained and the controller drains observed test-harness
output before attempting the initial pipe mode change; a refusal remains a
failure even if a later diagnostic retry succeeds. The mandatory test requires
an observed one-byte backpressure condition, exact physical accounting of every
returned write count, bounded cleanup, restored modes and clean control EOF.
It accepts documented zero, full or short counts without claiming a positive
partial was observed. The separate strict experiment still requires an actual
positive partial; neither a zero write nor drained occupancy proves one. Run it
explicitly with
`cargo test --locked -p festerm-windows-security --test windows_stdout_probe windows_stdout_positive_partial_write_feasibility -- --exact --ignored --nocapture --test-threads=1`.
It is also registered in the optional PowerShell aggregate under
`FESTERM_RUN_OPTIONAL_VALIDATION=1` and `FESTERM_RUN_WINDOWS_STDOUT_FEASIBILITY=1`;
the POSIX aggregate records the Windows prerequisite. Production stdout remains
disabled/unqualified regardless of either result. A prior native run failed on
initial error 231 and observed no
positive partial. The revised
[native run](https://github.com/fes/fesTerm/actions/runs/42516446589) succeeded
in the initial mode change after draining 16 startup bytes, but also failed to
observe a positive partial write. A subsequent
[request-size experiment](https://github.com/fes/fesTerm/actions/runs/42520044762)
observed no positive partial at 4,097 or 8,193 bytes; initial requests of
65,537 and 131,073 bytes returned zero before the remaining scenario ran. In a
later [native run](https://github.com/fes/fesTerm/actions/runs/42523996156/job/128863387770),
a pending one-byte read yielded one physically accounted byte from a
131,073-byte request; [five repeats](https://github.com/fes/fesTerm/actions/runs/42525773510)
passed the same case. That is evidence for this specific pending-reader case,
not a positive partial write to a stalled recipient. The experiment remains
unqualified for exclusive mode ownership, final-recipient privacy fencing,
caller liveness, or the production adapter.

| ID | Scenario | Evidence class | Current evidence / remaining acceptance |
| --- | --- | --- | --- |
| AUTO-01 | On each supported desktop, review native caller/workflow/target/recipient scopes, malicious display names, cancellation, pairing/unpairing and keyboard ownership during grant prompts; exercise the multi-window preference and failure scenarios above. | Deferred native + usability | Partial implementation: observation pairing/native grant UI, desktop file selection and non-authorizing captured-source review, frozen-workflow binding components, and shared preference/failure handling. Deterministic preference regressions do not replace native warning, retry or multi-window usability evidence. Desktop source-view usability, iOS security-scoped access, pending-approval invalidation and platform path behavior still need qualification. Confirm disclosure, all-source/all-sink combinations and eventual shell control authority are understandable; pairing/import alone has no effects. A future direct-input approval must explicitly explain the target, remote-state uncertainty, expiry/budgets and that the approved action may be intentionally repeated throughout the live grant; obtain native handoff rather than accepting a device's claimed gesture, and distinguish approval from an explicit ownership cut. No native evidence collected for intake or workflow approval. |
| AUTO-02 | Run a malicious-worker fixture under the real installed sandbox on Windows x64/ARM64, macOS Apple Silicon and supported Linux distributions; attempt forbidden file/network/process/handle/debugger/IPC access and exceed CPU/memory budgets. | Partial native security + packaging | A Linux ARM64 VM exercised the worker's own seccomp denial probes and resource ceilings, including without Docker's seccomp profile. Additional automated probes cover `clone3`, `execveat`, reasserting parent-death SIGKILL and `pidfd_getfd`; fault-injected tests require an unfiltered thread and expected inert syscall results, refusing masked or unsupported environments as inconclusive. These do not prove all `prctl` options are denied, creator-death handling or owned-process cleanup. Automated subprocess tests cover the desktop application's early worker branch and qualification refusal; Linux package smoke requires the AppImage and installed Debian helper to report native qualification before receiving source. Installed executable provenance, the desktop executable's memory baseline, native x86-64 and broader Linux qualification, application integration and responsiveness remain open. macOS, Windows and iOS execution remain unavailable pending qualified confinement. |
| AUTO-03 | Against controlled local/SSH/tunnel targets, race human input, lock/suspend, disconnect, close, reattach/replacement, caller loss and expiry with each broker admission/delivery boundary. Include a grant that reads B and controls A, disconnect B without reconciliation, and preserve an unrelated principal's live grant through retirement. Once an independent adapter exists, also race MCP disable/restart/failure against its activity and global privacy loss against both. | Deferred native lifecycle + usability | Observation has deterministic epoch/revocation coverage; actual lock/suspend behavior needs platform qualification. Synthetic coordinator tests bind the human/IME/attachment fence and every approved source guard before a pending native review and through its grant and lease, cut stale source scopes, preserve unrelated grants, and reject pending input or another PTY's reservation. Component tests cover interactive SSH reservation ordering and replaced-attachment rejection, and an isolated OpenSSH fixture exercises ordered delivery and cancellation; no application adapter targets SSH yet. Production control/worker takeover and native handoff UI remain unavailable; text SFTP and other backends cannot reserve automation input. At real publication revalidate privacy, attachment, terminal modes, input/IME, any required presentation condition and immutable bytes. No stale writes/data, replay, takeover or exited-shell recreation; already admitted effects remain explicit. Re-unlock/recovery requires a new run/grant. No native evidence collected. |
| AUTO-04 | Exercise qualified local MCP clients with multiple principals, restricted workflow invocation, resource/status/result access, malformed requests, response loss, cancellation and result/backpressure quotas. | Deferred interoperability + native | The observation adapter implements MCP 2025-11-25 and has deterministic channel/attenuation tests. Verify `--mcp-keygen` output is configured as `FESTERM_MCP_CLIENT_KEY`; valid proofs show a stable public-key fingerprint across adapter restarts, absent keys stay connection-scoped, and malformed, mismatched or replayed proofs fail before MCP traffic. Authentication alone restores no grant. An official Rust SDK client exercises synthetic enrollment, separately approved metadata and reviewed input to a test backend, including disarm and refused, admitted and unknown outcomes. The experimental Unix connector reaches the actual coordinator from a separate test process through a test-only listener for observation and controller scenarios, with simulated comparisons and approval; this does not qualify native clients or delivery. A dormant host owner is exercised for readiness, guarded-close wake ordering, coordinator stop, deadlines and cleanup after cancellation. A reserved verifier wakes on normal coordinator stop or UI-owner destruction before fingerprint display; synthetic tests also retire a stalled or established direct peer after UI-owner loss. Other lifecycle wakeups and fencing of effects concurrent with UI-owner destruction remain open. The experimental Noise channel/record components remain unintegrated into a production endpoint; independently trusted human verification at both endpoints, per-write disclosure guards, relay/disconnect liveness and native UI evidence remain open. Future workflow tests must distinguish the start RPC lifetime from its connection-owned asynchronous run and parent-owned script children. For #524, verify no adapter replays lost input responses, and the client retains its durable uncertain-action interlock; a new intentional invocation is distinct and the kernel has no persistent write receipt. No cross-client disclosure, scope amplification or duplicate workflow run. HTTP, unattended triggers, command-job guarantees and iOS remain separately gated. No native evidence collected. |
| AUTO-05 | With a qualified native monitor and controlled local PTYs in multiple windows, enroll identically labelled targets, separately grant presentation, and race queued activation, actual key/foreground changes, away-and-back tab/window/focus changes between samples, native event gaps, lock, disconnect and human input against response and input admission. On Windows include an OS-refused foreground request. | Deferred native ordering + interoperability + usability | The dormant enrollment adapter restricts selection to the Settings window, but no production controller path or native presentation source is qualified. Synthetic host tests cover frozen core-encoded direct actions, ordered backend reservation and mode/target/review checks; they do not prove writer-epoch installation, native ordering or recipient fencing. A future source must prove complete transition delivery and a nonblocking freshness barrier serialized through publication; two identical AppKit/egui/current-focus samples are not proof. Confirm exact-target revisions are never restored after a missed transition, refusal never becomes success, wrong/replaced reservations cannot publish, no input escapes a stale handoff, and an error after publication is unknown without replay. Reapproval must be explicit. Synthetic tests are not OS evidence. No macOS, Windows, Linux or secondary-viewport qualification has been performed. |
| AUTO-06 | Create/open/edit/validate a workflow in multiple native editor views; exercise undo, Save As, auto-save and conflicts. With execution surfaces later available, exercise Run/Stop and status after view closure; later test built-in API completion/signature help against a pinned catalog. | Partial automated authoring + deferred native/usability/execution | Automated coverage now proves valid dirty draft/open/validation, schema-versus-syntax feedback, duplicate-key rejection, exact-source/revision stale-result fencing, off-thread validation, ordinary New File/JSON behavior, disabled and enabled preference authoring with no capture queue, More-only entry points, automatic `*.workflow.json` mode, 360/752/900/980 px action containment and non-overlap, and marker survival across duplicate/Save As. Native visual, conflict/auto-save/multi-window usability and marker moves remain manual. Editor Run/Stop/status, reviewed immutable version selection and completion remain unimplemented and deferred. Saving/opening/validation never execute or grant authority. |
| AUTO-07 | Discover and attach typed application hooks, inspect disabled/imported bindings, explicitly arm exact targets, and race delivery with edits, replacement, disconnect/close, takeover, lock/suspend, expiry and restart. Inject event storms and automation-originated delayed/child effects. | Deferred native security + lifecycle + usability | Prerequisites: separately accepted P4 arming/recipient policy, pinned event schemas/order, bounded queues and causal provenance; post-close metadata requires its own accepted scope. No event-induced prompts, grant renewal, retargeting, recursion or replay. Native disable/revoke is always reachable; overflow/gaps and stale/refused outcomes are explicit without payload logging or UI blocking. No evidence collected. |
| AUTO-08 | In the native editor Debug a frozen workflow with breakpoints, Pause/Continue, synchronous/async stepping, stack navigation and variable expansion. Edit the draft, close debugger views, saturate inspector budgets and race paused inspection/queued effects with takeover, expiry, disconnect, lock/suspend and revocation. | Deferred native security + lifecycle + usability | Prerequisites: P2 debugger feasibility and separately accepted P4 engine/protocol/containment, inert inspection and native UX. Verify correct source identity, unavailable unsafe properties, no getters/proxy/formatter execution, no cross-run/stale handles or payload persistence, no deadline extension or revoked Continue, and reachable Stop/status. Make admitted effects and still-running targets/children explicit; pausing never implies rollback. No evidence collected. |

For AUTO-03, a broker regression orders explicit ordinary-slot, legacy
metadata-slot and whole-principal revocation against admission and checks
independent enrollment metadata. Another orders ordinary and legacy metadata
grant replacement against guarded queue insertion and checks independent
opposite slots. Other cut, expiry and recipient-delivery paths still need their
own fences.

Synthetic AUTO-03/AUTO-04 dispatch tests now drive one reviewed wire action to
an ordered test-backend queue, race queued cancellation with admission and
settlement, exercise unknown results and exact-token disarm, and reject changed
review fences. They are not native UI, operating-system or final-recipient
evidence. A new matching wire invocation may reuse a still-live synthetic
handoff after revalidation. Production-qualified grant reuse and the external
client's uncertain-action interlock remain open.

## PowerShell and enterprise development gates

These gates belong to the owner-authorized `feat/powershell` work under
[ADR 0082](adr/0082-native-powershell-enterprise-and-sessiond-boundaries.md).
Backend/CLI fixtures do not establish a finished GUI workflow, corporate
authorization, broker support, or enrolled-phone acceptance.

Remote-session discovery and Enterprise GUI entry points are deliberately
hidden pending explicit owner approval. CP-24 and CP-21 retain their backend
and internal-surface evidence, but public native-GUI qualification is deferred
until that exposure is authorized. PowerShell profiles and local Running
Sessions remain exposed and retain their existing gates.

| ID | Workflow and oracle | Evidence class | Prerequisite / tracking |
| --- | --- | --- | --- |
| CP-24 | Query helper capabilities and current-user discovery using an isolated registry. Native SSH exec pins host/account/source and an exact live generation; explicit takeover, binary snapshot adoption and detach preserve the daemon. In the desktop picker, change endpoints, cancel discovery, reject stale selection, confirm takeover, use the normal terminal, and close/move tabs while work is pending. No workspace restores credentials, inventories or selected remote generations. | Automated helper, native loopback SSH/daemon and desktop routing contracts; cross-host/platform and native GUI usability remain separate | #256. The SSH path does not implement PSRP attachment or enterprise authorization. Windows OpenSSH/named-pipe and cross-host macOS/Linux interoperability need separate native records; existing CP-11 local policy remains unchanged. |
| CP-25 | Open a real native PSRP runspace; set state in one pipeline and read it in another; preserve all seven stream types and structured objects; reject unsupported prompts; cancel a running pipeline, exercise deadlines/budgets and close without silently replacing or reusing uncertain state. | Deterministic protocol/bounds fixtures plus passing isolated native interoperability; partial, not accepted | #256. [Run 42525629625](https://github.com/fes/fesTerm/actions/runs/42525629625) passed eight Windows PowerShell HTTPS/NTLM cases and a required PowerShell 7 case with retained state after confirmed cancellation, using an owned endpoint and non-admin identity. The native SSH composition fixture also passes against PowerShell 7.6.6 on macOS arm64 for structured output, state reuse, cancellation and close. See the [harness scope](powershell-enterprise.md#isolated-native-interoperability); deployed cross-host OpenSSH/HTTPS, corporate authentication and native GUI acceptance remain separate evidence. |
| CP-21 | Complete configured public-client PKCE sign-in from the enterprise desktop tab; reject mismatched callbacks and policy denial; list authorized projects and owned Dev Boxes with bounded, same-origin pagination. Cancel or switch account/configuration during sign-in/discovery, close the tab/window during pending work, and reject stale results. Keep tokens and connection URLs out of diagnostics/workspaces and never launch a discovered URL implicitly. | Loopback protocol fixtures and injected desktop lifecycle/routing contracts plus real tenant/native evidence; not accepted | #255. Requires an approved tenant/application/redirect registration, consent, Dev Center endpoint and account. Broker/device-compliance and enrolled-phone evidence remain additional gates; browser sign-in and API discovery are not Windows logon or embedded RDP acceptance. |

The current implementation/evidence boundary is maintained in
[`powershell-enterprise.md`](powershell-enterprise.md). Do not record a native
pass from a mock response, a CLI build, an Entra token, or an ordinary SSH shell.

## Native PowerShell desktop qualification

| ID | Scenario | Evidence class | Prerequisites and limits |
| --- | --- | --- | --- |
| CP-23 | Create/edit/duplicate a PowerShell profile, explicitly select HTTPS/NTLM or SSH, connect, run repeated stateful commands, inspect structured streams, stop a long command, and close during connection/execution. Preserve old HTTPS defaults; reject missing/wrong SSH pins, invalid subsystems and transport/source configuration without fallback. Switch tabs/windows during pending work. Restart a saved workspace into disconnected setup without restored secrets, command, output or runtime source. Exercise narrow/high-DPI layouts and keyboard focus. | Injected lifecycle/configuration/UI regressions plus native GUI and endpoint evidence; partial | #256. Each claimed client/transport requires an authorized HTTPS/NTLM endpoint or configured PowerShell SSH subsystem. PowerShell 7 and restricted/JEA configurations need distinct endpoint/permission evidence; broker/device-compliance and corporate Dev Box access remain CP-21. Unsupported host prompts/native-console applications and automatic reconnection are not advertised. |

## Local source address qualification

| ID | Workflow and oracle | Evidence class | Prerequisite / tracking |
| --- | --- | --- | --- |
| CP-22 | On macOS, Windows and Linux with multiple local addresses, exercise Automatic, fixed source and Ask on first connection for SSH/SFTP and the native PSRP fixed-source CLI. Observe the source at an authorized server. Cancel before connection; choose an unavailable address; disconnect its VPN/interface before reconnect; confirm no unbound fallback. Open SFTP from the live SSH session and exercise a separate transfer connection. Confirm profile edits do not alter the live session, new Ask sessions prompt again, and workspace restore does not persist a prompted source. | Deterministic config/UI/socket regressions plus native network and usability evidence; partial | Requires authorized IPv4/IPv6 endpoints and a controlled multi-adapter/VPN environment per platform. Adapter labels aid address selection only. DNS, proxy policy, strict interface binding and VPN-only enforcement are not established by socket source binding. IPv6 link-local scope selection is unsupported. No corporate interfaces, routes or policies are changed automatically. |

## Official host-bundle acquisition source boundary (HOST-05/HOST-06)

The GUI-free optional acquisition API is a source-only library seam, not a new
Desktop control or headless command. It fetches only the trusted current build's
exact native schema-2 `Package::Host` manifest/signature/archive from fixed
`fes/fesTerm` release URLs, authenticating with the unchanged updater root.
Controlled six-target synthetic fixtures exercise exact identity/owned bytes,
wrong identity/key/tamper, missing/404 assets, unsafe redirects, zero/oversized/
encoded/truncated/chunked data, configured connection/request/overall bounds and
cancellation/late-verification acceptance fences. Existing bounded transport is
shared without relaxing pinned Microsoft CLI's no-redirect rule.

These are not genuine publisher, native execution or released older-version
evidence. The synchronous verifier retains its existing bounded expanded/entry
limits and is not preempted mid-decoder; late/cancelled results are rejected.
No real assets are downloaded by fixtures. Genuine schema-2 release availability
remains unqualified, and 404 is an explicit **BLOCK**, never fallback. Trusted
first-verifier delivery and signed native release admission remain required
under HOSTSETUP-01/DT-05/DT-08. Desktop primary Setup's separate source/mock
composition now removes the manual-path prerequisite, as classified below.
The acquisition-only seam adds no extraction, executable staging/chmod/execution,
service registration, sign-in, grants, OS policy or prior `9dcc7c4c`
replacement/journal behavior changes.
See [the exact acquisition contract](host-release-artifacts.md#official-host-bundle-acquisition).

## Host-based Dev Tunnels stages 1–2 classification (#681)

The opt-in authenticated runtime source checkpoint adds an actual signed SSH
stream handshake and control/terminal dispatch, with four passing native TCP SSH
tests for inventory/terminal negotiation, revocation, replay and frame/client
bounds. The owned-daemon cases now run explicitly on Unix CI, including actual
signed-SSH lifecycle and real temporary deadlines. They use constrained test
policy/vault state and do not qualify protected production enrollment or an
installed multi-session shell host. HOSTAUTH-01, DT-07/DT-08, CP-11 and mobile gates
remain manual/native or deferred behind installed endpoint/approval qualification.
Fixed session and protected policy adapters are integrated. No service is
installed or Ready state asserted; legacy qualification is unchanged.

[ADR 0084](adr/0084-host-based-dev-tunnels.md) remains Proposed.
The corrected runtime/session/native-policy union has fresh owned macOS evidence for fourteen native
bridge routes, including two real signed SSH terminal channels with isolated
input, independent inventory and correlated persistent detach. Constrained
fixture policy is not native-vault consent, installation or platform acceptance;
additional actual SSH cases pass for issued creation/end, stale-generation
takeover and key/host/session revocation without persistent-shell termination.
The temporary case runs for 126.29 seconds with real heartbeat and transport-loss
grace deadlines; it is not simulated-clock or physical mobile suspension evidence.
The fixed lease-backed setup policy adapter and Windows session source correction
are integrated, but cross-platform/installed/native-vault and exact-head independent
consumer review remain required.
[HOST contract primitives](host-protocol.md) have automated codec, canonical
signature, default-deny owner/session admission, revocation/replay, privacy/
pagination and budget evidence. This is not a native host endpoint, installation,
owner-enrollment ceremony or actual pinned-channel proof.
Protected local enrollment/revocation/rotation and opaque native-vault key APIs
now have deterministic fixture evidence; real pinned SSH streams exercise the
signed channel exporter and exact-stream owner proof, not an installed endpoint
or native-vault qualification.
No live credentials/services were used or installed by this slice.

The stage-3 unexposed dispatcher/paired transport adds automated owned-duplex
framing, deadline/cancellation/correlation, real owner-proof fixture, protected
revocation and pending logical-revision/generation tests. No native endpoint
acceptance is added: the actual inner SSH session/channel exporter is absent,
so same-channel proof integration must fail closed. Real sessiond/control and
owned scoped-policy adapters now compile, with five explicitly invoked Unix
owned-daemon duplex fixtures for ensure/create/retry, nonattaching inventory,
denied creation and exact-generation end reconciliation. The protected native
enrollment composition is off by default; no real user vault is changed by
these tests. Adopted terminal routing/detach and fair output/control scheduling
remain prerequisites, not fixture claims. Native capabilities advertise
inventory only and enforce those flags on both peers and the native backend.
Additional automated fixtures cover independent idle/exchange deadlines,
correlated resource/policy saturation, reply-capacity retention and post-commit
native policy contention. Real native effects require a cfg(test)-only backend
advertisement; there is no production bypass or new manual acceptance.

The unexposed paired terminal module adds automated portable adoption,
correlation, strict-generation/refusal, frame/deadline, byte-budget and FIFO-turn
fixtures. All nine owned native control/terminal fixtures passed at `1a66a935` and run
explicitly in Unix CI. The nonblocking candidate preserves old-writer progress
while recovery is pending; its original assertion and deadlines remain.
Do not count this local fixture evidence as DT/CP/mobile acceptance. Actual consuming
owner-channel integration and backend hotpath/history qualification remain
required; no production listener or readiness state is added.
The current main/enrollment/opaque-authority union is source-only until its own
native-nine/clippy rerun and cross-family antagonist checks complete.

Paired control fixtures also retain original issued namespaces across
reconnects, reject account/endpoint/host changes and wrongly echoed scopes, and
preserve privacy-filtered Unknown inventory. Native attachment consumers retain
the original opaque authority and freshly authorize exact detach receipts.
These do not replace any end-to-end/native gate below.

Stage 2 adds **automated local Unix** evidence: real detached owned daemons and
repository fixture children prove concurrent ensure, crash/lost-reply
reconciliation, recipe/operation conflict, denied/revoked generations,
post-commit cancellation, exact end, adoption-gated takeover/stale lease fencing,
and daemon-owned expiry without bridge uptime. Expiry tests model elapsed grace
in fixture-only private state; they are not a physical 60-second mobile timing
qualification. Unit supervisor fixtures cover restart, monotonic expiry under
storage contention, foreign generations and revision rollback.

Antagonist regressions also cover active-lease/missing-journal reconciliation
without helper execution, preserved Running phase after transient observation,
128-operation issuance rotation without archive growth, minimum own-record
64-logical reclamation without cross-owner/revoked-fence sweeping, and exact
retired-scope rejection. Positive native absence proof gates pending abandonment;
lock contention, malformed evidence, delayed helpers and interrupted artifact
retirement remain fenced. Generation churn reuses a fixed slot and removes old
artifacts. Real two-generation fixtures cover healthy-plus-Unknown inventory,
relay/heartbeat progress while the global journal is locked, concurrent other
generation revocation, stopped-detach publication-only receipts, initial
temporary cancellation and revoked-live local end/reconsent. Missing/unsupported
journals never reset issuance. These are local fixture evidence, not endpoint
readiness or complete disk-fault/native lifecycle qualification.
Additional regressions cover actual-current post-rotation publication admission,
stalled private snapshot readers without a pinned mutation lock, retained-directory
CAS across path replacement, closed pending clients and ordered adoption of more
than 64 small output chunks. The native fixture waits for its real child's READY
output before obtaining the asserted recovery snapshot; no assertion, timeout or
native acceptance requirement is weakened.
The instance-scoped client-worker regression
`concurrent_frontend_adoption_keeps_resize_and_input_after_wire_adoption`
pauses after the worker samples blocked adoption, then acknowledges the frontend
snapshot and queues a nondefault resize followed by input. It requires exact wire
order: adoption, resize, input. This automates the command-ordering race; it does
not replace native attachment or terminal visual acceptance.
The integrated-main regressions
`host_reservation_requires_its_exact_native_launch_journal` and
`second_client_replaces_first_client_and_first_receives_stolen_notice` cover
missing/foreign native launch journals and committed-only attachment events.
Unix socket/generation unit fixtures use fresh private in-checkout roots;
native integration runs select a fresh owned root with
`FESTERM_SESSIOND_TEST_RUNTIME_ROOT`, never production runtime state.
The journal regression has a retained RED proof with unowned adoption restored.
macOS automated evidence does not substitute for Linux/Windows native gates.
Required macOS outcomes are not inferred from another baseline: acquisition
job `130200669147` retained **13 passed/1 failed** (159.46s), and private-source
job `130200686811` retained **13 passed/1 failed** (165.33s), both at the original
active-writer Busy assertion before takeover. The latter directly logged
unwind-generation-lease WouldBlock(35); its preceding native error was discarded,
and the former has no equivalent inner-stage diagnostic. Subsequent content-free
native-connect/cleanup stages and deterministic exact-lock/receipt fixtures
do not retrospectively identify either missing primary error or the lock holder.
The later binding `2f8624e1` macOS job also retained **13 passed/1 failed**
(162.90s) at line633, with unwind WouldBlock(35) and cleanup Stale; its missing
primary native error and actual generation-lock holder remain unknown.
The bounded connected-persistent correction retains that original test body.
Its exact owned macOS case, required legacy 14-case CI, cross-platform results
and installed/native acceptance remain separately attributed. The unchanged
original case passed **1/0/0 in 11.15s** with its matching frozen owned helper
pair; its trace records connected-persistent refusal before reservation, not
native-connect/unwind on that occupied path. Nine deterministic module guards
passed **9/0/0 in 1.63s**. These do not replace fresh required CI. B7's
17-case positive selection (172.82s) tests Busy after pending takeover and is
not the original active-only refusal path; ordinary 151/0/17 is another run.
Windows CI at `8ebbaf29` retained two real failures: primary run `42788442336`
job `129735461598` rejected an unused checkpoint staging pathname under strict
Clippy; native run `42788442164` job `129735457213` ran two bridge tests, with
`native_bridge_preserves_binary_protocol_and_takeover_is_adoption_gated` failing
at the adoption write with Win32 232/BrokenPipe after approximately 27 seconds.
The stale-generation/missing-takeover test passed. Windows checkpoint publication
and abort cleanup remain exact-handle based; only Unix retains the staging name.
The bridge fixture now batches 96 pending lines, checks every old-writer echo
before adoption and every delta after it, without increasing the 15-second
production adoption deadline. Exact `9d521174` Windows x64 native run
`42793362245`, job `129752153482`, subsequently passed both bridge tests:
2 passed/0 failed/0 ignored in 4.88 s, with 784 ms pending backlog. The old
checkpoint dead-field error no longer blocked strict Clippy. This is bridge
evidence, not a green primary suite or installed-service/native acceptance.
The original `8ebbaf29` failures remain retained; no ARM diagnostic substitutes
for this x64 result.
The native assertions now validate strictly increasing positions and one
occurrence of each of the 96 child-output markers followed by the final marker,
separately in the pre-adoption old-writer buffer and post-snapshot delta.
Four deterministic matcher fixtures cover ordered output mixed with terminal
bytes and rejection of reordered, duplicate/replayed and missing markers.
This only checks duplicates within each observed buffer, not later unread output.
The new persistent-host ordinary local unticketed attach fixture is Unix-only;
Unix lease tests separately prove persistent admission and temporary refusal.
These are automated corrections, not new completed manual or usability gates.
The `9d521174` primaries exposed separate fixture races: Linux host-control
initial attachment unwrapped legitimate nonblocking Busy (25 passed/1 failed);
macOS SSH corruption could start before original adoption was committed and
receive status 1 before delivering invalid bytes (4 passed/1 failed).
A controlled held-generation lease test proves Busy preserves exact lease bytes
and issued operations before retrying the same attachment; a deferred-adoption
SSH control reproduces pre-payload refusal with zero corrupt deliveries.
The corrected corruption fixture first proves original writer activation by
child-output round trip, retaining every invalid-snapshot/no-adoption and live
writer assertion. Full local macOS sessiond all-target qualification subsequently
passed 245 tests with 7 existing ignored, including all 26 host-control and
6 real SSH cases. Original CI failures are preserved; fresh exact-head primary
CI remains required. Separately assigned Windows legacy fixture failures are
not corrected or qualified by this session-only change.
Fresh Windows primary job `129938153330` at `181eb572` then retained 62 daemon
binary passes and two private-registry fixture failures at ancestor validation.
Those two fixtures now select their root through the existing private-storage
policy-checked helper, with handle-safe fixture lifetime; production checkout
refusal/DACL checks and all publication-lock/rebase assertions remain unchanged.
Local macOS registry/storage selectors passed 6/3 respectively. This is a fixture
correction, not Windows acceptance; fresh exact-head Windows CI remains required.
Linux primary job `129964171286` at `dbe998d0` later retained 25 host-control
passes and a foreign-retirement denial mismatch; the actual returned error was
not printed. A held-journal control independently reproduced Busy before the
owner check. Retirement now permits only a deny-only bounded protected checkpoint
read on that contention path; matching owners still get Busy and all effects
retain full locked authorization/positive native-absence proof. Controlled
journal/start Busy, registry Unknown, corrupt-checkpoint Storage and foreign
Denied preserve exact PID/generation/issued evidence. Six selected macOS
retirement/ensure/capacity cases pass; this is not fresh Linux/native acceptance.

HOST-01–03 retain deferred end-to-end/native gates: independently reviewed
enrollment/vault/channel/admission integration, authoritative journal/reboot
reconciliation, Windows ConPTY/job/breakaway and Linux service startup, update/
uninstall independence, simultaneous routed sessions, fair output/control scheduling
and physical mobile disconnect/reconnect. Later slices must extend DT-07/DT-08,
CP-11 and MOB-03/MOB-06 with actual platform evidence before claiming acceptance.
Host-controlled Windows startup refuses denied breakaway instead of claiming
persistence inside the bridge's job; both denial and successful independent
whole-ConPTY-tree cleanup require native evidence.
Legacy DT/CP evidence is unchanged and does not qualify the new protocol.
Exact frozen core `9b1d2a68` failed its explicit fourteen-route primary checks:
Linux job `129987309001` passed 13/failed 1; macOS job `129987309476` passed
12/failed 2. Original hashed logs remain retained. The takeover refusal was
OutcomeUncertain, with a secondary cleanup Storage diagnostic; macOS also
returned actual precommit Busy where its fixture assumed durable stop intent.
Controlled lease/commit/pending-adoption barriers correct the fixture state
assumptions without accepting arbitrary refusals or changing production policy.
At immutable `1947c416`, the corrected macOS source passes all fourteen actual
routes, zero failed or
ignored, in 166.28 seconds from one aggregate execution; portable controls pass
16 with nine unchanged native ignores. Two focused native passes are a subset.
The retirement CI error remains separately unknown, not labeled by these logs.
The normal core/session/Windows-fixture fan-in initially exposed a separate
local socket-path boundary: its first aggregate passed two/failed twelve in
27.36 seconds. A real maximum-PID/HOST-generation socket bind is retained RED
against the old root and GREEN after shortening only the exclusively created,
policy-checked Unix fixture child. Production path policy and Windows selection
are unchanged; helper construction, measurement and artifact-lifecycle limits
are recorded in [Native helper provenance](milestone-progress.md#native-helper-provenance-core-session-correction).
First-run Linux `920715a5`, run `42869778017`, job `130017607117`, separately
passed 13/failed one native route in 165.00 seconds. Its committed-creation
Ensure replay assertion did not print its actual response: it remains unknown.
A controlled held-generation lease independently reproduces typed Busy at that
assertion. The corrected fixture requires unchanged full journal/lease, then
same-operation/same-generation/original-Created success within the original
deadline; other replies fail with their actual typed values. This neither
identifies that CI error nor qualifies a new Linux run.
At source `61f67fc5`, the bounded core/session/Windows-fixture union passed one
complete macOS native aggregate: 14 passed/zero failed/zero ignored in 178.74
seconds, using the earlier default-feature helper under the
[build, runner-measurement and mutable-artifact qualifications](milestone-progress.md#native-helper-provenance-core-session-correction),
not a helper freshly rebuilt at that source or new evidence from this
documentation correction.
Selected macOS groups additionally pass six session cases, four storage cases,
31 Windows-derived/new setup cases, 12 standalone-cloud cases and 16 portable
bridge cases with nine existing native ignores; the focused replay pass and
maximum-socket pass are subsets, not extra native/storage cases. Both affected
strict feature configurations pass. Exact source/commands/names and retained
first-failure/RED evidence are in `target/adr84-core-fanin-evidence/`.
Corrected owned Unix route evidence does not establish Windows, native-manager,
installed service, cloud/vault or whole-ADR acceptance.
HOST-04–06 setup/update/migration retain partial foundations described below;
there is no new completed manual or usability scenario.
Migration qualification must preserve protected state/account binding, retain
manual deferral and prove that setup/sharing consent cannot stop/restart a live
legacy session. Such a stop requires separate default-No confirmation of the
exact live generation, revalidated before the effect; stale confirmation must
not stop a replacement. No such local confirmation UI or native evidence is
claimed by the stage-1 protocol refusal fixture.

### Original local view take-back after mobile takeover

The Windows fresh-runtime prerequisite also requires ordinary GUI helper
staging to create a protected current-user-only runtime before helper copying.
Verify the actual runtime, starter/daemon locks, registry and capability files
are private. Existing unsafe roots must refuse unchanged; do not repair their
ACLs to make the case pass. The retained signed .33 GUI failure supplies the
old native storage fault, not proof of a .33-to-.38 regression. Qualification
of the corrected native GUI path and its detached-helper Job lifetime remains
separate from source-only Windows fixtures.

For HOST-03, retain a supported Desktop local persistent profile and its exact
runtime, daemon birth/generation, shell PID, endpoint and public sentinel. Let
mobile explicitly take over that running shell. Returning focus to Desktop
must leave mobile attached. In the original displaced Local view, Reconnect
must open **Take back session?** with Cancel focused. Cancel/Escape must leave
mobile usable without IPC or a new tab/session. A fresh explicit Confirm must
restore the same original Local view through local IPC, adopting the validated
snapshot before displacing mobile and enabling input. Verify retained history,
public PID/sentinel and fresh echo, no New/Ensure/replacement daemon, and a
second mobile → Desktop reviewed take-back roundtrip. Ordinary reconnect to an
occupied generation remains refused. Close/replace/move the original view or
change its generation/profile while review is open: confirmation must refuse
without affecting the current holder. No old input may replay or foreground
activation steal the session. Include takeover while Desktop has queued input
or Resize and the old daemon peer sends STOLEN then closes: the original view
must expose the reviewed take-back route. An ordinary closed peer without a
valid STOLEN must retain its transport failure and grant no takeover authority.
The failure-only drain has conservative byte/time/event limits: notices beyond
those limits retain the original failure rather than skipping queued output.
Native signed Windows/macOS/Linux and current
mobile roundtrip qualification remain pending; protocol/rendered fixtures do
not supply native GUI acceptance. Provider-authorized remote HOST view
reconnect is a separate route and is not implemented by this local-view fix.

### Retained profile publication after a host upgrade

For HOST-03 / HOST-06, open a saved profile on its original persistent shell,
turn export Off, upgrade the same host, and turn that profile On again. Verify
remote attachment reaches the same PID/generation and shell marker. An explicit
On must use current same-host authority while retaining the original binding;
changed identity, unavailable authority, revocation and cancellation must refuse.
Initial Bind/Switch still require their captured epochs. A local test-owned
helper regression is separate from installed signed-upgrade/client acceptance;
a successful local fixture does not qualify the latter. Export refusals add only
the finite error enum to diagnostics, without source paths or credentials.

## ADR 0084 host setup qualification

`HOSTAUTH-01` also gates composition: future desktop/mobile callers must never
select file credentials. A future headless CLI must verify protected origin and
explicit local opt-in. The host Store enforces journal origin; the lower-level
bridge/client marker is only a namespace, not a headless-origin capability.
No current GUI/default path selects file storage or falls back after vault failure.
The automated
`protected_owner_runtime_trait_retains_lease_and_reloads_revocation` fixture
now covers the production runtime trait adapter's actual enrollment lease,
Busy refusal and fresh revocation policy through explicitly selected headless
file storage. This is not native-vault, endpoint, signed-service or first-connect
qualification; those HOSTAUTH-01/HOSTSETUP-01 prerequisites remain open.
Runnable-host artifact prerequisites now have same-bundle helper-publication
and signed-provenance restart fixtures. They reject changed sessiond bytes,
partial helper publisher qualification and receipt-only restart authority.
They do not supply a real signed release, start a service, prove persistence,
or qualify Windows publisher/stop policy.
Two scoped-host-token HTTP fixtures cover the official host-only scope and
exact resource/account/incarnation checks, including absence and cancellation.
They do not exercise live credentials/cloud operations or remote owner approval.
Shared setup/owner-approval/run source and the actual CLI now compile. Focused
fixtures cover an existing protected key/scoped relay token, revoke/cancel/
replacement/missing-key refusal, original setup-epoch fencing, independent run
exclusion, durable stopped/history semantics and explicit foreground approval.
The three changed packages pass 132 tests (one existing ignored native case)
with strict affected-package Clippy. None of these fixtures contacts production,
opens a native credential store or qualifies positive signed service startup.
Linux ordinary-user real-release setup/run/disable/daemon-survival remains
`HOSTSETUP-01`; native client pin/key approval and its protected local index remain
`HOSTAUTH-01`. Windows now has the explicit owner-approved publisher/revocation
policy and protected revocation-driven stop implementation below; real native
PKI/COM/runtime/daemon qualification remains required.
The shared disable/removal fixtures cover revoke-before-stop, exact
foreground runtime-lease exclusion, refusal of foreign observations/uncertainty
and cancelled/history-only uninstall without native/cloud calls. They do not
qualify real manager termination, signed update or generation-atomic deletion;
`HOSTSETUP-01` still requires real ordinary-user host stop and independent
persistent-daemon survival with the combined signed runnable head.
Windows stop-observation fixtures additionally exercise transient native-query
and lifecycle/service-lease contention, one shared deadline, changed scope and
non-contention refusal without manager mutation; existing fenced receipt
reconciliation may still persist exact native snapshots. For `HOST-04`, ordinary Disable
with a live persistent shell must still reach confirmed Disabled after exact
runtime-lease release and Task quiescence, then separately Enable and reconnect
the same generation with fresh executed I/O. A Busy notice or absent worker
alone is not confirmed Disable or evidence identifying the contended lock.
For macOS `HOST-04`, include an exact owned Manual registration that is not
running while its launchd resource/jetsam coalitions remain active. The service's
own state/PID/exit and exact path/program/argv must decide process observation;
nested coalition fields must not prevent a stopped observation or manufacture
Running. Confirm normal Disable reaches durable Disabled through the existing
runtime/native fences, capturing its first result before Refresh. Parser
regressions cover nested states/PIDs, duplicate direct fields, malformed nesting
and foreign/nested-only identity. Fixtures derive host-native absolute paths
from the temporary directory and verify a successful baseline before negative
cases, so Windows path validation cannot mask parser rejection coverage. The
original Windows Unix-path fixture refusal is retained; corrected Windows runtime
coverage remains required. The matching GUI/retained-component lifecycle remains
a separate native qualification.
The Desktop Reconcile/Enable/Update/Uninstall async boundary retains its existing
five-minute deadline. Deadline expiry requests cancellation and reports a distinct
**timed out** failure, rather than claiming the operator cancelled. Refresh local
status and review Recovery before another change: native/cloud effects may have
completed or may still be draining, and no automatic replay occurs. Successful
revocation retains the timeout cause; a failed revocation/scope check keeps its
own primary failure. Unreadable final scope stays unknown. Deterministic tests
inject a private deadline; no five-minute wait or OS/provider action is needed.
For native `HOSTSETUP-01`, retain the first actual deadline observation separately
from user cancellation or a backend refusal. A long authentication wait alone
does not prove which boundary expired; this diagnostic change does not identify
or fix the cause of any prior native failure.

**Primary desktop Setup source/mock increment (`HOSTSETUP-01`, not acceptance):**
Settings → Remote access → explicit Enable now acquires only the current build's
official native-target schema-2 bundle on the bounded background worker. Version,
target and acquisition status are visible; primary Setup needs no local file
paths. Advanced signed files require a separate explicit selection and are never
automatic network/sign-in/vault recovery. Authenticated owned bytes go directly
to existing native publisher/staging/controller admission, never an installer
script or reopened downloaded archive. A 404 must display NotPublished and leave
installation untouched; no older/latest/schema-1 retry. Cancel during synchronous
verification must discard late bytes and retain worker admission until exit,
not claim CPU preemption. Edited/stale account/settings/epoch/policy confirmation
requires explicit new review. Bundle status must not displace a foreground
sign-in code; no automatic sign-in or browser is introduced.

On a fresh desktop Enable draft, verify the editable host name defaults to the
machine's OS hostname rather than a fixed label (within the 80-byte metadata
limit). Check Windows, macOS and Linux; reopening configured hosts must retain
their saved name, and explicit draft edits must survive status refreshes.

Automated coverage includes the original 17 desktop model/native-adapter/render
guards plus nine automatic-Setup cases, all six explicit protected desktop CAS/
owner guards, controlled six-target signed acquisition and affected controller/
native-origin fixtures. The positive adapter fixture uses controlled owned
marker bytes and refuses at fake native publication; only the separate shared
artifact fixtures authenticate synthetic signatures. Neither is real published
asset, native signing/installation, credential-store, cloud or GUI evidence.
Before acceptance, use genuinely published current-version assets with the
native publisher, ordinary-user vault/manager and foreground account; verify
real startup/readiness, revoke/drain with independent daemon survival, manual
cleanup uncertainty/retry and native usability. Missing genuine host assets block
this exercise rather than authorizing old assets. Actual local sharing stays
unsupported pending independently qualified authenticated bind/release; profile
Save/import and ordinary session creation must still do no acquisition or grant.
No real network/native/vault/provider/GUI, VM, permissions, signing or release
operation was performed for this source increment. Existing native/platform/
first-verifier and cross-version gates remain open.

The unpublished-native-receipt correction now passes real Services/controller
removal after cloud publication (including cancellation) and acknowledged
uncertainty adoption, without a successful direct lifecycle-stop shortcut.
Absence is scoped only to this installation's never-published native registration
under the Services lease and fresh phase/epoch/full-snapshot/directory fences;
status remains no-observation. Typed fake-manager regressions assert zero manager
calls, preserve a foreign running definition and refuse corrupt/foreign receipts,
non-file evidence, missing locks and stale/contended ownership. Actual Services
absence still cannot bypass an active runtime lease or missing runtime lock with
existing run history. Present cloud generations retain CleanupPending; only
authenticated absence may complete Removed. No real manager, native vault or
cloud operation was performed, so HOSTSETUP-01 remains open.
The core9b Windows primary failure (run `42861153896`, job `129987309097`)
exposed native account discovery inside these otherwise pure fixtures, not a
private-root creation error. Explicit per-adapter test accounts and typed fake
Windows context now isolate them; any manager request panics. Real Services,
private state identity, epoch/runtime-lock and foreign-receipt checks remain.
At immutable `34db0136`, macOS-only results are 110 library passes with one
existing ignore,
12 standalone-cloud passes and two strict feature checks; all 26 original
failing names pass locally. See milestone progress for raw-log SHA and commands.
This is not fresh Windows execution; Windows primary CI and native ordinary-user
token/task/daemon-preservation acceptance remain required.
The coupled CI build correction has fresh pinned Rust/Cargo 1.99.1 and Clippy
0.1.99 host/no-host checks, portable snapshot tests and strict
`aarch64-apple-ios` bridge compilation. The host JSON helper is absent without
host-routing; shared snapshot codecs remain compiled/tested. This is iOS
device-target compilation, not a simulator run, GUI launch or mobile acceptance.
The normally integrated Task Scheduler API regressions are Windows x64
cross-compiled only, with zero Windows test executions; the registry fixture
correction has fresh macOS tests, not fresh Windows execution. Required primary
and iOS CI results remain independent gates.
The subsequent `b5e3bead` Windows strict-build correction only aligns the
definition-verification parameter and Unix relay-test override cfgs. Fresh
macOS Services/control regressions and affected-package strict builds pass.
Broader Windows MSVC all-target check and strict attempts for host-setup and
bridge both exit 101 in `ring` because Windows SDK `assert.h` is unavailable;
they do not qualify those packages on Windows. Actual Windows CI remains
required; see the opening milestone-progress section for commands and logs.
Before the subsequent review corrections, the compiled checkpoint passed 9 runtime
controller cases plus the production
foreground identity-initialization regression; affected host/setup packages
passed 106 tests with one existing native ignore, compatibility CLI passed 10 and
strict affected-package Clippy passed. The real initializer is invoked from an
absent key through production `CloudHostAdapter::foreground`, not preseeded by a
fixture. Identity loss under an existing cloud record refuses regeneration.
Linux UserSignIn has source-level bounded current-logon admission and per-run
supervision under the owner's explicit graphical/interactive TTY/SSH and
retain-until-last-eligible-logout approval. HOSTSETUP-01 must verify that only typed login-proof
exit 75 triggers `RestartForceExitStatus=75` under `Restart=no`, while exits
0/1, disabled/stopping/cleanup, missing/revoked/changed owner consent and
bundle/cloud failures do not loop. Portable disposition/unit-text and protected
lifecycle fixtures cover those refusals, not genuine manager execution.
Portable final-account-confirmation cancellation and held-real-Store-lease
fixtures now cover the two narrow login-recovery races. The post-loss snapshot
read waits at most 250 ms for WouldBlock only; success still requires fresh
bundle and owner proof. Persistent contention, malformed state, revocation and
changed consent refuse retry. These tests are not OS timing/load or native
credential/manager acceptance.
Repeated no-login probe load under an already lingering manager remains a native
evidence boundary; do not enable linger or change OS policy to qualify it.
An already lingering user manager is
not proof; Manual setup/run remains unchanged. HOSTSETUP-01 still requires a
separately granted ordinary-user real-manager/logind window: actual eligible
graphical/PAM TTY/SSH sessions, lock/idle, multiple logins, last logout, missing/
restarted bus and logind, and existing linger without configuration changes.
Observe actual relay retirement and continued persistent child I/O with identical
daemon PID/generation, helpers, grants and cgroup membership. A user-manager or
session cgroup terminated by OS logout policy may kill those daemons; no synthetic
manager/parser/watcher test proves otherwise or authorizes policy repair.
The source-only ignored Linux test
`controller::linux_login::tests::linux_login_native_read_only_logind_proof`
prepares a bounded, real production logind query under the
[fixed read-only operator contract](native-host-services.md#read-only-linux-logind-smoke-opt-in-native-execution-pending).
Explicit opt-in, expected ordinary real/effective UID and a predeclared eligible/
ineligible expectation are required; missing inputs and query errors fail.
Only production `Ok(false)` is a negative observation; a disappeared login1
user object is unknown/failure, never successful absence. Platform/exact-one
registration guards prevent cfg-excluded zero-test passes. Source preparation,
portable fixtures and Linux CI compilation do not establish native execution.
In a separately granted VM window, open/close only owned interactive SSH PTY
sessions; other eligible baseline/observer sessions block the negative case.
Never log out unrelated sessions, enable linger or alter OS policy. Real manager,
transport retirement, repeated-probe load and daemon/cgroup/logout survival
remain independent pending acceptance even after this read-only smoke passes.
The exact-core Linux follow-up attempted the real
`x86_64-unknown-linux-gnu` library check after installing only its missing
official standard-library target in the existing user-owned stable toolchain.
It remains blocked in `aws-lc-sys 0.47.0`: `x86_64-linux-gnu-gcc` is absent
(os error 2; Cargo 101/build-script 1). Portable checks are not successful
Linux-target compilation; no cfg/C-toolchain workaround or native proof is
inferred. See the opening milestone entry for pinned compiler paths/raw logs.
The review-correction union passes 114 host/setup tests with one existing native
ignore: 101 setup-library, 5 headless unit and 8 CLI integration cases. The new
production-supervision regression holds the actual Store installation lease
across four pending serving ticks, retains Listening, then releases/revokes and
observes ConsentChanged rather than InstallationBusy. Fresh per-action admission
still refuses unobservable authority; this is not cached permission.
Six actual shared controller-core tests exercise setup and owner approval through
typed fake network/credentials/native registration with real private lifecycle,
identity and enrollment: ordering, zero-shell/access-off initialization, phase/
fingerprint/creation/issuer/account fences, late revocation, failed-install reuse
and cancelled/missing consent. They are deterministic boundary tests, not real
native registration or vault evidence. Independent default-No temporary approval
is covered separately and does not grant creation. Client foreground context/
independent-pin review, protected local receipt/index and session-choice UI remain
separate HOSTAUTH-01 work; host-local approval does not complete them.
The same fixed-source qualification passes compatibility CLI10, strict affected
all-target Clippy and the setup library's standalone `native-services` check.
Packaging metadata and Python66 (59 passed / 7 skipped), fmt, trace311 and diff
checks pass. These do not replace the real native prerequisites above.

The portable selected-host client executor now has source regressions for
bounded authorized inventory, refusal/unknown preservation, exact request/
account/generation/cancellation fencing and actual frontend recovery adoption.
Its signed-SSH inventory fixture and updated ignored owned-native two-daemon
fixture are not native-vault or GUI acceptance. Run and record their exact
client-head results separately from earlier backend qualification.
The reachable desktop `Review and connect…` action now performs separate
foreground full-binding/pin review, private client receipt preparation/loading,
explicit selected HOST resolution and authorized inventory selection. Host-local
setup consent is not a remote-client receipt; imported metadata and bearer
connectivity cannot synthesize one. Preparing a native key does not approve it
on the host. Native desktop/mobile presentation and app-lock cancellation still
need qualification. During active temporary attachment verify daemon heartbeat;
unexpected closure must enter daemon-owned transport-loss grace. Physical-device
60-second/suspension and native DT/CP/MOB checks remain deferred.

At the earlier fixed client `3620f6de` checkpoint, the shared `HostSession`
adapter had passing actual framed
recovery/adoption/activation/input/output/correlated-detach and active app-lock
transport-close tests, plus starting-state cancellation. Together with the
original eight executor tests and successful multi-page inventory regression,
the original selected-host subset passes twelve tests. Six additional protected
receipt regressions expand that run to eighteen; nine service-selector tests
and fourteen diagnostic desktop tests (eight selected-host, six offline metadata)
also pass. Six existing terminal transport and
two memory-vault tests pass; four explicit-native terminal tests remain ignored
in that targeted run. The typed desktop route installs its presentation before
adoption, rejects stale origin/request and unavailable account before work,
converts authoritative recovery sync and cancels account credential replacement.
The later foreground recipe flow supplies protected receipt/index production and
an authorized inventory chooser; mobile installation remains open.
That checkpoint's Rust 1.97.1 failed the desktop's existing Rust 1.98 PowerShell dependency
requirement; check, strict bin/test clippy and both new desktop rejection tests
pass with `--ignore-rust-version` diagnostically only. Native-vault,
development-wrapper GUI, VM and physical-mobile evidence remain unrun here.

The later exact client/core union (normal e49 then #693 `1debea97`, source
`a653bcdf`) uses explicit official cargo/rustc 1.98.0 and freshly compiled
same-toolchain sessiond/PTY helpers. It passes 132 bridge library cases with
fourteen explicit native ignores, then all fourteen owned native SSH/PTY cases
separately with zero ignores (163.92 seconds), including the collector/snapshot
acknowledgment plus actual frontend output/isolation union. Nine service tests
and fourteen headless desktop tests pass without MSRV bypass. Compiler selection,
commands and final gates are recorded in the current `milestone-progress.md`
entry. No manual/native-vault/GUI/VM/device gate changes to passed; the following
owned-window procedure remains unperformed.

The #695 fingerprint boundary has separate automated raw-key known-vector,
weak-key rejection, host-local compatibility/reexport and desktop feature-guard
coverage. The standalone desktop dependency graph must expose only host-setup's
default feature, not `owner-enrollment` or its local lifecycle dependencies,
for selected-host review. This is dependency/format evidence, not execution of
host-local approval or the native-vault procedure below.

For native `HOST-01`/`HOST-02`, use only an owned qualified host/lab and the
development wrapper, not installed or production services:

1. Render, edit, save and import recipes offline. Open/cancel **Review and
   connect…** and verify no vault read, discovery, sign-in or transport starts.
   Missing accounts must request separate foreground Profiles sign-in.
2. Copy only the exact host-local prerequisite's full `binding`; independently
   verify installation, host/account/principal and SSH `SHA256:` fingerprint.
   Wrong/imported public metadata, wrong pins and changed bindings must refuse
   without key replacement. Explicit preparation displays only the public key
   and separate owner `ED25519-SHA256:` fingerprint.
3. Perform separate host-local `approve-owner` with that public key and explicitly
   chosen independent permissions. Preparation alone must still be denied.
   Exercise native-vault lock/unavailability, unsupported storage, missing ready
   seed, pending preparation recovery, private index refusal and concurrent Busy.
   Never repair permissions or fall back to ordinary files/configuration.
4. Explicitly enter that selected host's locator and request authorized inventory.
   Confirm the exact account and pinned HOST endpoint; reject legacy ports,
   ambiguity, stale identity and changed host pins. Denial, revocation, timeout,
   Busy and unknown targets must not become empty inventory or creation authority.
   With no competing operation, confirm enabled saved profiles appear and private
   profiles remain excluded; the host must not contend with its own policy guard.
   A policy reduction before catalog publication must refuse the catalog.
5. Attach an allowed existing generation and verify the installed frontend receives
   recovery before activation/input. Respect exact-generation and logical resume
   restrictions; it must not substitute existing attachment for AlwaysCreate.
   Exercise account credential
   replacement, editor/recipe replacement and cancellation. Allow normal native
   vault prompts beyond 45 seconds: Prepare/Load have a 300-second foreground
   bound; Inventory has 330 seconds including its separate 30-second service
   resolution timeout. Verify expiry rejects late completion while admission
   stays charged until the native call returns. The subsequent HOST transport
   owner-key read also allows 300 seconds for native approval, independently of
   the 15-second relay connection bound and existing proof/control deadlines.
   Check normal approval, cancellation and late-key refusal at this phase too.
   Check expanded timeout Details
   wraps inside the modal at narrow widths. Each following control or terminal
   connection may separately prompt for its owner key within 300 seconds. After
   that read, one proof has at most 30 seconds of authority; relay and wire
   authentication retain their individual 15-second bounds. Cancel/account removal
   must prevent proof publication. Local deletion/replacement after extraction
   affects subsequent reads, while this one bounded snapshot may finish; host
   revocation must still reject the proof using fresh policy.
   Detach requires its correlated receipt; loss never replays input.
6. Separately approve the exact displayed launch arguments, working directory
   and lifetime. Verify visible create/ensure, creation and temporary permissions
   against fresh host policy. Create freezes a fresh logical ID; Ensure preserves
   the recipe logical ID and lets the host decide authorized resume/creation.
   With no creation permission, Ensure may resume an authorized existing
   generation but must refuse absence; explicit Create is unavailable.
   Busy, Unknown, denied, offline, timeout, malformed correlation and revocation
   must never be shown as absence or start a replacement action.
7. Interrupt a Create/Ensure reply and explicitly retry. Compare the displayed
   original logical ID, reserved attachment and issued operation/epoch; a fresh
   handshake epoch must not replace the original. Close/reopen review and
   verify the in-process registry retains the action. Changed recipe/credential,
   duplicate flight and sixteen-entry overflow refuse replacement. A confirmed
   reply that was cancelled or failed frontend admission remains retained.
   Successful presentation identifies the host-confirmed logical/generation
   and Created/Resumed/Recreated state. Verify real independent frontend output
   and no foreign-session bytes, input before adoption or replay after detach.
   Process restart is not durable reconciliation and must not be reported as
   recovery of this in-memory action.

   For desktop shared local profiles, use a separate user profile and owned
   computer-level host. Saving an enabled eligible local profile must register its
   host-stored recipe without starting its shell, creating a tunnel or selecting a
   per-profile GitHub account. Verify a stopped profile remains listed after host
   disable/re-enable and service restart; explicit remote Connect must start only
   the saved recipe. Disable and Save must hide/fence that profile without ending a
   running persistent shell, and a delayed Connect using the old revision must not
   publish or launch. Disabling computer-level access must withdraw the shared
   endpoint while retaining catalog registrations for re-enable. Existing
   per-profile tunnel state must be explicitly disabled and saved before enabling
   the new shared catalog; it is never adopted from portable configuration.

   On Windows, Job query failure must refuse before helper resolution or
   catalog/launch/lease/operation reservation. A caller Job that prevents direct
   breakaway, or a permissive inner Job with a restrictive caller ancestor,
   uses the bounded local WMI starter route. All initial Job membership takes
   this route; a verified successor never takes another hop. Verify exact parent/
   successor user, logon/session, elevation/integrity and executable context;
   one-hop recursion refusal and expiry; no environment/argument logging; and
   no retry or replacement on WMI/PID/timeout uncertainty. Existing Running and
   Unknown behavior must remain intact. The native CI test excludes the daemon
   from its exact caller-owned Job and performs real same-generation PTY I/O
   after terminating that Job. Its fixture Ready receipt uses complete private
   staging and atomic no-replace publication; path existence must never expose
   empty/torn JSON. Keep strict parsing, the bounded startup deadline and exact
   protected PID/generation checks. The original #819 empty-receipt failure is
   retained; this correction supplies no new native WMI or signed GUI proof.
   OS-owned Job membership or permissive flags alone
   supplies no durability proof. Separately qualify signed native GUI close,
   normal HOST Disable/Task stop and reconnect while preserving the same shell.
   Do not classify the earlier uncertain native operation as repaired or infer
   its cause from a later successful attempt.

The opt-in service-client OFF campaign additionally requires a separate shared
profile that is NotStarted in a complete authenticated inventory: no session and
no uncertain target for its exact logical identity. One actual `EnsureProfile`
RPC must return exact `Denied`, and the same catalog identity/revision must still
have neither a session nor uncertainty afterward. Require its distinct stopped
negative marker as well as the ordinary marker. Older optional fixtures without
this check do not satisfy the full OFF matrix. The generic OFF `Ensure` likewise
requires server `Denied` and post-inventory absence without uncertainty; client
button disabling or locally refused explicit Create is insufficient. Pure
fixture/marker regressions do not qualify native service execution.

These are pending native/manual checks, not results from the headless recipe
button, memory-vault/protected-file or framed-session fixtures.
The authenticated stopped-update slice adds deterministic transaction-core
coverage for signed old/new complete helpers, preserved identity/account/resource/
grants, stopped/runtime-lease admission, version/downgrade refusal, native reload
unknowns, same-target retry, epoch revocation, candidate/provenance tamper,
post-receipt interruption, missing mutex/corrupt journal and exact cleanup of
both reservations. Synthetic archives use a cfg(test)-only signer/qualifier and
typed fake native manager; no real service or credential store is touched.
The explicitly selected owned-daemon regression now launches **the authenticated
old stage's sessiond entry**, populated with the exact current-source helper
before test-key signing/publication. It uses this installation's `state/daemon`
namespace/control record and adopts a real frontend. The actual replacement
transaction must preserve PID/generation/endpoint, frontend attachment authority,
control-record bytes and the exact old cached helper path/bytes. Bounded PTY
input/echo round trips prove the same frontend remains usable; that cached
helper also executes its read-only capabilities command afterwards. The same
oracle rejects a deleted/replaced old cached helper and an explicitly ended
daemon, with restoration rechecked between controls. Earlier runs launched an
unrelated external helper/namespace and did **not** prove old-cache preservation.
Synthetic 0.15.0 metadata around a current binary, test signatures/qualifier and
a fake Linux manager are not genuine older-release compatibility, publisher
qualification or positive native manager switching.
The integrated no-registration correction does not bypass update recovery.
Missing active receipts with either interrupted reload state still reconcile
both journal-owned targets at the current revoked epoch; stale epochs refuse.
Cleanup cannot finalize Aborted without a retained active receipt, even after
retiring both definitions. Corrupt or foreign crash journals refuse stop/cleanup
before manager effects and remain byte-identical. These are deterministic
transaction/typed-manager fixtures, not additional native-manager acceptance.
The additional settled-history regression first reproduced false absence after
a committed update's receipt was lost; stop and cleanup now refuse that uncertain
ownership without effects or changed journal/definition/lifecycle.
HOSTSETUP-01 remains partial/native; Windows policy and Linux current-logon
eligibility decisions are specified in native-host-services, not accepted or
bypassed. Client first-connect/mobile/GPU/live cloud evidence is unchanged.
Final source qualification: 124 host/setup tests passed with 2 explicit ignores;
the actual owned-daemon case was separately selected and passed (0 ignored).
Compatibility CLI10, strict affected all-target Clippy, standalone native-services
check, Python59/7skipped, packaging/fmt/trace311/diff and optional POSIX syntax pass.
The broad optional/GUI suite and PowerShell runner execution were not performed.

The explicit-creation increment adds automated typed refusal/lost-reply/
fresh-epoch, incompatible-result, resume-only Ensure, cancellation/duplicate-flight,
failed frontend admission and app-registry/consent tests. Its opt-in owned native
fixture uses the actual bounded worker and production control/adoption functions
over signed SSH with two real PTYs, same-operation retry/same-generation resume,
stored frontend snapshot/output ingestion, positive expected-text and negative
foreign-text checks, and exact-target correlated persistent detach. Both earlier
collector/frontend fixtures remain. Exact counts and source/compiler boundaries
are recorded in `milestone-progress.md`; none performs the native-vault,
development-wrapper GUI, cloud, mobile/device or installed-manager procedure.

Migration must preserve protected state/account binding and permit manual
deferral. Setup/sharing consent cannot stop or restart a live legacy session;
that needs separate default-No confirmation for its exact generation. That
workflow and its generation-confirmation tests remain deferred until a migration
API exists; generic command-refusal tests are not migration-consent evidence.

| ID | Workflow and oracle | Evidence class | Prerequisite / tracking |
| --- | --- | --- | --- |
| HOSTSETUP-01 | Install a signed desktop/headless zero-shell host; foreground account sign-in/consent; enable, disable, cancel each stage, reconcile late completion and exact-owned offline cleanup; preserve host identity/grants and persistent daemons across helper exit/update/uninstall. Verify manual versus user sign-in versus separately qualified pre-login startup, locked/missing vault, non-system shell identity, origin collision refusal and no legacy-installer adoption. | Automated local journal/CLI/schema-2 host packaging, bounded pin acquisition/staging and native-control/executable-publication fixtures; actual signed native service/executable acceptance and desktop usability deferred | #681 stages 3–5/7: working host endpoint, verified principal channel, secure foreground sign-in, integration/qualification of the [same-user native component](native-host-services.md), trusted first-verifier delivery and native publisher/executable acceptance. Windows/macOS/Linux startup, interrupted registration/cleanup, unavailable-manager/vault behavior and daemon independence require real platform evidence; fixture success is not that evidence. |
| HOSTMIG-01 | Explicit owned account/key/source/claim/generation mapping and separate owner approval; authenticated current-daemon bind/switch/resume/defer/exact rollback without duplicate host/shell, frontend acquisition or restored revocation. Older helpers remain usable/deferred; any live stop needs separate exact-generation default-No confirmation. Pending cloud cleanup stays disabled until authenticated verified absence. | Deterministic protected reservation/owner/authentication and creation-owner key cleanup regressions; opt-in real current-daemon bind/switch/resume/revocation/release/rollback preserving original PID/generation/frontend/PTY, plus Prepared/Active ordinary-shell-exit key removal and authoritative-absence rollback/enable recovery with Busy/corrupt outcomes pending. Installed Windows/macOS/Linux, old-release, vault/cloud and GUI acceptance remain deferred | #681 / ADR 0084 §11 / ADR 0085: [executable binding/retained-root boundary](owned-installation-migration.md#authenticated-binding-and-retained-root-boundary); independently qualify installed/native transport and partial failures, real separately consented endpoint enable, vault and GUI paths. Controlled fixtures authorize no service/OS/account/vault change or cloud operation; shell-exit fixtures send an explicit fixture-only exit line, not a production stop, and do not claim complete migration acceptance. |

`HOST-03` additionally has the opt-in
`private_sharing_native_ordinary_local_bind_switch_resume_revoke_release_preserves_frontend`
fixture defines checks for an ordinary private daemon without legacy installation,
claim, consent or host-key files, using the existing in-memory NativeVault fixture
for an already-Provisioned Desktop host. Its assertions check original PID/generation,
Local frontend, PTY I/O, unchanged master settings and capability retention/exit
cleanup through explicit private Bind, Switch, original-operation lookup/resume,
revocation and exact release/rollback. Deterministic tests separately reject
stale revision/account, replaced state directory, foreign/headless/
locked/corrupt authority, missing narrow approval and metadata-only provenance.
The Desktop authority test additionally exercises the actual public boundary
refusing explicit `HeadlessProtectedFile` selection; this is not a portable
profile-import test.

The final retained execution at exact source
`1839157a713513b8711a1ce708fc3a6cec533c76` (tree
`5e663433c60a3fbfc75bd672350b71816cb4e065`, Rust/Cargo 1.99.1) ran this named
case: **1 pass / 0 fail / 0 ignored / 65 filtered**, 6.65 seconds. Owner-retained
`source-increment/final-native-private.log` has SHA-256
`dd15ef66ae4c9ce894384e410cb3ec393e18dc033858a39c297a8a33aaa47883`;
its sealed handoff has SHA-256
`c11f1594a759c7468e5be35baeab7de79f38a5cf98f31aefffbe597692c8e8f6`.
An earlier provisional execution of this same case also passed; these are two
executions of one case, not two distinct native cases or new installed-platform
acceptance. The followup inventory regression is deterministic structured
registry/held-lease evidence, not another native helper execution.

Run the named case with `cargo test --locked -p festerm-host-setup --features
owner-enrollment --lib private_session_sharing::tests::private_sharing_native_ordinary_local_bind_switch_resume_revoke_release_preserves_frontend
-- --exact --ignored --nocapture --test-threads=1`, explicitly setting
`FESTERM_PRIVATE_SHARING_HELPER` to a qualified current-source helper.
`FESTERM_PRIVATE_SHARING_EVIDENCE` optionally retains the exited fixture under an
existing absolute project-local evidence directory. The optional-validation
aggregator invokes all three private-sharing native cases (OwnerOnly,
ProviderOwner and retained-profile publication after policy advancement) only
with the explicit helper and Unix prerequisite.
No actual native vault/provider/OS registration is authorized by this fixture.
Installed platforms, actual vault lock/revocation, GUI target/cancellation races
and endpoint visibility remain native/manual gates, not inferred from lookup or
fixture success. Existing required macOS/Linux native contention failures remain
unresolved; this case is not their fix.

`HOSTMIG-01` additionally has an actual authenticated-binding Local frontend
fixture, distinct from the Local reservation-only case. It retains original
PID/generation, PTY and capability bytes through bind/switch/resume/revocation/
release/rollback under the current namespace. This narrows the session-binding
prerequisite only; Desktop Local sharing/GUI acceptance remains separate.

The shared native service component requires signed-release qualification of
its pinned macOS Developer ID/team/runtime gate. Windows promotion now implements
the independently owner-approved subject/profile/Microsoft chain and requires
native digest, genuine trusted RFC3161 and online-enabled fail-closed revocation.
Windows registration/start require the compiled runtime watcher; stop reconciles
protected lifecycle revocation, exclusive run-lease release and exact task
quiescence, never Scheduler Stop. The x64 MSVC check/strict Clippy cover only
`festerm-windows-security --features host-service`, not the Windows host-setup
integration; the prior broader attempts failed on missing SDK `assert.h`.
See the [exact commands and source provenance](milestone-progress.md#windows-native-admission-without-destructive-stop).
Pure fixtures and facade cross-compilation are not native PKI/task/runtime/daemon
qualification. The portable supervision test covers serving shutdown and
run-lease release only, not independent daemon survival.

The read-only ignored Windows PKI fixture
`windows_publisher_native_opt_in_approved_signed_host_and_unsigned_rejection`
requires an independently authenticated current signed host pathname in
`FESTERM_ADR84_SIGNED_HOST_FIXTURE` and
`cargo test -p festerm-windows-security --features host-service windows_publisher_native_opt_in -- --ignored --nocapture`.
The repository-owned public-fixture route is included in
`scripts/run-optional-validation.ps1` only when
`FESTERM_RUN_ADR84_PUBLISHER_NATIVE=1` is explicitly selected (in addition to the
aggregate's normal opt-in); otherwise its result is skipped.
`-WindowsPublisherOnly` selects only the bounded fixed-v0.16.0 acquisition/PKI
route, never other optional suites. The existing CI's default-false
`windows_native_pki` dispatch runs it on hosted Windows only after exact-source
review/three gates and a separate one-run owner authorization. See
[the fixed inputs, evidence and operator contract](host-release-artifacts.md#opt-in-windows-public-pki-fixture).
Public ZIP/member hashes establish integrity, not independent publisher/updater
authentication; the existing compiled policy/native OS trust must pass.
The compiled policy accepts only four explicitly reviewed complete ordered
chains: AOC CA 03, AOC CA 04, EOC CA 03 or EOC CA 04 under the same pinned
PCA/root, with all subject, profile, timestamp and fresh-revocation checks retained.
Their DER pins were independently verified against Microsoft's public PKI
downloads; this adds no automatic CA discovery or generic OS-trusted-publisher
fallback. The additional AOC CA 04 still requires corrected-build native package
qualification and the normal stopped-update check; portable tests do not complete
those gates, and the first old-policy refusal remains preserved. See the
[exact approved chains](host-release-artifacts.md#windows-native-publisher-policy).
The legacy binary is never executed, and no new-host/whole-bundle acceptance is
implied. Historical exact-`3030` run `42881664804`/attempt 1 passed 25
preflight tests with no skips (including both real PowerShell 0/37 fixtures)
and acquired both pinned hashes, then its genuine signed-positive test
**started 1 / completed 0 / aborted 1** at an unaligned timestamp `ftTime`
read, native exit `3221226505`. The unsigned negative was not reached.
The [raw-field source correction and alignment regression](native-host-services.md)
at exact5d now have three independent source gates and historical x64-facade
cross-compilation, not executed Windows-fix or PKI evidence;
the old-pattern isolated Windows RED was not run locally. Both historical
attempt grants are consumed. Three fresh exact-source gates and a separate
new run grant precede further native qualification. The exact5d source-only
normal follow-up preserves both mandatory platform CI steps; its Windows-only
Rust delta is absent from the actual Mac artifact inputs, so the one14-route
result remains attributed to exact28c, not rerun or relabeled. Preserve any genuine
policy mismatch as failure; hosted evidence is not ordinary-user VM proof.
See the [combined-source boundary](milestone-progress.md#normally-integrating-the-six-gated-backend-source-pins).
It invokes native online-enabled verification only, never registration/start,
signing, Azure credentials or OS settings. It was **not run on macOS**.

PR #707's exact-d862 Windows required Clippy failure is a separate test-helper
cfg mismatch, not a native failure. The
[test-only correction](milestone-progress.md#matching-replacement-test-helpers-to-their-unix-only-consumers)
preserves production code and the existing native/helper provenance; its local
targeted checks do not replace new-head Windows required CI or PKI acceptance.

For a separately authorized ordinary-user Windows lab, record positive approved
release verification after leaf expiry with a valid timestamp, and refusal of
wrong subject/profile/chain/EKUs, altered bytes, missing/untrusted/non-RFC3161
timestamps and revoked/unknown/stale revocation. Independently qualify exact
InteractiveToken XML/owner+SYSTEM ACL recovery, watcher-driven running/transitioning
stop, active run-lease/foreign/timeout refusal and unchanged persistent daemon/
shell identity. No VM/OS execution grant or genuine native result is implied.

The November 10 Task Scheduler XML binding correction is cross-compilation
evidence only: `x86_64-pc-windows-msvc` library/test checking and strict Clippy
include three new output-parameter/error/UTF-16-and-UTF-8-bound regressions.
Those Windows tests were not executed on macOS. Actual COM XML normalization,
HRESULT/output ownership and native manager behavior still require Windows
execution; neither ARM compilation nor signed/native service acceptance is
inferred from the x64 check.

Cloud recovery fixtures also cover offline/cancel followed by explicit
ticket/account/current-epoch acknowledgement retaining the uncertain reservation,
later enable observing exact late creation, and rejection of stale/bound recovery.
Successful PUT receipts are pinned only after authoritative GET, including late
cancelled results. Live-service incarnation stability across repeated GETs still
requires qualification; these fixtures perform no real cloud or vault mutations.

**Bounded backend fan-in qualification:** Exacte157 full-feature host/setup
passes162 with four existing ignores; CI-only35 normally merged at28c leaves
all1055 Rust/native/build inputs identical. At28c, one actual local native
aggregate passes14/0/0 in172.56s using freshly compiled default helpers copied
into a new owned0700 directory with exclusive0500 executable files. Both
digests match after the run. These are file measurements, not per-child exec
audit/sealed retention, installed-manager or real-provider proof. See
[fresh build/source/lifecycle and complete command evidence](milestone-progress.md#fresh-helper-provenance-backend-normal-fan-in).
Existing ignored native fixtures and the cfg-excluded be8 Linux opt-in were not
executed. Windows native PKI remains unqualified after the actual3030 timestamp
crash; exact5d's source-only fix and mandatory16-vector unit have not been
executed on Windows. The [effective Mac input-equivalent follow-up](milestone-progress.md#exact-source-only-windows-timestamp-follow-up)
does not rerun or relabel the actual28c aggregate;
ordinary Windows services, genuine cross-version switching, OS logout/cgroup
survival, migration binding and full ADR acceptance remain deferred.

**HOSTSETUP-01 cleanup recovery:** `recover-cleanup` can now bind an
acknowledged uncertain exact resource through read-only observation, without
enable/creation consent. Unknown/absent observations retain uncertainty;
epoch-raced authoritative receipts remain pinned for retry. Native stop and
automatic generation-atomic cloud deletion remain independently gated. Retain protected
records/credentials; do not delete the installation directory or grant creation
consent just to uninstall. Live GET stability, `If-None-Match: *` atomicity,
authenticated exact-cluster 404/ownership, cluster routing/no-redirect and native
vault behavior still require live/native qualification.

**HOSTSETUP-01 public placement:** The 2026-11-14 Linux VM run reached native
GitHub authorization, then failed before submitting cloud creation. A read-only
probe confirmed the stored controlled identity and GitHub account, authenticated
placement denial (401/403), and a valid anonymous response from the same public
recommendations endpoint; the protected journal remained unchanged. The HOST
client now mirrors Microsoft's SDK with one anonymous retry of this placement
GET only. Regression fixtures cover both denial statuses, cancellation, response
failures and continued authenticated refusal for resource operations. Repeating
native setup and the cross-platform campaign on the corrected candidate remains
required; this diagnosis does not qualify hosting or GUI acceptance.

**HOSTSETUP-01 desktop-local Settings increment:** Automated headless rendering
and application-command fixtures cover inert drafts/default-private shells,
explicit review, edited-consent invalidation, bounded cross-window Busy,
cancel/late-result suppression and native-only/foreign/corrupt state refusal.
A deterministic completion-publication regression holds the real repaint
callback after a finished backend call: other windows remain refused while
backend work is active, then an immediate follow-up operation is admitted after
completion publication. The worker drops its operation context and global permit
before publishing the result. This proves that ordering race, not the cause of
the earlier native Start Busy message; native Refresh and process observation
remain separate evidence, and no failed native action is automatically retried.
Real protected lifecycle/policy/controller fixtures cover atomic
snapshot/settings/epoch consent, scoped native owner approval and no-shell setup.
The actual native-helper binary refuses a Desktop-origin installation through
headless `run`, and `run-desktop` refuses Headless origin, disabled consent and
any file-storage selector. Definition/argv matching uses typed fake managers,
not actual native service installation.

Native/manual acceptance remains open: on separately granted ordinary-user
signed-release hosts, use Settings → Remote access · this device; review signed
manifest/signature/archive prerequisites, numeric account and device sign-in,
separate public owner-key/fingerprint/creation consent, manual versus qualified
user-sign-in startup, exact process observations versus actual endpoint
readiness, locked/missing vault, cancellation at every native/cloud boundary,
late epoch changes and cross-window Busy. Disable must fence/drain without
ending persistent shells. Uninstall must keep present/unknown cloud resources
CleanupPending, show only fresh typed receipt-bound manual guidance, and commit
Removed only after an authenticated verified-absence retry. No browser/DELETE
or headless-file fallback is permitted. Profile Save/import/new session must
not invoke this HOST workflow.

Existing-shell sharing currently has a truthful exact-session review/refusal,
not acceptance: confirm that the original profile/tab/native generation is
preserved, changed selections refuse, and no restart/conversion/global share
occurs. Positive sharing/unsharing requires the separately owned authenticated
bind-existing/retained-root and exact-receipt release seam; successful host setup
alone must not show sharing success. Automatic verified-package delivery and
the short primary setup flow still need native usability evidence.

**Private-session sharing caller child — controlled source integration:**
model/render, actual worker refusal guards and the shared adapter's opt-in
NativeVault-fixture daemon proof do not qualify a real installed desktop.
The source-only `eb76` checkpoint is preserved separately; the caller now
consumes parent-qualified immutable `defece877`. In a separately authorized
native GUI/usability check, review one connected-local generation with the already Provisioned
Desktop/native-vault host. Confirm Bind remains private, separate explicit
Switch exposes only that generation, status Resume retains the original
operation without switching, and Release/irreversible rollback preserve the
original frontend, PID/start/generation, PTY and independent lifetime. Exercise
queued/late cancellation, same-operation uncertain recovery, account/revision/
epoch change, native-vault lock/refusal and unsupported old helpers. These
actual-vault/GUI/usability gates remain unrun; the earlier migration macOS 13/1 failure is
still unresolved/unknown. Do not substitute legacy receipts or a fresh host.
The controlled headless recovery regression separately retains status A
(Released or Uncertain), reviews B and types original operation X: each reviewed
Resume/Release/Rollback must address B/X, never A's retained operation.
Status-group actions must still address A/original-A. Repeat with the same
session but a different typed operation, unknown IDs, missing/invalid input and
stale review; refuse or retain uncertainty without Bind, Enable or implicit
Switch. Actual native GUI confirmation remains separate from those headless
and model oracles.

**HOSTSETUP-01 explicit manual cleanup fallback (owner-approved):** Automated
generation-atomic DELETE remains unavailable, not a prerequisite to choosing
manual provider review/removal. On a disposable, separately authorized real
account/installation, require stopped/revoked local access first. Run explicit
uninstall and verify its unsuccessful CleanupPending output shows only the
protected installation/epoch, numeric account, cluster/tunnel ID, ownership
label and creation incarnation from a fresh authenticated matching observation.
Independently review those identifiers/current ownership in the provider's
management interface; remove only on a complete current match, stopping on
replacement or ambiguity. Verify fesTerm opens no browser/portal, initiates no
sign-in and sends no DELETE. Retry uninstall with the original state/account:
only authenticated exact absence may commit Removed. Confirm denial, offline,
unknown, changed/foreign receipt, stale epoch and cancellation never report
Removed or offer a verified deletion target. Read-only status must label stored
receipt context unverified, withhold raw binding metadata and provide no removal
instruction; missing/corrupt context must be actionable uncertainty. Preserve
independent daemons, grants, revocation tombstones and protected records.
For migration, require separately verified protected source receipts and exact
selection/consent; this component does not qualify legacy binding or cleanup.
Automated protected-receipt/controller/CLI fixtures cover the safe publication,
uncertainty and absence-retry rules only. **Actual provider removal/retry and
native/cloud/vault acceptance remain UNRUN.**

The ignored Unix guest test
`native_service_live_exact_owned_lifecycle_preserves_independent_child`
is an opt-in real-manager check with synthetic test-only executable authority.
Its exact commands and evidence boundaries are in
[native services](native-host-services.md#disposable-native-manager-fixture).
No native execution of that test, positive signed release admission or actual
sessiond lifetime result is claimed by this source change.

## ADR 0084 owner enrollment qualification

`HOSTAUTH-01` additionally requires real endpoint composition to capture the
current runtime issuer inside its protected reservation, including after any
namespace rotation. Permission-only or `None` hotpath policies must advertise
no creation; issuer projection must not replace permission epochs or revive a
lower observed issuer. Portable consent/projection fixtures automate that
separation, not the native backend or endpoint integration. Original uncertain
client operations must retain their captured issuer.

| ID | Workflow and oracle | Evidence class | Prerequisite / tracking |
| --- | --- | --- | --- |
| HOSTAUTH-01 | On macOS/Windows/Linux and physical mobile clients, explicitly confirm exact provisioned host/account/owner public-key fingerprint; generate/reopen/delete per-host owner keys in the native vault; lock/unlock/unavailable store; revoke/rotate while proof and operations are pending; deny creation without blocking removal; interrupt reference reservation/native update/disk publication and reconcile only exact anchored forward state. On a headless installation explicitly select protected-file credentials, verify origin/path/no-follow/permission checks and the documented weaker whole-store/home rollback guarantee; never fall back automatically. On actual pinned SSH channels reject relay/reflection, cross-channel/connection reuse, swapped streams and stale proofs; retain the exact authenticated stream/guard through shutdown. Verify no key in exports/logs/argv/env. | Automated constrained-vault, 64-key-history, forward recovery, effective-permission, private-file and real encrypted SSH exporter/proof fixtures; native and first-connect usability deferred | #681 stages 1/3: independently review signed SSH exporter and role-bound adapter; integrate bounded endpoint framing/routing and foreground enrollment or advanced host-local public-key consent. A provisioned journal is not Ready; fixture success is not native vault/private-path/platform acceptance. |

HOSTAUTH-01 additionally has actual signed-SSH automated contention coverage:
both handshake policy phases survive first-N Busy and a held protected guard,
revocation during the wait still denies, persistent Busy has a framed bounded
refusal under the original 15-second deadline, and cancellation releases all
client charges. This does not qualify native credential stores or foreground
approval usability.

## Intake rule for new work

Every implemented GUI or platform slice must state which of these applies:

1. automated acceptance added now;
2. manual/native verification added to an existing registry row;
3. a usability hypothesis added to an existing registry row; or
4. deferred verification tied to a named prerequisite capability.

Create a focused GitHub issue only when the area has its own environment,
setup, owner, acceptance boundary, or substantive defect. Otherwise keep it as
one row in this registry and one checkbox in the umbrella issue. When a manual
check becomes automated, update this registry and the owning test plan in the
same change.

## Recovery and recording wording

On a narrow desktop window, open Remote access with a status or storage
failure. Verify that Refresh status reads current state. In the repair review,
check that the interruption, account, and permission changes are visible before
opening Repair details. Open Technical details to verify that the version and
runtime observations remain available.

On mobile, open an unfinished start or end request. Verify that the action and
known outcome are understandable with Technical details closed. Cancel the
clear-retry confirmation and verify that the request remains. In the recording
library, compare the prompts for deleting a saved recording, deleting temporary
videos, and dismissing an export notice. Check that the filename example updates
with edits and that Naming options explains the session index. The UI harness
covers action labels and confirmations. Native screen-reader and copy
comprehension checks remain manual.

## Shared form controls

At desktop normal and minimum supported window sizes, compare the path in Open
File, the File name in Save As, and the Directory name in Files. Tab through the
fields and dropdowns. Verify labels, focus, and the dropdown's selected value
with a screen reader. With the mobile keyboard shown, type into the Files
filter, switch panes, and review the GitHub account dropdown and its options.
Portable tests cover field identity, themed painting, and picker keyboard
routing. Native screen-reader, keyboard, and small-screen visual checks
remain manual.

## Shared actions at small window sizes

Desktop (LAUNCH-02/06/09/11, PROF-02/03, WIN-05/06, EDIT-04/14, HOST-03,
SFTPG-10, DTFILES-04): at 360 × 240 and at a regular size, open a nested
Open File location, scroll the directory, sort it and Cancel. In About, open
licenses and check update-ready actions, including Close and Install and
Restart. With a dirty document, verify that Cancel, Discard changes and Save
remain in one action group, and that Return invokes Save while Escape cancels.
Verify Save As, profile deletion and session/file termination actions with
keyboard focus, including the disabled confirm state. Exercise a normal
connection form and a restored connection form.

Mobile (MOB-07/08): use a long dictation draft with the keyboard shown on a
narrow phone. Scroll the draft and verify that the underlying editor is
clipped and Send stays reachable. With an unsaved document, rotate to a short
landscape viewport while the keyboard lifts, then verify Save, Discard and
Cancel are all reachable and that Cancel keeps the document. Portable layout
checks cover representative geometry and action routing. Native keyboard
transitions and accessibility remain manual.

## Shared action styling across surfaces

Automated flow coverage and synthetic captures exercise the platform action
components on common desktop and mobile paths. For native visual review,
compare terminal reconnect and inspector actions, pane actions, file transfer
and recovery, PowerShell, recordings, and host review at normal and narrow
sizes. Check consistent rounded buttons and disabled/focus/pressed states,
including keyboard access, touch targets, long labels, and visible consent
or cancel controls. Verify the underlying operations through the applicable
existing session, transfer, recording, and permission scenarios.

## Relationship to other validation documents

- `gui-action-graph.md` defines the traversable actions, guards, oracles, and
  cancel/undo/return paths that produce these evidence results.
- `ui-test-plan.md` defines the automated and platform test architecture.
- `m6-validation-gate.md` defines the current milestone acceptance gate.
- `m6-compatibility-checklist.md` defines reference-application scenarios.
- `m6-evidence-collection.md` and `scripts/collect-m6-evidence.{sh,ps1}` run
  every scriptable M6 suite on a real laptop and bundle the results.
- `m6-manual-evidence-instructions.md` is the step-by-step protocol for the
  M6 reference-application, `vttest`, and usability evidence that has no
  automated oracle.
- `vm-evidence-framework.md` defines controlled cross-platform execution and
  evidence handling.
- `gui-design.md` defines intended behavior and identifies usability
  hypotheses; this registry says where their validation is tracked.

For MOB-06 / TUNNEL-11, add two distinct GitHub accounts on iPhone and iPad;
choose the intended identity in GitHub's device approval page. Verify both
accounts survive relaunch, each lists its own tunnels, and two saved profiles
connect using their respective accounts. Switch during a pending listing and
confirm no old results or draft target survive. Cancel adding an account and
verify the previous selection remains. Reauthorize the same user without a
duplicate entry. Sign out one account and verify the other remains available
and the removed account's profiles never silently use the remaining identity.
These native/service checks remain pending.


Native Dev Tunnels workflow campaign follow-up (HOSTSETUP-01 / GUI:HOST-04):
Windows task registration must separately qualify fresh preparation and recovery
of an older submitted reservation with no stored snapshot. In a disposable lab,
confirm that the unregistered preparation includes the checked owner/SYSTEM
security descriptor and exactly matches the registered raw XML. Recover the
original pending reservation without Create, Run, task edits or receipt repair;
verify both XML fields are atomically recorded and an existing raw snapshot is
unchanged. Exercise the previously released helper against the resulting v4
receipt, then perform ordinary explicit Start and service/session checks.
Changed command, arguments, principal, URI, settings, reservation or ACL and
concurrent receipt changes must refuse. Check that `D:PAI` metadata retains
exactly two explicit ACEs with zero flags; inherited/inheritable ACEs, `AR` or
a missing protected bit remain refused. Portable models and Windows compilation
do not establish these native or older-helper passes.

Linux native screenshots exposed pending setup presented as On, unrelated host
failures on private profile drafts, and recovery buttons collapsing into narrow
text columns. Settings now reports the recorded phase (Configured still makes
no endpoint-readiness claim), private drafts with no sharing opt-in suppress the
unrelated error, and recovery actions use separate rows. Focused model/layout
regressions cover pending/unobserved phases and 500/900-point widths. Re-capture
both native sides with the final signed candidate before accepting the workflow;
these source corrections do not establish remote shell, catalog or NxN passes.

The native campaign matrix also includes iOS and Android clients against each
Windows, macOS and Linux server, with generic shell creation off and on: 12
mobile cases alongside 12 desktop cases. For MOB-06 / TUNNEL-11, execute the
actual `host-clients` mobile build, record native credential storage, advertised
and private profile behavior, real terminal I/O, creation permission, durable
background/foreground reconnect and screenshots on both sides. Record hardware
versus Simulator/emulator explicitly; portable tests and packaging receipts do
not complete these cases or physical-device acceptance. See
[the campaign matrix](dev-tunnel-workflow-lab.md#desktop-and-mobile-matrix).

On mobile Profiles, check **Dev Tunnel hosts…** remains above the bottom tabs
and outside the saved-profile scroller, including a long list and a device with
a bottom safe-area inset. Tapping it opens the same account-scoped host browser.

For DIAG-01 / MOB-01 / MOB-03 / MOB-15 Settings presentation, verify About shows a
Diagnostics entry rather than inline counters or shell-grace dumps. Open it,
inspect counter rows, expand Technical details, and return with Back to Settings.
The headless 320/390/834-point navigation test preserves exact observations;
physical-phone safe-area, scroll restoration and accessibility checks remain
pending. This does not add shell-grace runtime qualification.

For HOST-01 / HOST-02 / HOST-03 / MOB-06 mobile recovery presentation,
open a selected host after a connection timeout. Verify the compact notice and
explicit Retry, Back to normal host discovery (also after a saved-profile
change), and no duplicate host-selection or unconditional history buttons.
Expand Details & recovery: full error/locator and advanced owner setup stay
inside Connection details; failed connection alone does not expose saved-request
recovery without host context. With verified context, Review saved session
requests retains the existing exact request review and confirmations. The
phone-width headless tests and synthetic timeout gallery cover presentation;
iOS/Android native navigation and accessibility checks remain pending.

For iOS HOST-01 / HOST-02 / MOB-06 index storage, preserve the existing profile directory
and test-account credentials beneath the OS-managed sandbox. Record the app
version and build, then capture any visible local-storage failure and its Details
before retrying. Device-key preparation Details retain the original short notice
and append only a fixed local stage/class, optional private-storage operation,
I/O kind and numeric OS errno when available. Shared-helper detail distinguishes
ACL setting/free, mode changes, metadata reads, mode/ACL postconditions, sync
and exclusive rename. It captures a failing syscall's errno before cleanup;
unmapped I/O errors and existing security refusal remain unchanged. Distinguish native root validation, receipt-child open/create/validate
and root synchronization from lock, record, binding and random-source failures.
An unavailable errno stays unrecorded; a generic storage refusal does not prove
record corruption. Do not reset data, replace a ready key or repair permissions
to obtain a successful diagnostic. Ancestors require search access only; the selected namespace
remains readable and its receipt child stays private. After normal
GitHub sign-in and automatic host listing, expand a host and verify native key
preparation reaches the server. An older server may return the typed update
requirement; it must not require manual pairing or OS permission repair. Record
that the Foundation-selected app root matches the existing profile directory,
that its fixed receipt child is private, and that re-opening retains the same
key. A changed root, symlink, writable root, permissive ACL or missing ready key
must refuse without creating a replacement. Label Simulator and physical-device
evidence separately; controlled filesystem fixtures do not complete this gate.
A search-only traversal regression establishes filesystem semantics, not the
precise cause of a physical-device storage refusal or successful device recovery.

The [physical saved-account reopen record](../validation/dev-tunnels/ios-saved-account-reopen-0.17.20.json)
attributes the user report “Hosts appear and Remote opens” to TestFlight
0.17.20 (2611221721), frozen PR #868 source `163eb156` / tree `a2928bca`.
The user updated with existing data and was asked to open Find & Connect and Remote without signing
in again. Apple reports VALID / IN_BETA_TESTING. This is user-reported phone
workflow evidence, not a credential/exchange trace or a full mobile matrix case.

HOSTSETUP-01 / DIAG-01 also requires a native capture of the typed last-setup
diagnostic in About and Remote access: stage, actual HTTP status when available,
fixed error category and recovery guidance. Check a provider refusal, native
store failure and cancellation/account/epoch replacement; old diagnostics must
not appear under a new operation or imply endpoint readiness. No raw provider
body, credentials or arbitrary native error strings may appear. Portable
regressions cover delivery fences and rendering; native pane and new signed
owner-default provisioning acceptance remain pending.

HOSTSETUP-01 / HOST-04 / DIAG-01 / issue #816: for an explicitly approved fresh
signed macOS HOST run, retain the first result and only the correlated
`host.owner_admission` lines from `worker.log` / `worker.log.1` in the actual
selected private HOST state directory. Preserve the worker PID, UTC timestamp,
run/epoch and finite stage/outcome/category; do not copy registry, credential
references, account IDs, arbitrary stderr or secret values. Capture begin lines
as well as results: a worker that ends during a snapshot may have no final event.
Existing Settings/About runtime-history readers intentionally skip this new line
kind; GUI presentation remains missing. Distinguish owner-store open, native
anchor missing/locked, malformed/rollback/identity verification, high-water
update and true missing owner-only consent. Provider-owner with no enrolled
keys alone is not missing owner-only consent. No permission grant, automatic
retry, plaintext fallback or rollback-check bypass is authorized by a diagnostic.

HOST-04 interrupted bound setup: native HOST27 reproduced noninteractive
Recovery authentication refusal after cancelled reauthentication, with the
original bound receipt and pending intent retained. The GUI-local **Review
interrupted setup…** / **Discard interrupted setup** route preserves the host
and sessions, keeps access off and claims no cloud presence. Portable fixtures
cover full snapshot/cloud-byte CAS, malformed or foreign facts, cancelled/busy
work, one-use review, publication errors and byte-exact archive preservation.
A separate portable version27 manager-stop component is not integrated native
discard evidence. Qualify signed GUI28 against the retained HOST27: discard
only the current interrupted setup, separately Disable with exact native stop
proof, then separately Enable and approve a fresh same-account device flow.
Verify original binding/settings, cloud receipt, catalog and durable sessions
remain intact; no Create/Delete, replacement, implicit Start or file grant may
result from discard. New signed native recovery remains pending; no store reset,
credential recreation, manual journal edit or permission bypass qualifies it.

HOST-04 / DT-05 / DIAG-01 initial runtime preparation also records finite
`host.runtime` outcomes for `helper_validation` and `initial_policy_prepare`
before `relay_open`. Each existing call records only `ok` or `error`, using the
existing bounded category/HTTP/OS fields and run/epoch correlation. A helper
failure emits no policy-preparation outcome; neither preparation phase implies
relay execution or readiness. Original I/O errors, the existing broad
`authenticated-bundle-required` classification and managed refusal disposition
remain unchanged; log failure never grants retry or changes the result. No raw
error text, provider body, URL or credential is recorded. Portable fixtures
cover valid-helper/policy refusal, helper refusal and unavailable log storage.
The production HOST27 first-Start cause remains unknown; native signed-helper
qualification of these added phases is still pending, with no retry authorized.

Foreground Enable can fail before a HOST run exists. For a helper/frontend
composition containing the foreground setup diagnostics, retain only
`host.owner_setup` lines from the same bounded logs, correlated by the actual
foreground GUI PID, UTC operation interval and lifecycle epoch. These lines have
no run ID. They distinguish owner-store open, snapshot/initialization, the
high-water prepare/native-anchor-update/policy-publication steps and native
registration. Keep only the fixed stage/outcome/category fields; do not export
error text, references or protected records. An unclassified registration failure
identifies that boundary, not its underlying cause. A successful owner publication
followed by failed registration does not imply an owner-vault failure. Missing
lines are inconclusive because logging remains best effort. No automatic retry,
permission change or retrospective qualification of an older build follows.

After owner/native-registration success, correlate `host.enable_completion`
lines by the same GUI PID, operation interval and epoch. Fixed boundaries cover
protected report projection, service context, signed-stage reopening, service
start and final scope read. Retain only stage/outcome/kind/failure and correlation
metadata, optional numeric OS code and the closed reason code. Exact known
static service errors receive a finite reason; all other text remains unknown
and is never retained. Kind is an I/O classification, not proof of a Keychain cause;
report errors have kind `none`. Successful projection/start observations are not
endpoint-readiness proof. No raw errors, protected files, account/reference data
or paths should be captured. These observations preserve existing failures and
do not authorize another Enable, Start, permission grant or automatic replay.

On builds carrying the start-observation diagnostics, an error-only
`host.start_observation` event narrows the whole `service_start` boundary to a
fixed service-lease, lifecycle-fence, registration-read, native-observation or
manager stage. The
Mac carrier also distinguishes its child post-start current/snapshot reads and
parent final-current read. Retain only the fixed stage/kind and numeric OS code
(or `none`), correlated by process/time with completion events. A lifecycle
`busy` observation may follow an actual submitted start; it is not evidence that
startup failed or that the manager should be replayed. Missing events remain
inconclusive. Capture the first result, then use the existing explicit read-only
Refresh and supported recovery flow. These taps preserve the exact original
result, error payload and deadline; no retry or new state acceptance is added.
Later corrected first-result components are accepted below; the original
uninstrumented #842 boundary and contention holder remain unknown. A later
[Linux native observation](../validation/dev-tunnels/linux-owner-after-manager-busy.json)
records a distinct `after_manager_fence` Busy while the backend reached Listening;
all existing actors/files survived and the first warning was preserved without
Refresh or Start/Enable replay. Deterministic lease tests cover the additional
post-manager wait. A subsequent [corrected Linux first-result check](../validation/dev-tunnels/linux-owner-post-manager-first-result-0.17.19.json)
completed one normal Disable47→Disabled48 and separate Enable49 with identical
settings, first settled completion and finite service-start/final-scope success,
without Refresh or replay. All twenty actors, catalog and original Files entries
survived normal GUI exit. Actual contention/retry count was not measured; this
neither identifies the earlier holder nor qualifies Mac/Windows. The UI reports
Running without a current host report; this phase did not test endpoint I/O or
add a matrix case. The frontend is the tested PR863 head with retained support
files; its genuine signed HOST19 remains the earlier source566 bundle.

The post-manager lifecycle fences and final post-observation start fence
wait only for Busy within the original native operation deadline, rechecking
the full captured snapshot and existing guard callback without replaying
manager or credential work.
Exhaustion returns the original Busy; no Linux cancellation facility is added.
With a corrected native frontend/test build using the existing authenticated
HOST components, apply platform signing gates where applicable. Preserve the
first normal Enable result and its finite stage log, then confirm actual
Listening and unchanged durable actors,
profiles and catalog. Do not treat the controlled lock regression as native
acceptance or proof that later Desktop completion reads cannot still contend.
The [Linux first-result record](../validation/dev-tunnels/linux-owner-first-result-0.17.19.json)
now qualifies one normal same-settings Disable/Enable with the corrected
frontend: first completion succeeds without Refresh/retry, and a separate
post-restart service check proves retained-session I/O and OFF-policy denial.
All twenty actors survive. Other platforms and later completion reads remain
separate; this adds no matrix row.

When the exact native service timeout is returned, Remote Access must show a
native operation timeout notice and Recovery guidance: the command may not have
run or may have completed, so refresh local status and review before another
operation. It must not label this result as unavailable protected storage or
claim the outer five-minute deadline expired/cancellation was requested. The
outer deadline keeps its separate guidance. Exact classification, contention
precedence, unknown/wrapped-error refusal, retained primary errors, stale-scope
clearing and rendered recovery without automatic replay are automated. Current
packaged native dialog/accessibility qualification remains required; this notice
does not fix native credential access or qualify a successful Enable.

During native start, `host.start_credentials` marks each existing credential
check (`initial` or `before_mutation`). Nested `host.owner_start_noninteractive`
lines identify the provider-owner NI snapshot API path with the same finite
owner stages/categories; that label does not prove actual OS prompt behavior.
OwnerOnly retains its existing getter and has no NI snapshot events. Capture
only the correlated GUI PID/time/epoch/check/stage/outcome/category. The exact
static native timeout is now `reason=native_timeout`; it remains an error, never
permission to reset the unchanged 15-second native-operation deadline. The
retained R4 duration/prompts fit budget exhaustion but do not establish that
cause without the exact result. No native retry or authority change follows.

A separately authenticated helper that supports it can first run the read-only
`owner-readiness --state-dir PATH --origin desktop` command for this exact selected
installation (explicit `headless` is also accepted for that origin). Capture only
its bounded status-only JSON: `scope=local_owner_admission`, never a HOST/listener
readiness claim. Missing state must remain missing; old helpers may refuse the
unsupported command. It uses current noninteractive native-vault reads only:
locked/missing anchors and stale high-water refuse without initialization,
prompt, write, fallback, manager/cloud action or service retry. Its successful
exit only confirms diagnostic output. This is a separate attributed helper
observation, not retrospective proof of the older helper's #816 cause.

The dedicated macOS diagnostic installs a process-wide no-interaction fence
before selected-store construction and refuses if setter or false-readback
verification fails. It does not install this fence in shared GUI getters or
foreground setup. Before a new serving cohort is qualified, root review must
still compose the separate #795 signed `1046b6ab` serving fence and noninteractive
credential refresh path; this main-based correction does not include them. Keep the original
#816 failed admission and separate-process metadata probe attributed separately:
neither proves helper ACL access. Do not build or claim a new signed cohort or
provider-owner Listening until that composition and actual native run pass.

HOSTSETUP-01 / HOST-04 / issue #803 additionally requires an attributed native
Enable capture and comparison with the protected backend state. Capture the
first visible result before Refresh. If a status warning occurs, distinguish
the last confirmed protected phase from unknown readiness, retain its finite
boundary/I/O kind, then use explicit Refresh local status. An unreadable
mandatory scope must not leave the old Disabled phase presented as current.
Do not repeat Enable or Start to manufacture an observation failure.
Portable held-lock and controller regressions automate the unavailable-read,
cancellation and changed-scope branches; the ordinary native workflow remains
separate. The original Linux mismatch's precise boundary remains unproved.
The disabled summary must describe the current Disabled phase even when an
older committed host update remains in history; it must not announce a new
update after Disable. The rendered update-state regression covers this copy
and verifies it disappears after Enable without dispatching an action.

HOSTSETUP-01 / HOST-04 / HOST-05: with a shared persistent shell and private
profile present, disable access normally, review Enable with only generic
creation changed OFF→ON, then explicitly Start. Repeat ON→OFF. Keep the exact
registered signed executable, native definition, host identity, owner enrollment,
catalog logical IDs/revisions and shell PID/generation. A different Settings
verification cache for the identical release must not retarget the registration.
Interrupt before and after receipt completion, then retry explicit Enable on the
same authenticated Provisioned scope; verify no duplicate cloud host or implicit
Start. Changed owner policy, binding, startup, friendly name, binary or unknown
native/runtime state must refuse. The portable stopped-projection fixtures do
not complete this native acceptance gate or grant generic creation to clients.

DTFILES-01–04 / HOST-04: on the same authenticated signed release, explicitly
review a rooted read-only Files grant while access is Disabled, then Enable.
Require actual Listening and the exact reviewed root/permissions in the native
registration; repeat Files revocation and root/write/delete changes only with
separate explicit consent. Preserve the executable, native definition, binding,
all non-Files settings, durable shells and catalog. Portable projection/fence
fixtures cover the receipt update; corrected-GUI native qualification remains
unrun. The first Linux RO Enable's `native_registration` failure is preserved
in #839; its precise native callsite is not asserted by the portable regression.

For DT-05 / MOB-06 and HOST-02/03 Copilot visual qualification, the optional
[native capability collector](native-terminal-capability-probe.md) records the
actual foreground POSIX terminal's fixed DA1/DA2/DSR and palette/default-color
replies, grid and allowlisted environment. Run it separately in each controlled
local and remote shell before a fresh Copilot initial screen. Its controlled-PTY
tests validate collection, privacy and restoration only; they do not establish
client/server capability parity or native visual acceptance. Windows console
collection, matched-grid paired screenshots and all native comparisons remain
required. The optional aggregate runners expose a dedicated explicit probe mode.

HOST-03 attachment cleanup waits at most the existing one-second committed-lease
contention budget, in clipped 5 ms steps, only to acquire the exact generation's
lease after a failed native attachment. Reads and publication are not replayed;
only the matching uncommitted pending ticket can be cleared. Committed/foreign
tickets and old writer, temporary lease/epoch, grant and grace remain protected.
Exhaustion still reports OutcomeUncertain; successful cleanup retains the existing
Busy result rather than claiming attachment success. Deterministic held-lease,
coordinated-release and non-contention fixtures cover this boundary. Native
temporary cancellation/takeover evidence remains required on the actual helper.
The original PR805 macOS failure is retained separately from its unchanged local
pass; this cleanup robustness change does not identify the daemon admission
refusal's original cause or qualify an older running helper.


### HOST-04/HOST-05/HOST-06 Windows Desktop managed execution revision6

Portable tests use synthetic schema-2 Windows inventories and a fake native
publisher/Scheduler. They check fixed HOST/worker bundle membership and retained
file identity, tamper/cross-release/wrong-role refusal, exact legacy2–5
serialization/commands, raw pending snapshot adoption, stopped4→6 selection,
legacy pending5 continuation and rejection of invented6→5 downgrade history.
The public native publication path still requires the actual OS/architecture
and publisher; the portable target seam is not native Windows qualification.

Native signed acceptance remains pending: perform supported stopped replacement
of an existing Windows Desktop console HOST, verify the exact new worker Task
and an in-process HOST with no blank console/window, then test normal startup,
restart suppression, revoke/drain and explicit reenable. Retain original durable
PID/birth/generation evidence across update, worker exit and managed restart;
check that no second console HOST or custom restart/Job tree appears. Also
qualify unchanged legacy worker routing/asInvoker and console Headless/default
CLI operation. Native ARM64, x64 CI/emulation and native x64 OS evidence remain
separate; a PE subsystem check or portable fixture cannot close these gates.
### HOST-04/HOST-06 Desktop stopped component update

Automated coverage exercises recorded version without native side effects,
strict old/new signed authentication, stale reviewed snapshot/metadata and
pending-target refusal, explicit review/confirm, disabled/newer controls and
cancelled-worker drain. The same shared transaction preserves identity, binding,
grants, original cache/helper and independent durable state.

Pending native acceptance: install an older genuine signed Desktop-owned HOST
and retain a running durable shell. Open the newer signed Desktop, inspect the
recorded/target versions, explicitly Disable and wait for native stop, then
review/confirm Update using its exact current-build signed bundle. Verify the
original account/identity/sharing/settings and daemon PID/generation survive,
new registration is the exact reserved target, and access stays Disabled.
Enable separately; verify local hosted-profile launch and remote attach. Test
wrong-version/signature/publisher, foreign origin/state, interrupted update,
same-intent retry, changed target, unavailable bundle and cancellation while a
native operation drains. No cache edits, CLI origin switch, automatic rollback,
reenable or replacement shell qualifies recovery. Model/render/compilation and
metadata projection are not genuine native publisher/service/vault evidence.
A [Mac 20 stopped-update record](../validation/dev-tunnels/mac-owner-stopped-update-0.17.20.json)
qualifies normal first Disable 13 → Disabled 14, authenticated HOST 19 → 20 Update
while remaining Disabled 14, and separate first Enable 15 with independent
Listening 15. All eight prior durable actors and the full catalog remained
unchanged. Subsequent Windows 20 attachment produced fresh output on the original
fcaa generation/native 14 daemon without a new resume operation. The cached UI
line “No current host report” is retained separately from native Running and
backend Listening. A later HOST 20 Disable/Enable cycle remains unqualified; no
full row or combined-release acceptance follows from this component.

### HOST-01/HOST-02 privacy preparation diagnostics

Portable fixtures cover loss-before-installation-error ordering, discarded late
success, retained fixed failure, stale generation/account refusal and ordinary
user cancellation. Signed native rendering and real OS preparation failures for
this diagnostic route remain pending; fixtures do not qualify a Windows privacy
provider or authorize a connection.

Windows startup diagnostics retain only a fixed failed stage, a known numeric
Win32 code and a closed TermService state when that query succeeded. The first
failure is retained before cleanup; a service-state refusal never reuses thread
last-error. These details appear only in the existing collapsed Diagnostics for
the current connection attempt. Cleanup-unresolved guidance still takes priority.
A confirmed non-running state names the prerequisite without starting the service
or enabling Remote Desktop. Missing detail remains inconclusive. Verify one
separately approved stopped-service remote preparation and the normal monitor
cleanup; portable fixtures and local-shell success do not qualify this native path.

The [Windows 20 native privacy record](../validation/dev-tunnels/windows-client-privacy-0.17.20.json)
retains the first service_state refusal with TermService Stopped/Manual and no
recorded OS code. A separately authorized temporary Manual start, followed by
one visible Retry, admitted actual Mac 20 retained-shell I/O. After normal GUI
and owned-helper drain the exact test-started service returned to Stopped/PID0;
Manual startup and RDPdeny1 stayed unchanged. This does not turn the original
Stopped connection into a pass or authorize automatic service changes.

The controlled Windows .17.8 client campaign found TermService stopped (Manual)
while the interactive Session1 app was otherwise available. Its existing native
monitor requires that service running as well as an active/unlocked WTS session.
The operator temporarily started the preinstalled service under the lab setup
authorization, preserving Manual startup and denied RDP policy; restoration
after monitor drain is operator-owned. This was lab preparation, not a product
workaround or instruction to enable Remote Desktop. A generic monitor failure
must not claim this exact service cause without separate evidence.

Starter registration failures may additionally carry a finite operation
(socket path, registry read, child poll, child exit or timeout) and I/O kind in
the existing private lifecycle ring. Missing detail stays unclassified; old
records are not reclassified. The original registration errno, including None,
is retained before cleanup. This diagnostic addition does not establish the
cause of PR928's macOS replacement-registration refusal or change startup,
retry, timeout or authority. Native evidence from a corrected producer remains
pending; retain first failures rather than treating a later test pass as a fix.

DT-02 / HOST-02 / DIAG-01 startup diagnostics: on the next signed Windows
local-profile and remote-created session attempts, retain the existing bounded
sessiond lifecycle ring before any retry. Correlate exact generation and actor
PID; check the fixed pre-Ready stage plus numeric OS/child exit code when
available (known independent-spawn access denial retains OS code 5). No raw
error, argv, cwd, environment, credentials or terminal content may be added.
A diagnostic or missing ring must not authorize replacement, infer absence,
repair Unknown or change the original outcome. The existing exact-daemon reader
does not attribute starter entries to a daemon. For a failed ordinary local
persistent start, a typed content-free parent-boundary snapshot now opens the
existing Inspector once for that exact newly selected failed controller, with
Diagnostics initially expanded. Check fixed phase and known owned starter PID,
numeric OS/child-exit codes, and explicit unavailable lifecycle/daemon/endpoint
attribution. Ordinary startup has no trusted caller-issued generation, so it must
not guess one or display another actor's ring. Close the Inspector, visit another
tab and return: it must stay closed and retain only that failed attempt's facts.
A replacement/reconnect generation must not retain them. The
[signed Mac 0.17.27](../validation/local-startup-diagnostics-native-macos-0.17.27.json)
and [Linux ARM64 0.17.27](../validation/local-startup-diagnostics-native-linux-0.17.27.json)
components each verify one native Copy/readback and same-tab Inspector retention
after a controlled local startup failure. On Linux, the single full read was 187
bytes and its SHA-256 matched the shipped formatter for the typed fields visible
in the [original owned-window capture](../validation/local-startup-diagnostics-native-linux-0.17.27/typed-startup-diagnostics.png).
The first checker refused because of a transcribed PID. The corrected proof
used that same read. The [reopened Inspector](../validation/local-startup-diagnostics-native-linux-0.17.27/same-failed-tab-inspector-reopened.png)
retained the same report. The original Linux runtime and protected state were
restored after normal drain. The [signed Windows ARM64 0.17.27 run](../validation/local-startup-diagnostics-native-windows-0.17.27.json)
verified the Local startup failure display and one **Copy startup diagnostics**
activation. The single bounded read matched the 184-byte typed report after the
clipboard sequence advanced. Windows returned a null clipboard owner HWND, and
the reader verified the signed process and bound foreground window. Same-tab
Inspector reopen remains pending on Windows. Use **Copy startup
diagnostics** to copy only that typed snapshot; it is separate from **Copy redacted
routing report**. Confirm no generic error, path, command, stderr or recording
content is copied, and the control disappears without typed evidence. Rendered
route/clipboard and absent/sibling/replacement fixtures are automated. Ordinary
Tab navigation at 375×378 now has an automated typed-failure regression that
requires the focused Copy control to be visible before Enter dispatches its
existing action, then lets an ordinary wheel scroll away while focus remains.
Native keyboard-scroll behavior remains part of TI-06. Native
clipboard delivery outside these pinned cohorts remains pending. There is no
automatic retry/restart or remote
HOST diagnostic delivery. Portable tests cover privacy,
bounded noncreating reads, actual controlled child failure and UI isolation;
native pre-Ready classification/rendering outside the attributed accepted components remains pending.

HOSTSETUP-01 / HOST-04 / DIAG-01: qualify the dedicated macOS diagnostic fence
with a fresh pre-command frame proving no existing prompt, one authenticated
bounded prompt-free DTO/refusal, and unchanged protected state. Setter/readback
and observation-order tests do not replace this native gate. The signed16 probe
ended at 15 seconds and a later frame showed a Keychain prompt; prompt provenance
remains unproved. Preserve that first result. This source adds no ACL grant or
automatic retry and provides no signed/native qualification. Existing release
controls and owner authorization govern later exact-candidate runs; see
[ADR 0084](adr/0084-host-based-dev-tunnels.md#dedicated-read-only-diagnostic-process-fence).

For the Windows capability collector, attributed private `diag2` execution and
query pairs are linked in [the collector evidence](native-terminal-capability-probe.md#attributed-native-evidence).
The bounded key-release correction is retained in tracked source without a
second diagnostic binary alias. An actual 12,006 ms partial-response deadline
exercised synchronous-I/O cancellation, positive worker drain/join and exact
saved-mode readback; the observation remained incomplete. Together with complete
ten-reply pairs, four native Windows tests and byte-identical production console
code/entrypoint, that attributed evidence qualifies nonshipping collector
integration. Newly built current-composition execution, external console-control
event cancellation and forced OS restoration failure remain unqualified
follow-up checks. No ordinary terminal input or expected query reply is injected
to make the collector pass; no full workflow matrix acceptance is implied.

### #816 macOS HOST item mechanism native qualification

The selected-item mechanism/facade has policy, ordering, ownership and finite
error unit coverage; the fresh Desktop wiring below selects it only with its
reviewed creation reservation. No automated test opens the host user's Keychain. Under the existing opt-in Mac HOST native gate,
use disposable selected canaries and explicitly qualified GUI/HOST identities to
verify create/read/required update, ACL preservation, unrelated plaintext-read
and automatic HOST-administration refusal, missing/locked/deleted failure and
same-DR update behavior. Keep current ad-hoc development identity separate from
production signed-DR qualification. Existing reserved items are never migrated,
recreated after absence or SetAccess-repaired. Hostile coordinated same-user
vault plus policy overwrite resistance is not claimed. Signed `f3979dd8`
qualified fresh Enable, noninteractive Start and retained-session I/O in
[#831](https://github.com/fes/fesTerm/pull/831); later signed20/23/26 components
provide additional lifecycle acceptance. The original #816 cause remains unknown.
Selected-item negative/security scenarios above remain separate follow-ups;
the mechanism supplies no permission or automatic retry authority.


### #816 fresh macOS purpose/start wiring

Source fixtures cover newly minted versus reloaded creation reservations,
prepared-before-create/final-after-publication ordering, full-snapshot reply
correlation, closed bounded DTOs, parent EOF, and revocation after credential
reads before native requests. The ordinary account and non-Mac/headless paths
remain separate. These tests do not open the host user's Keychain or establish
native HOST acceptance. The existing disposable native gate must exercise a
fresh exact GUI/authenticated-HOST cohort through create/read/retained update,
noninteractive actual start, missing/locked/deleted refusal, cancel/parent death
and submitted-unknown cleanup, then normal lifecycle and actual I/O. Retain
old legacy items and the failed signed16 cohort unchanged; no automatic ACL
migration, Always Allow grant, timeout increase or replay is justified by this
source change. Ad-hoc development and production stable-DR evidence stay distinct.

HOST-04/05 / initial authorization recovery: with a controlled account and a
matching signed GUI/HOST cohort, preserve a cancelled/timed-out initial HOST
sign-in before any resource submission. Use supported recovery to Disabled,
then review a new Enable and verify normal authorization can proceed with a
distinct current reference and the same installation/account/host identity.
Compare references only inside protected metadata and retain booleans/hashes,
never tokens or native secret values. Confirm exact old journal retention and
no deletion, recreation or adoption of its unknown native item. Reopening the
same current ticket must not restore fresh creation authority. History
collision/corruption/full or interrupted publication must stop without evicting
evidence or affecting unrelated profiles/actors. The portable memory-vault and
storage-fault fixtures are not this native qualification; it remains pending
for this source correction. No Always Allow grant or automatic retry is added.

DT-05 / ADR0016: composed macOS Desktop HOST account renewal must use the selected
HOST OAuth item in a dedicated no-UI serving process. Verify the same item and
ACL remain after successful native renewal; deletion/lock/refusal never upserts,
prompts or publishes a replacement observer. Pure pre-open admission and owned
blocking-work fixtures do not qualify this native composed path.

### macOS stop completion after a launchd refusal

Portable service fixtures cover a completed positive nonzero `launchctl bootout`
result after the exact job has become absent. Completion requires the original
StopRequested snapshot, retained registration and valid private definition before
and after one fresh native Absent observation. Execution errors, signal exits,
foreign/changed/missing definitions and unqualified observations retain the
original failure; no stop command is replayed.

The signed `f3979dd8` Mac cohort passed fresh Enable, noninteractive Start and
retained Enable with the same protected credential reference. Its first Disable
stopped the HOST but left StopRequested; an explicitly reviewed completion
finished Disabled at the same epoch. That failure is retained and its cause is
unproved. The new stop-race fixture does not establish that historical cause.
A signed current-source native Disable/Enable check, including retained shell
identity and fresh remote I/O, remains required before qualifying this fix.

### Attachment publication policy contention

DT-05 / HOST-03: while a first frontend is active, connect a second persistent
session on the same host and verify its snapshot precedes activation/input.
Transient contention during the final protected policy read must preserve the
single pending native attachment and recheck fresh authority within the existing
one-second bound. Sustained contention, changed authority or cancellation must
remain uncertain without replaying native attachment, creating a replacement or
stopping either shell. Keep both actor/generation identities and fresh I/O.

A controlled real-daemon regression reproduces the original post-native `Busy`
publication refusal and verifies snapshot adoption with one actor/generation;
portable tests cover guard retention, final refusals and budget exhaustion.
This is not installed GUI/provider/vault acceptance or a full matrix result.

### Desktop Disable failure observer

The Linux 0.17.30 workflow (source `2ecf0cd7`) captured a first Disable
error with `kind=busy` and `reason=installation_busy`. A later observation found
StopRequested at epoch108 with the native process absent. A delivered read-only
Refresh left that phase unchanged. A separately reviewed completion reached
Disabled at the same epoch, preserving the original binding, sessions and files.
The log leaves the historical lock holder and exact inner boundary unknown.
This qualifies the existing observer and supported recovery. The later
confirmation fix has separately pinned ordinary Linux qualification below;
controlled native contention remains unqualified.

A separate Linux GUI from main `3eb9b4ca` completed both first-confirmed
Disables at epochs110 and112, without Busy or recovery. Separate Enables reached
Listening111 with the temporary read-only grant and Listening113 with the original
settings. Final checks preserved the original sessions, catalog, configuration,
files and full parsed native96 record; both GUI owners exited and drained.
This qualifies the ordinary sequence, not injected native contention or the
historical failure cause. The Android record above retains the scoped receipt
and the separate Windows runtime failure.

For that fix, repeat one controlled Disable while a real lifecycle reader briefly
contends after native stop. Confirm the original operation reaches Disabled
without a second native stop. Permanent contention must retain StopRequested and
an honest failure; preserve the first event before fresh reviewed recovery.

Status: automated contract coverage and a scoped Linux native error capture.
The original Mac first-Disable failure remains unresolved. The observer records
errors returned by the Disable controller and preserves the original outcome
and recovery flow. Only errors from that controller boundary produce this event.

1. In the controlled signed Desktop build, open Settings → Dev Tunnels → Remote
   access and confirm Disable once. Preserve the first result before Recovery.
2. If it fails, retain the `host.disable_completion` line from the host worker
   log. On macOS the default file is
   `~/Library/Application Support/com.fes.fesTerm/remote-access-desktop-v1/worker.log`.
   It contains only outcome, finite kind, optional numeric OS code and a closed
   reason, plus the existing log timestamp/process envelope.
3. Confirm that the original phase/result is unchanged and durable shells retain
   their actor/generation. A missing event or `unknown` reason is not acceptance.
4. Check that no arbitrary error text, credential, account reference or path
   appears in the event. Complete supported Recovery only after preserving evidence.

The real signed 5590 GUI reached retained Listening without a Keychain/sign-in
prompt but still failed first Disable at epoch 6. Supported same-epoch completion
and retained Enable at epoch 7 preserved its shell and binding. This observer has
not yet captured that failure and does not establish its cause.


### Startup catalog observation and first host setup

Status: regression coverage added; fixed native build pending. Release 0.17.15
reproduced a startup failure: inspecting an old local hosting binding created a
daemon-only host root, which the lifecycle correctly refused as incomplete.

With a fixed native build and a reviewed fresh host data location, retain an old
saved local hosting binding and relaunch. Before enabling Remote access, confirm
that profile inspection creates no host root or catalog. Complete ordinary
GitHub sign-in and reviewed Enable, then opt in the Remote profile and enable
shell creation. Preserve existing durable actors and account metadata. Keep
already-incomplete roots for manual review; this fix does not adopt or reset
them. A portable lifecycle regression is not native GUI/provider acceptance.

### Catalog Save lifecycle and known partial completion

Source regressions cover this admission boundary; signed native GUI/ACL and
live-session qualification remain pending. Passive startup observation above
does not establish explicit Save admission or cross-store completion.

- With an absent, headless, corrupt or changed Desktop lifecycle, attempt a new
  sharing Save from a retained editor. Require unchanged configuration and no
  newly initialized daemon/catalog, helper, vault or native service effect.
- With valid Disabled state and Remote access off, edit an existing catalog
  profile's name/recipe and reduce sharing. Preserve its logical identity,
  consent and running actors; require no listener start or renewed grant.
  Ordinary local profiles without catalog routing keep their existing path.
- Reduce a protected catalog permission after an enabled metadata edit was
  prepared but before its live worker begins. The metadata Save must not renew
  sharing. Renewal requires the current caller's fresh checkbox consent and
  Provisioned authority; cancellation or a stale saved intent must refuse it.
- While a catalog Save or outcome check is still finishing, reopen its editor
  and Save sharing off. Require a finite refusal before any new configuration
  write or queued legacy export; the new request must stop showing pending.
  Review the original completion, then make a fresh Save for the reduction.
- In an owned fixture, interrupt after known configuration commit but before
  catalog completion. Include Cancel and a profile rename while later edits
  remain typed. Adopt the actual saved fact and acknowledge only its identity
  metadata; preserve later typed inputs. Save again must first check the exact
  retained catalog outcome without changing configuration/catalog bytes or
  starting a shell. A definitely-not-applied result clears old uncertainty and
  resets sharing consent; a fresh checkbox and Save under current Provisioned
  authority must reuse the saved logical ID/consent. Changed or unknown catalog
  or native-grant facts retain uncertainty, with no blind write retry.
- Close or replace the editor/tab before completion, including a reused request
  ID in a different editor generation. A late acknowledgement must not mutate
  that editor. Preserve original recordless/foreign state for separate reviewed
  recovery; do not reset permissions, move its daemon directory or create a
  replacement shell to make this scenario pass.

These fixtures do not diagnose the creation history of an existing daemon-only
root or qualify a recordless recovery initializer. Existing recovery, native
host and durable-session acceptance requirements remain unchanged.

### Explicit profile-only first-setup recovery

Deterministic backend and rendered controller fixtures cover this explicit
`HOST-04` recovery path. Signed Windows GUI/ACL and installed first-setup
qualification remain pending; this does not diagnose or repair an existing
profile connection or authorize permission changes on owner data.

- From a protected-storage failure with unobserved scope, open **Advanced ·
  saved profile recovery** and **Review saved profiles…**. Review the count and
  consequences; Cancel (including Escape) must leave catalog, configuration
  and lifecycle bytes unchanged. Other startup failures must not offer this
  route automatically.
- Confirm once on an owned profile-only fixture. Keep exact original bytes in
  its private plan, preserve profile identities/commands, turn their sharing
  off and create only the planned Disabled/unbound lifecycle. Remote access
  remains off; no account, helper, vault, service or shell operation follows.
  Normal On remains a separate explicit action with existing setup checks.
- Interrupt at plan/catalog/lifecycle boundaries. **Check saved profiles
  again** is read-only; only a freshly reviewed **Resume recovery** continues
  the exact plan/UUID. A held planned lock is Busy. Unknown residues, duplicate
  catalog keys, foreign identities or any session/history/native artifacts
  refuse before initial publication, without deletion, adoption, ACL repair or a replacement source.
- Cancel or close the controller while its worker is held. Keep admission
  until it drains, distinguish no effect from retained partial state, and
  retain an actual completed Disabled fact after cancellation. Stale root,
  draft or review generation cannot confirm or receive a late review. Keep
  unrelated preferences/workspaces unchanged. A completed plan is evidence
  only and must not replay after legitimate catalog/lifecycle changes.

Native qualification must use disposable, independently pinned private data,
record first failures and preserve existing actors/catalogs. Portable fixtures
are not a signed Windows first-host success or owner failure-cause claim.

### macOS Disable after post-stop contention

Status: deterministic source regression coverage; corrected native check pending.
The signed 0.17.18 GUI stopped its older HOST at epoch 8 but returned a finite
busy error, leaving StopRequested8 and runtime Stopped7. Its original daemon,
shell births and full catalog survived normal GUI exit. The observer's unknown
reason does not establish which lifecycle acquisition failed.

With the corrected signed build, complete the existing pending Disable through
supported review once, retaining its epoch and binding. Separately Enable, then
confirm Disable once and preserve its first result before any Refresh or
Recovery. Require native stop and actual Disabled completion, unchanged durable
actors/catalog and fresh I/O after separate re-enable. Capture the finite
`host.disable_completion` event on any failure; `installation_busy` now has an
exact closed reason. Do not count the portable post-bootout contention fixture
as native acceptance or as proof that final controller commit contention is fixed.

### macOS post-stop unqualified-state observation

HOST-04/05 local status recovery: an unqualified native service observation must
report that host status could not be confirmed, rather than claiming protected
storage is unavailable. Refresh local status before repeating an operation; no
automatic retry is authorized. Exact error classification, rendered guidance,
single-attempt Disable and unchanged Enable scope invalidation are automated.
The reported macOS Disable ambiguity is tracked in
[#980](https://github.com/fes/fesTerm/issues/980); correcting its wording does not
establish the cause of that native observation failure.

Status: portable regression; corrected signed native first-result check pending.
GUI97dd's first confirmed Disable reached StopRequested12 and runtime Stopped11
but returned `observation_unqualified`. A later native query found absence;
supported completion succeeded at the same epoch12 without a new revoke.
Subsequent Enable13 reached Listening with shell creation enabled, while its
first GUI observation returned Busy. Preserve these as separate first failures;
recovery success is not first-confirmation lifecycle acceptance.

With a corrected signed build, confirm Disable once and capture its first
result before any Refresh or Recovery. Require actual Disabled completion and
unchanged original durable actors, catalog and binding. If native stop reads
remain unqualified, retain the finite completion event and original deadline;
do not accept an unknown state as stopped or repeat bootout. Capture any safe
closed state classification without retaining raw native output or credentials.
The portable unknown-state fixture does not identify the earlier native state.

### HOST-01/HOST-02 expired client-account renewal (issue #838)

Ordinary Desktop host discovery and foreground shell/Files preparation renew an
expired, refreshable selected GitHub identity under the existing per-account
lease. Privacy-before-vault preparation remains required for shell/Files.
Before exchanging the original pair, the native store must contain and read
back the existing V2 private record with its expired access retained and refresh
authority removed. The original refresh pair stays in memory only. Publish and
read back a same-account replacement before using it. Cancellation, changed
account/privacy guards, a failed fence, or uncertain exchange/publication must
not retry the original pair, start device sign-in, select another account or
infer missing sessions. Existing legacy account-refresh consumers also retain
this fence so they cannot replay a pair abandoned by ordinary remoting.

Deterministic identity/store/transport fixtures cover same-account renewal,
no-exchange unexpired reuse, failed or lost fence writes, uncertain exchange,
wrong account, failed/lost replacement publication, reopening and guard loss.
Fresh native expired-account discovery, shell/Files preparation, platform-vault
prompt/lock behavior and cancellation/restart remain unqualified until executed
against the controlled accounts. This source change does not establish why a
particular older native identity expired or whether it retained refresh authority.


### HOST-01/HOST-02 initial account credential guidance

Portable actual-worker fixtures distinguish typed missing, locked-or-unavailable,
unsupported/backend and invalid/oversized initial credential reads. Discovery
and foreground preparation retain explicit recovery guidance without starting
sign-in, renewal or another connection. The combined locked-or-unavailable class
must not be described as a proven lock. Check these messages with controlled
native store states, account changes and cancellation; never expose credential
values/references or infer the original Linux failure's bucket. Later uncertain
renewal publication keeps its existing fencing and recovery semantics. Native
message delivery and accessibility remain unqualified.

### HOST-02/HOST-03 fresh-shell home and normal user PATH

On each signed managed macOS, Linux and Windows server, create a fresh generic
shell and connect to a fresh opted-in stopped profile with omitted cwd. Require
the server account home and normal user PATH/tool resolution, including a newly
launched Copilot initial screen, independent of the service cwd and client home.
Check Unix login startup and Windows normal PowerShell profile loading; explicit
custom program/argv/cwd and -NoProfile must remain exact. Reattach an existing
generation across the update and prove its PID/generation/current directory and
state unchanged. This native matrix is pending for this source change.

Automated evidence covers account-default construction, explicit empty/ordered
arguments and cwd, corrected bare executable canonicalization/fingerprint,
HOME/PATH override/Clear preservation, bounded startup/oversized output, and an
actual zsh startup using only a private fixture HOME. These checks neither
restart the production Remote shell nor qualify the managed server matrix.

For fresh generic Unix defaults, verify the actual login shell applies startup
once, rather than receiving a preparation login's already-modified PATH. The
controlled private-home/real-PTY regression records startup side effects and a
non-idempotent PATH suffix, plus explicit-command and frozen-recipe checks.
Linux21's captured extra trailing `/snap/bin` is retained as a mismatch; source
and controlled tests do not identify its actual startup-file writer. Do not
normalize PATH or edit user dotfiles. Repeat the native default-only check on a
corrected frontend/helper cohort before accepting that mismatch as resolved.


### Ordinary remote termination — source qualification pending native checks

For HOST-03 / MOB-06, test the owner’s separate default-off termination setting
with creation both off and on. Confirm a fresh client advertises termination only
when consent is on. A Running HOST-created generic or shared-profile shell offers
**Terminate…**; a stopped profile does not. Review the named confirmation, use
Cancel/back/Escape first and prove the shell survives, then separately confirm
exactly once. Verify only that logical generation ends and other sessions and
saved profiles survive. Imported desktop-bound local shells must refuse.
Close must detach without terminating or placing technical retirement messages on
Profiles. Exercise account revocation, replaced/unknown generation, lock and lost
reply: no automatic End, Create, replacement, input replay or success claim. An
uncertain action retains its original operation for explicit reconciliation.
Portable protected-state/control-channel and layout tests do not qualify native
HOST process termination or physical iOS/Android behavior, and add no matrix case.


### Desktop End failure: finite client evidence

For HOST-03 / DIAG-01, retain the first failed End result and existing diagnostic
log before any further action. Expect the unchanged normal feedback and a
`host.end_failure` event only for the current failed worker attempt. Retain only
stage/class/refusal/I/O-kind, checkpoint observation and issued/resolved flags.
Busy, Unknown and deadline must remain distinct; do not infer active-lease
contention from Busy, or delivery from issued. A failed original capture sends no
End request; a write error still leaves checkpoint presence unconfirmed. Stale,
cancelled or another tab/request must not disclose its completion. No automatic
retry, new operation or reconciliation is part of this diagnostic step. Portable
framed and private-vault tests do not qualify the live signed22 failure or remote
termination itself. Never export raw error text, paths, IDs, credentials or
terminal output to explain this event.

### Native inventory: bounded exact-target observation

The protected-inventory native test keeps its existing eight-second observation
budget and final one-session privacy oracle. A real held per-generation lease
first forces an honest Unknown result for the exact other-owner target. Only
that single target with the expected owner, grant revision, remote-access flag
and unchanged complete nonrevoked Running record may remain pending. An empty
result without that Unknown, an unexpected identity, extra rows, or another
error still fails. No production retry, permission, native effect or timeout
changes. The first merged-main Ubuntu failure returned zero summaries while
its other-owner catalog record remained Running; its actual Unknown/error was
not logged, so this controlled regression does not identify that failure's cause.

### End completion during native registry contention

For HOST-03, the controlled real-lock regression
`end_completion_survives_real_native_registry_contention_after_stop` reproduces
an old terminal Unknown after Stop committed. The corrected completion path
waits for actual registry-lock Busy under the original request deadline,
then freshly proves absence and End permission. The regression
`end_waits_for_exit_when_native_cleanup_precedes_process_exit` also covers an
already-stopped exact generation whose readable registry no longer has its row,
whose lifetime leaf is absent, and whose PID is still present. That cleanup gap
stays pending within the same deadline; it never proves absence or issues another
Stop. Generic lookup, aliases and an absent registry remain Unknown in this gap.
The main-branch Linux native test observed an early Unknown; it did not record the
precise internal branch. This controlled regression reproduces a matching source
race without claiming that historical branch attribution. The companion
`end_completion_registry_wait_keeps_deadline_cancellation_and_unknowns` checks
original-budget expiry, cancellation, malformed registry data, an aliased lock,
and a missing lock without creating it or changing the stopped record.

The signed22 native first End of one disposable shell committed Stop and both
processes exited, but the client returned Unknown and its catalog remained
Ending. The actual lock holder and cause remain unproved. Preserve that first
failure and its original checkpoint; do not Retry, Refresh, reconcile or end a
different generation to hide it. Native qualification of the corrected helper
requires another explicitly owned fixture and a successful first completion.
The earlier failure that left its shell Running/stopped=false remains separate;
initial End admission is unchanged by this correction. These controlled tests
add no matrix case and do not qualify Windows, Linux or macOS native termination.

### Native first-Enable observation: narrow error stages

For HOST-04 / DIAG-01, retain the first GUI result before Refresh or any new
operation. Mac signed 0.17.21's original `final_fence` Busy is ambiguous between
the early already-Transitioning read and the later observation helper; actual
Listening does not identify the failed read. Future finite logs distinguish
`transitioning_final_fence`, `observation_callback`, and
`observation_budget_exhausted`, retaining the outer helper boundary and original
I/O kind/OS code. Use only these content-free fields. Do not infer deadline
exhaustion from Busy or replay Start/Enable for diagnosis. Controlled real-lease
fixtures verify these labels and unchanged effects/error behavior; actual
native attribution and any causal correction remain pending separately.


### Enable and Update host review visibility

HOST-04/06: at a small normal Settings window, open the header **Update host…**
with details collapsed, then with the manual signed-bundle inputs expanded.
The review summary and both actions should become visible without searching
below the fold, with **Not now** focused. Enter must cancel with no acquisition or
update. Reopen, scroll away and repaint: the view must not snap back repeatedly.
Cancel/reopen should reveal once again. Controller/ScrollArea tests cover this
presentation and zero-worker cancellation; native platform/DPI follow-up remains
separate from component trust, stopped update and authorization qualification.
For initial Enable and disabled-host reconfiguration, also open a long Files
consent review in a short window. The explicit Enable and Not now footer must
be reachable immediately, even when the full summary is taller than the viewport.
Not now receives focus; Enter cancels without setup or policy changes. Scroll
back through the complete unchanged summary: later repaints must not force the
footer back into view. Cancel/reopen reveals it once again. Headless coverage
uses both Absent and Present/Disabled; native Mac confirmation visibility remains
to be requalified after deploying this presentation correction.



### Windows/Linux final Enable protected-scope contention

For HOST-04, preserve the first result before Refresh or a new operation. Signed
Windows 0.17.21's service Start succeeded before `final_scope` returned Busy;
Listening40 does not identify the competing lock holder. A corrected frontend
keeps this read and the full approved Snapshot comparison inside the original
native operation's remaining budget, with cancellation before each read and no
Start replay. Require a fresh first result and preserved existing sessions,
settings, registration and Files policy. Mac parent/child behavior and its
separate ambiguous warning are unchanged. Owned source fixtures are automated
evidence only; corrected managed native qualification remains pending.

The positive real-lock/full-Snapshot fixture uses a fixed logical clock with the
same one-second budget, retaining actual Busy-before-release and two fresh reads.
A logical-expiry regression refuses another read even after that lock is released;
the existing real-clock cancellation/deadline/fatal-read cases remain unchanged.
Production supplies the real monotonic clock and original operation deadline.
This stabilizes test scheduling, not a native backend failure or a timeout policy.
The separate revoked-generation fixture forces actual local-End lease contention
before releasing it and uses the existing bounded Busy retry for the same exact
owner/target, requiring StopRequested and retaining revocation/reconsent checks.
The observed CI Busy is preserved; this adds no production stop/retry behavior.
The native temporary-terminal fixture's final post-Detach poll treats only the
exact native 500-ms registry-lock contention result as unavailable, never absent.
Its original five-second wait and 25-ms tick remain; an authoritative empty read
completes it and corrupt/other errors still fail immediately. A real held-lock,
release and corrupt-checkpoint regression covers that distinction. Earlier Stale
cleanup messages in the first CI failure are retained without a causal claim.


### First confirmed remote Terminate completion

For HOST-03 / MOB-06, preserve Linux21's first unconfirmed result and expected
unchanged Create/Ensure operation count. On a corrected cohort, use only a fresh
owned shell: Cancel preserves its generation and I/O; one named confirmation
must report success only after exact native absence is observed. Delayed exit,
revocation, generation replacement, cancelled request or unavailable observation
must retain the original unconfirmed action, with no second End or stop replay.
Check original sessions/settings/account bindings and normal frontend drain.
Portable/owned native fixtures do not qualify a managed HOST or physical device.

### Files first-failure diagnosis

DTFILES-01 native account preparation: synchronous privacy monitoring, vault
reads and possible account renewal run on an existing blocking worker, before
host resolution or either Files stream. Closing the tab cancels its request
without waiting for a blocked native call; the actual job retains its existing
connection-budget charge until it drains. Late cancelled preparation cannot
start network work. Worker join failures use fixed content-free feedback.
Deterministic connector-adapter regressions cover nested runtime use by a
controlled SecretStore, actual tab-owner close during a blocked read, retained
capacity through drain, and late-result refusal. This corrects the source's
blocking-in-async boundary; it does not identify the blocked stage or cause of
the separately observed cold Linux Files connection hang. Fresh cold native
connection/cancellation qualification remains pending; no vault setting,
credential fallback or automatic retry is implied.

For DTFILES-03 / DT-07, preserve #883's signed21 upload failure before Cancel
and its original unchanged-state evidence. On a separately admitted corrected
client, retain the first failure details and finite diagnostic event before any
explicit reconnect. A transfer-side timeout/interruption must remain the primary
classification after browsing cancellation; an unattributed cancellation must
not claim a user action or privacy event. Do not export paths, backend error
text or credentials. These source fixtures preserve diagnosis only; the original
native upload cause, cancellation and live grant-revocation acceptance remain
open, with no automatic replay or changed permission policy.
The signed 0.17.24 cancellation check retained a transfer-channel liveness
failure with `locally_retired=true` after one Cancel. The partial was absent,
but the tab disconnected; this is not full cancellation acceptance. The
client correction closes an owned handle at a complete wire boundary within
the original local-I/O deadline. Native preservation of the existing connection
and a later distinct transfer still require qualification; keep the original
failure separately.

### Transient SSH/SFTP key-file import (`AUTH-01`, `AUTH-04`)

In the SSH/terminal-SFTP connection form, saved SSH/SFTP profile editor and GUI
SFTP authentication-required form, choose an owned OpenSSH key file. Verify the
existing hidden key field receives the exact text, the optional passphrase is
preserved and no connection or save starts. Cancel the picker/import; select a
directory, oversized or invalid-text fixture; edit the key/passphrase, change
host/port/user or authentication mode and return, replace the profile/reconnect
form, switch tabs away/back, or submit while import is pending. Every stale or
refused completion must preserve current fields. Close the original window
with a pending picker: another window must not start an additional import until
the actual old worker returns. No selected path or key belongs in diagnostics,
configuration or workspace output. The [23 November Linux native record](../validation/sftp/linux-native-recovery-2026-11-23.json)
qualifies masked import on all three entry points and ordinary primary-form
SFTP authentication/listing on its pinned development cohort. The saved-profile
component cancelled without Save or Connect; it does not qualify vault storage.
Other platforms and the broader refusal/stale/multiwindow checks remain pending;
headless delivery tests do not qualify platform dialogs.


### Mac first-Enable callback snapshot contention

HOST-04 / DIAG-01: retain signed22's first `observation_callback` Busy followed
by `final_fence`, alongside Provisioned23/Listening23. These identify the callback
snapshot boundary, not the lock holder or deadline exhaustion. With a corrected
native host/frontend cohort, perform one separately approved ordinary Enable
and retain its first result plus original sessions, settings, registration and
Files policy. The post-manager callback snapshot may wait only within the
original operation budget; no manager Start, credential work, Refresh or Enable
replay is part of that wait. Cancellation, scope change, fatal errors and
exhaustion remain refusal/uncertainty. A transient callback Busy event alone
is not a final failure; retain the actual completion result as well. Portable
real-lease fixtures do not qualify
this native behavior, repair the old warnings or establish their contention
actor. Use only existing finite stages/kinds; no raw environment, argv, paths,
credentials or terminal content is needed.

### Mac first-Enable parent snapshot contention

HOST-04 / DIAG-01: signed25's first Enable reached Provisioned31/Listening31.
The child recovered from its callback Busy. The parent's separate
`mac_parent_current` Busy produced the first GUI warning. Keep that warning
and the independently successful read-only SDK result as separate evidence.
The corrected parent may wait for the exact scope only within the original
child transport deadline. Retain the first completion result and finite
parent/child stages from one authorized Enable with the corrected signed cohort.
Verify the registered HOST, Files policy and preserved sessions. Portable
lease tests cover the read boundary. Corrected signed26 Mac RO33 and WRITE37
first results are accepted in the [provider component record](../validation/dev-tunnels/files-provider-native-components.json).
These ordinary first results do not qualify forced contention. Preserve the
signed25 warning; its holder and actual later retry count remain unknown.


### Files protected-policy read contention

DTFILES-03 / DT-07: with a corrected authenticated HOST and an approved owned
fixture, retain the first upload result before any Cancel, Refresh or retry.
Portable actual-wire/real-lock coverage now exercises a brief competing policy
read without replaying the upload RPC, plus changed grant, cancellation and
budget refusals. This does not establish the cause of #883's original native
EOFs. Native transfer, intentional cancellation and live grant revocation still
require separate acceptance; no timeout increase or cached authorization is
part of the fix. Preserve existing files, actor generations and first finite
failure details.


### Signed 0.17.24 Files component evidence

Direct server path/link/read-only refusal remains a separate native gate from
GUI validation and disabled controls. The existing controlled SDK now has an
ignored Files-only provider test, with fixed probes behind the bridge `testing`
feature and an exact private fixture; see
[the boundary qualification contract](dev-tunnel-files-protocol.md#opt-in-deployed-boundary-qualification).
Local real-service tests prove correlated remote refusals and unchanged owned
files, plus account/cancellation/deadline and unexpected-acceptance fences.
They do not qualify deployed HOST behavior by themselves; separately pinned
Linux/Mac/Windows provider results and their exact prerequisites appear below.
No live revocation, universal unlink, arbitrary request or new release acceptance
is implied.
Link-upload escape under a write-enabled grant and direct server
reviewed-Delete denial remain outside the read-only SDK slice. A separate
ignored `controlled_github_files_write_server_boundaries` test now prepares
those gates using the same V1 fixture under a reviewed RW/Delete-off grant:
normal zero-byte BeginUpload through the owned escape link must be remotely
refused without chunk/Finish, and a fixed owned-canary Stat/ReviewEntry must
receive remote Denied without Delete/confirmation. Re-read the canary and Ping;
compare all owned root/outside identities and contents before/after. Local
real-service tests cover the wire denials and cancellation/deadline fences;
actual provider-authenticated results are now pinned separately in the
[RO/WRITE component record](../validation/dev-tunnels/files-provider-native-components.json).
It records Linux RO77/WRITE81→original83, Windows RO56/WRITE60→original62 and
Mac RO33/WRITE37→original39, with distinct HOST/GUI/SDK sources. The six fixed
RO probes returned Invalid/Denied, link read/directory/upload returned Io, and
Delete-off ReviewEntry returned Denied without Delete or Finish. Each scoped
run preserved the original actors/canaries and drained its owned GUI/SDK group.
The earlier Mac phase closed at Disabled36; a separate fresh phase completed
WRITE37 and original39 restoration. No old incomplete phase is relabeled.
Existing-ready metadata remains operator admission to the normal connector,
not a noncreating authentication API or broad current-release acceptance.

The [23 November component record](../validation/dev-tunnels/files-native-0.17.24.json)
qualifies ordinary account discovery and a completed 16 MiB Linux upload, plus
Linux-to-Mac download, mkdir, 16 MiB upload and separately reviewed deletion of
the new file and empty directory. Delete Cancel preserved each exact target;
a fresh Confirm removed it. Both apps drained normally and original actors,
catalogs, policy and canaries remained intact. These are scoped components,
not new shell matrix cases or blanket current-release acceptance. Selecting a
`.txt` row did not open a preview and is explicitly unqualified. Intentional
transfer cancellation and live revocation remain separate checks; the successful
transfers do not establish the cause of the original upload failures. The same record also includes the accepted
Linux GUI24→Windows HOST24/48 browse, 97-byte download, 1 MiB upload, mkdir
and file/empty-directory Delete Cancel/Confirm run (private receipt `f2bf2007…`,
175 verified references). Later Windows policy epochs do not require repeating
that accepted graphical component or turn it into a newer-cohort test.

The same signed 0.17.24 record separately qualifies a rendered, read-only
83-byte Markdown snapshot placed as an owned OS fixture, not uploaded through
the GUI. Its subsequent partial-upload Cancel cleaned the test target but
failed connection preservation (#893). That first failure remains explicit;
source regressions and a later corrected-client run must not erase it.


### Held Files stream during reviewed owner revocation

DT-05 / DT-07 / DTFILES-03: the existing opt-in SDK now has one bounded native
entrypoint retaining an ordinary Files connection and canary read handle across
an operator's normal Disable→Files-OFF Enable cycle. Its offline strict-marker
and read-bound tests do not execute a native policy change. See the
[exact held-stream contract](dev-tunnel-files-protocol.md#opt-in-established-stream-owner-revocation).
The previously accepted graphical policy checks were serial, with the client
closed before owner changes, so they do not satisfy this live gate. Keep first
refusal, native OFF scope, unchanged canaries/actors and original-permission
restoration/drain separate. Native execution is pending; no isolated hot-policy,
RemoteDenied, lost-Finish or atomic-publication rollback claim follows from a
transport closed by supported Disable. No retry follows the first failed read.


### Mobile character controls with matching physical keys

MOB-02: deterministic regressions cover LF/CR plus physical Enter/NumpadEnter
through the character fallback and actual mobile raw-input hook, retaining one
adapter-mapped press and unchanged release/repeat/modifier events. Unknown
physical LF/CR still uses one fallback. Character Tab with physical Tab also
retains one adapter press, while unknown-physical Tab and nonmatching pairs
retain their fallback. Native Android raw
event provenance and a corrected-client native run remain pending. This does
not establish the cause of the aborted Android collector input observation.


### Android→Linux creation OFF and ON, attributed native cases

The [creation-OFF](../validation/dev-tunnels/android-client-linux-native-off.json)
and [creation-ON](../validation/dev-tunnels/android-client-linux-native-on.json)
records qualify two complete pinned cases for DT-02 / DT-05 / DT-07 / MOB-02.
Android source `150c8371`/runtime24, signed Linux GUI/HOST24 `697daa9a`, supporting
SDK `ab2904e8` and Copilot1.0.112 remain distinct. Normal saved-account discovery,
genuine Gboard input, same-tab foreground reattachment and exact saved AttachOnly
reopening passed. Two actual54×24/54×47 raw-query pairs retain ten single replies
including cursor/palette and restored terminal/descriptor flags, with fresh
local/remote TUI screenshots. OFF uses the old retained dash generation; ON
verifies one new host-default Bash login shell starts in HOME. Raw LC_ALL,
font/scale/chrome and zero-MCP-server wording differ; no normalization or pixel
identity is claimed.

OFF retains its first pending-input abort and pre-HOST SDK account-confirmation
failure; later ordinary discovery precedes the separately accepted SDK pass,
without proving renewal or either failure's cause. ON records one UI Created
receipt and four SDK Resume receipts only, then clean original-OFF restoration91,
all original22 plus new2 actors, full catalog/49operations and normal drain.
Tall Android Copilot normal UI quit remains unqualified; separately authorized
exact-owned pidfd SIGINT cleanup preserved idle Bash. The historical private
ledger is retained with its recorded PID absent, not a live private-shell proof.
The later PR902 corrected26 APK was not used in either case. These accepted
Linux components remain two accepted mobile cases. With the Android→Windows
and Android→Mac pairs and later iOS records below, current totals are 24/24
(desktop 12/12, Android6/6, iOS6/6), with no partial or unstarted cases.
Historical Android text and ON navigation differences and qualification of one
combined release remain open; functional counts do not claim identical visuals.


### Windows reviewed Files restoration after historical Task failure

HOST-04 / DTFILES-03: #904 records an original Files policy committed while
native registration retained Files OFF and setup failed before worker start.
The Task's old nonzero result is historical, not a new worker crash. Portable
Task-runner coverage now permits reviewed policy projection for an authenticated
Ready Task without live instances while retaining Failed status/history and all
lease/authority checks. It does not establish the exact native failure cause.
A corrected GUI must still qualify one normal stopped review/first Enable with
matching authenticated helpers, preserve Task history/catalog/actors, and drain
normally. No Recovery, Refresh, replay or held-stream rerun is implied.


### Android→Windows creation ON, current native ConPTY and matched local references

The [accepted creation-ON record](../validation/dev-tunnels/android-client-windows-native-on.json)
adds one complete pinned DT-02 / DT-05 / DT-07 / MOB-02 case. Corrected Android
`e0d6b6c7`/runtime26 and signed HOST26 `edaceef4` create one named persistent
Cmd `/Q` generation in HOME, using actual versioned26 sessiond and pinned
Microsoft ConPTY/OpenConsole. Genuine Gboard echo, Home/foreground same-tab
reconnection and a saved exact AttachOnly reopen pass. The supporting SDK adds
only two shared and two new-generic same-generation Resume receipts. All old 27
plus intended new 3 actors, six profiles, eleven sessions and 28 operations remain.

Both actual 54×24/54×47 pairs match all ten single query replies and all six
selected environment markers; every raw field matches except labels/timing.
Fresh remote/local Copilot 1.0.112 initial screens have corresponding logical
layout/colors. The local producer is genuine signed GUI24 `697daa9a`, not GUI26;
local JetBrains Mono 10 pt at 192 dpi/2x follows ordinary in-tab font fitting. Android
font point size/cell rectangle was not independently measured. No physical-pixel
identity or combined-current-release pass follows.

The first larger-font local ON pair and absent named profile tile are retained:
standard Local Shell, with proven transient Cmd `/Q`, HOME and pinned runtime,
produced the accepted references in an account-free isolated configuration.
The final short nonce `aw74loff1` was reassigned ON before execution, not an OFF
report. No reserved OFF local pair was captured. Tall Gboard Return initially
did not commit the reviewed trust/quit control; one existing Extended Keys Return
completed each, and both CLI processes exited normally. No input-failure cause
or speculative fix is inferred. All owned local CLI/Cmd/GUI/Job/supervisor,
mobile/emulator and SDK groups drained; original catalogs/fixtures and peers
were preserved at acceptance. At this case’s acceptance, counts were
15 accepted / 4 partial / 5 unstarted,
desktop 12/12 and mobile 3/12. The OFF case below advances the current totals.


### Android→Windows creation OFF, attributed policy and current-runtime parity

The [accepted creation-OFF record](../validation/dev-tunnels/android-client-windows-native-off.json)
completes one pinned DT-02 / DT-05 / DT-07 / MOB-02 case through explicitly
separate components. Windows72/shared `7946` mobile and SDK checks prove
shared/private/stopped policy behavior, including exactly two same-generation
Resume receipts and no Create/Recreate. Its legacy sessiond12/Inbox console
first result remains incomplete: three replies counted, seven OSC observations
absent. These are historical facts, not current26 capability results.

Windows76 fresh parity uses the already-existing owner-authorized HOST-created
`3c35` generic generation, created earlier under ON74. It is not a shared server
profile. Genuine Gboard I/O, foreground reconnect and saved AttachOnly reopen
pass under disabled creation with no Create/Ensure/End or SDK replay. Both
fresh OFF 54×24/54×47 query pairs match all ten single replies and six
environment fields, differing only in case/timing. Four distinct original OFF
Copilot images show fresh initial logical layout and palette; no ON asset is
reused. Genuine local GUI24 references remain separate from Android26/HOST26.

The immediate Return/hide pending-line observation and effective later delivery
gap/Extended Keys Return remain attributed without a cause claim. Local 10 pt at
192 dpi/2x and Android backdrop measurements are distinct; Android point size/DPI
remain unmeasured. No pixel identity or uniform-server-snapshot claim follows.
Original creation-ON/RW/Delete policy is restored by FIRST Enable78, all prior
actors/catalog/operations and peer fixtures preserved, and owned GUI/CLI/Cmd/
Job/input/SDK/mobile/emulator groups drained in their respective phases.
At case16 acceptance, totals were16/24 (desktop12/mobile4), three partial and
five unstarted. The Mac pair below advances the functional totals; exact visual
text and combined-release qualification remain separate.


### Enable completion report freshness

HOST-04 / DIAG-01: after one ordinary Enable, retain its first process result
and reported runtime status without Refresh. Completion makes one best-effort
protected status read after setup/start guards are released; only matching full
scope and uncancelled history may enrich the display. Missing, contended or
changed observations preserve the committed startup result. This is not a wait
for Listening or endpoint readiness. The portable regression covers journal
publication during completion; corrected signed native UI evidence remains
pending. No setup/Start replay is part of observation.


### Android→Mac ON/OFF functional cases, exact visual text still open

The [ON43 record](../validation/dev-tunnels/android-client-mac-native-on.json)
and [OFF45 record](../validation/dev-tunnels/android-client-mac-native-off.json)
add accepted pinned functional cases17/18. Android26 APK9796cb24/sourceef0613d
retains UID10232/data; genuine Mac HOST/current sessiond and local GUI26 use
edaceef4. Cached SDKab29/656e remains a separate producer. ON creates exactly
one named current26 `/bin/zsh -l` generation in HOME; Gboard I/O, same-tab
foreground reconnect and saved exact AttachOnly reopen pass. OFF reuses that
existing account-authorized generic with no Create/Ensure/End. ON SDK adds
four same-generation Resume receipts; OFF adds two shared Resume receipts and
refuses private/generic/stopped negatives without allocation. Original14 plus
new2 actors and catalog/fixtures survive; original ON47/manual/terminationOFF/
FilesRWDelete and display mode10 are restored, with normal owned drains.

All four fresh54×24/54×47 query pairs match every report field except case/time,
including ten single replies and six environment fields. Local references use
explicit zsh login/CWD, 11pt/1× and real ordinary CUP cursor alignment. Android
ON tall initial screen was resized to verified54×47; its launch grid remains
unqualified. Uncommitted Gboard Return drafts and effective Extended Return,
first SDK account-confirmation refusal and later normal directory prerequisite
change remain retained without cause or automatic credential-repair claims.

Exact Copilot text remains open: local CWD label omits `r22` and MCP wording
differs despite identical actual CWD, reported environment and nonexported
COLUMNS/LINES. OFF initial/later frames remain byte-identical after five seconds.
Main layout/palette are comparable; exact body text, physical pixel identity and
combined-current-release qualification are not accepted. The fd2 observation
is unclassified: a pathname-only observer did not retain its type/isatty/device
identity. Both source spawn paths wire all three streams to one PTY slave; no
product stderr defect or visual cause is demonstrated.

All eight OFF initial/later capture paths are retained. The fresh OFF short
local PNG equals ON bytes, but independent capture provenance distinguishes
ON CLI77987 from OFF CLI90612, its GUI88544/window1345 and phase receipts.
Byte equality is not evidence of capture reuse. All originals are unedited; no
config/vault/credential-reference/private SDK logs are published.
Current totals are 24/24 pinned functional cases (desktop 12/12, Android6/6,
iOS6/6), with no partial or unstarted cases. All six Android and six iOS cases
are accepted on their attributed producers. Historical Android text variance
remains unexplained; current iOS ON and OFF pairs agree after correcting the
earlier ON navigation description from its exact originals.


### iOS→Linux OFF pinned functional case19

DT-02 / MOB-06 / HOST-02: the [case19 record](../validation/dev-tunnels/ios-client-linux-native-off.json)
composes Linux87 SDK OFF service/policy proof with current Linux91/native64
iOS System input, same-generation foreground and saved AttachOnly reopening.
Actual visible app-owned keys and Return produced echo; the built-in UIKit
keyboard was not visible and XCTest custom-mode typing is not qualified.
The d570 iOS binary, genuine signed HOST24 and localGUI24/source697 producers
remain distinct; none is relabeled as the prepared metadata27 build.

Fresh44×34/53×42 query/Copilot pairs have all ten singleton observations,
202 bytes and DSR1,1 equal. Actual LC_ALL is unset remotely and en_US.UTF-8
locally; fonts14/14 and11.5/14, physical dimensions, chrome and rasterization
remain attributed, with no normalization or pixel-identity claim. Four original
CLI captures and four raw reports are included. Two font11 pending-draft
missing-span observations have unknown cause; the initial custom-focus refusal
and first local control-budget refusal remain preserved, without a source-fix
or original I/O-cause claim. Preferences/data, all24 actors/catalog/49 operations,
Linux1024×768 and normal app/CLI/runner/timer drains were preserved/restored.
The case counts as19/24 functional cases, not complete mobile or combined-release
qualification; Mac CWD-label/MCP visual text variance remains open.


### iOS→Windows ON pinned functional case20

DT-02 / MOB-06 / HOST-02: the [case20 record](../validation/dev-tunnels/ios-client-windows-native-on.json)
adds ordinary creation with the corrected protected-original context, actual
System input/foreground reconnect, saved same-generation AttachOnly reopening
and two fresh44×34/53×42 query/Copilot references. The iOS8389 binary was
built from oldbase0e86/tree22dad (runtime26), distinct from signed HOST26/edace
and genuine localGUI24/source697. Prepared metadata27 is not a built or
native-qualified producer. Native original-checkpoint success does not identify
the first generic I/O failure's precise cause or authorize reset/migration.

Root compared every raw field: only case/time differ; all ten singleton
observations,202 bytes, DSR1,1 and six environment fields agree. iOS presets
Large14pt/Normal11.5pt and local10pt at192dpi remain attributed, with corresponding
CLI layout and no pixel-identity claim. Two original iOS PNGs and four original
raw reports are included; the two full-background Windows PNGs remain private
with exact hashes, sizes, phase provenance and local availability. No crop,
re-recording or background screenshot publication is used.

The report-parent ACL prerequisite was corrected once in an empty task-owned
parent using the same existing user FullControl, without access broadening.
Prior probe-exit cause, first control/version/parent refusals and actual doubled
public saved label remain explicit. The local transient Shell autosaved zero
profiles; that is not loss of an original saved profile. No new SDK dispatch
occurred in the local comparison phase. All33 actors/catalog/29 operations
and original metadata/settings survived; app/CLI/Simulator/localGUI/CMD/Job/
input/task groups drained normally. At case 20 acceptance, totals were 20/24
functional cases (desktop 12, Android 6, iOS 2), with one partial and three
unstarted cases. Later accepted cases are recorded below; these results do not
establish a combined-release qualification or built-in UIKit keyboard visibility.


### Native test registry observations during local adoption/detach

DT-02 / HOST-02 automated-fixture correction: local ordinary attachment
adoption/detach observations share the existing takeover classifier. Only the
exact native500ms registry-lock deadline plus the platform fs2 contention
error is an unavailable observation, not empty inventory. The existing
held-lock/release/corrupt-registry regression covers that shared classifier.
The original eight-second eventual window and exact generation/attached-state
predicates remain; unrelated errors panic immediately. Production lock bounds,
creation/resume/adoption, ownership and protocol are unchanged. The first
release27 validation failure is retained; lock-holder cause/duration and a
native product defect remain unproved. The existing real held-lock/release/corrupt regression passed1/1, the actual
ordinary-local fixture passed1/1 and full host_control passed30/30; the focused
ordinary-local run overlaps that full suite. Sessiond all-feature/all-target
strict and formatting checks passed. This is test-fixture qualification, not
a newly observed native holder cause or a production lock-policy change.


### iOS→Windows OFF pinned functional case21

DT-02 / MOB-06 / HOST-02: the [case21 record](../validation/dev-tunnels/ios-client-windows-native-off.json)
uses the exact existing generic8a generation from ON through saved AttachOnly
under current OFF80. It is an owner-authorized HOST-created shell, not a shared
profile origin or creation under OFF. Creation-disabled/private-exclusion/
stopped-shared UI, System and actual app-owned-key echo, foreground/saved
same-generation reopening, two fresh44×34/53×42 query/Copilot pairs, ordinary
CLI exit and HOME/detach passed. Earlier Windows72 SDK shared-resume and
private/generic/stopped/creation-policy negatives are separately composed;
there was no SDK replay, Create/Ensure/End or new profile in this phase.

Both raw pairs agree exceptcase/time, including ten singleton observations,
202 bytes, DSR1,1 and all six actual environment fields. iOS8389/runtime26
oldbase0e86/tree22dad, genuine signedHOST26 and signedlocalGUI24/source697
remain distinct. Different fonts/scale/chrome do not qualify pixel identity.
Two original iOS PNGs and four byte-original raw reports are public; the two
full-background Windows originals remain private with exact hashes, sizes,
CLI/phase provenance and local availability. No crop/re-recording is used.

Original ON82/all33/catalogc265/29 operations and detached writer15 were
restored; the separate Settings-only closure restored all seven iOS metadata
files/preferences and left Simulators Shutdown. Local CMD/GUI/Job/input/task
groups drained, with no VM resume debt. Initial transition observations,
cleanup-reserve refusals and separately authorized conservative local disk
booking (256MiB OS plus8MiB controls, no post-start rebase) remain recorded.
No unknown timing/probe/I/O cause is inferred. The separate future-main
registry-observation test correction is not relabeled as native product
behavior or as the immutable release 27 source. At case 21 acceptance, totals
were 21/24 functional cases (desktop 12, Android 6, iOS 3), with one partial and
two unstarted cases. Later accepted cases are recorded below. Built-in UIKit
visibility, qualification of a combined release and historical Android text
variance remain separate.


### iOS→Linux ON pinned functional case 22

DT-02 / MOB-06 / HOST-02: the [case 22 record](../validation/dev-tunnels/ios-client-linux-native-on.json)
qualifies one ordinary persistent creation under ON epoch 93: one Created result,
no Recreated result, new session `7ec` with generation 1795557643168952202 and a
signed version 24 Bash login shell at HOME. System input, visible app-owned key
input and Return, foreground reopening of the same generation, and two fresh
44×34/53×42 query/Copilot pairs passed with normal CLI exit. Original creation
OFF was restored at epoch 95. A separate later phase saved one new 3a94557e
AttachOnly profile with the actual name `Lab sharedLab shared`, then reopened,
echoed to and detached that exact generation under OFF95. These phases are
explicitly composed; saved reopening was not observed under ON. Earlier Linux epoch 89
SDK ON policy/authorization proof remains separately attributed and was not rerun.

All ten singleton observations, 202 bytes and DSR1,1 agree at both grids. Actual
LC_ALL was unset remotely and en_US.UTF-8 locally. Four original screenshots
and four raw reports are public. The local GUI24 font was at its default 14 points;
iOS used Large (14) and Normal (11.5). Physical scale, rasterization and chrome
differ, without normalization or pixel identity. iOS binary `8389` (version 0.17.26) from old base
`0e86` and tree `22dad`, signed HOST/local GUI 0.17.24 from source `697`, and SDK89 are not
relabeled as public 0.17.27 or as a current production/TestFlight installation.
Built-in UIKit keyboard visibility remains unqualified.

Initial transitional Enable observations, a corrected read-only Windows-field
assumption, one uncommitted touch-key correction and old local seed/display-timer
identity guard refusals remain retained; no unknown cause is inferred. The
original three profiles, other public metadata/preferences, all original 24 plus
new two actors, catalog prefix `a62d` and 50 operations, detached writer 7 at HOME, original
1024×768 display and timer/CLI/GUI/carrier/Simulator cleanup checks passed without
policy or VM debt. At case 22 acceptance, totals were 22/24 (desktop 12, Android 6,
iOS 4), with no partial cases and two unstarted cases. This does not establish
identical overall TUI output, one combined-release qualification or additional
native keyboard coverage.


### iOS→Mac ON pinned functional case 23; original-image review correction

DT-02 / MOB-06 / HOST-02: the [case 23 record](../validation/dev-tunnels/ios-client-mac-native-on.json)
adds one persistent creation under ON47: session `5e40`, generation
1795562989602610768, with signed version 26 zsh running as a login shell at HOME.
System input, app-owned key input and Return, foreground reopening, a new
`c0f39c63` AttachOnly save/reopen with the actual 40-character public name, and two
fresh 44×34/53×42 query/Copilot comparisons passed. All ten singleton observations,
202 bytes, DSR1,1, six actual environment values, PENDIN changes and descriptor
restoration agree except for case labels and elapsed time. Prior SDK ON43 policy
and service evidence remains separately attributed and was not rerun. The cached
iOS binary `8389` (version 0.17.26) from old base `0e86` and tree `22dad` and signed Mac HOST/local
GUI 0.17.26 from `edace` remain the actual producers. The separate production GUI/HOST 0.17.27
upgrade and TestFlight qualification are not part of this case.

Four public original screenshots and four raw reports show that the current
local default 14-point CWD label, including suffix `r22`, MCP wording, body wrapping
and palette agree with the corresponding iOS frames at both grids. Later review
of the exact tall originals confirms that both show Pull requests and an arrow;
the earlier omission description was mistaken. This is an evidence-description
correction without a new native run, not a product fix or a pixel-identity claim. Historical Android 11-point CWD/MCP differences
remain unexplained and are not relabeled fixed. Both isolated local GUIs initially
launched sh as a login shell, then explicitly used exec to replace it with a zsh
login shell in the same owned PTY. No environment-unset normalization or alternate
comparison was used. Remote Large/Normal, local default 14 points in mode 20 at 1×,
chrome, rasterization and top offset differ.

Remote/local CLI, shell, GUI and carrier cleanup and mode 10 restoration passed.
All 18 actors, catalog prefix `7ec3` and 27 operations, original ON47/settings/older records and
the same Windows82 worker and all 33 actors survived resume. All Simulators were
Shutdown and all VMs were Running, without memory-save debt. Initial interpreter,
allocation and geometry refusals, planned tall 468×854 clamping to actual 468×838
at 53×42, and stale final-label wording remain scoped to their authoritative facts.
At case 23 acceptance, totals were 23/24 functional cases (desktop 12, Android6,
iOS5), with no partial cases and one unstarted Mac OFF case. The case below
completes the pinned functional matrix. Built-in UIKit visibility, qualification
of a combined release and the stated visual differences remain separate.


### iOS→Mac OFF pinned functional case 24; functional matrix complete

DT-02 / MOB-06 / HOST-02: the [case 24 record](../validation/dev-tunnels/ios-client-mac-native-off.json)
completes all 24 pinned functional cases. Under OFF49, ordinary discovery and
disabled-creation UI led to the existing c0f39c63 AttachOnly profile and the same
5e40 generation 1795562989602610768 created in case 23. System input, visible
app-owned key input, foreground reconnect and two fresh 44×34/53×42 query/CLI
pairs passed, without Create, Ensure, End, a new profile or SDK replay. Prior
OFF45 service-policy negatives are separately attributed.

Both complete raw pairs agree except for case labels and elapsed time, including
ten singleton observations, 202 bytes, DSR1,1, six actual environment values,
PENDIN and terminal/descriptor restoration. Four original screenshots and four
raw reports are public. Current OFF body text, full CWD, MCP wording, navigation,
wrapping and palette agree at both grids; both tall images include Pull requests.
The older ON navigation description was corrected by reviewing its exact originals.
Android 11-point text differences remain unexplained and are not relabeled fixed. No pixel identity or identical overall TUI output is claimed.
The local OFF PNGs are byte-identical to the corresponding ON local PNGs, with
separate fresh OFF source captures, CLI identities, raw reports and phase proofs
retained. No crop, reconstruction or private production/control capture is used.

Cached iOS binary `8389` (version 0.17.26) from old base `0e86`/tree `22dad`
and signed Mac GUI/HOST 0.17.26 from `edace` remain the actual producers.
Local default 14-point references used zsh-l
in the same owned shell PID from real HOME, without environment normalization,
at temporary mode 20/1×. Remote Large/Normal, physical scale and chrome differ.
This is not public 0.17.27/TestFlight or physical-device input qualification; built-in
UIKit software-keyboard visibility remains unqualified.

The [Simulator keyboard menu follow-up](../validation/dev-tunnels/ios-keyboard-simulator-menu-0.17.26.json)
reopened the same saved Mac HOST51 session and visibly reached Device → Keyboard.
Toggle Software Keyboard returned success from Accessibility. The UIKit keys
remained hidden in both the immediate and settled frames, so no key input or
keyboard handoff ran. Ordinary Disconnect preserved the same generation, all
18 protected actors, the 27-operation catalog and all seven iOS metadata leaves.
All Simulators shut down. Verify that the UIKit keys are visible on a physical
iOS device before running the Built-in and Terminal keyboard handoff.

Original ON51 reached Listening on the first Enable. All 18 actors, catalog prefix `7ec3` with
27 operations, detached writer 11 at HOME and all seven iOS metadata leaves were
preserved; all 13 Simulators were Shutdown. Windows82 resumed with the same
worker/task and all 33 actors, catalog prefix `c265`, 29 operations and writer 15. Normal GUI/CLI/zsh exit,
independent mode 10 restoration and one removal of stopped registrations were
verified at the closed case boundary. The tall display carrier exit 1 and first
strict drain refusal are retained: its finally transaction and independent
CoreGraphics/native/PTY observations proved restoration and cleanup. A later
post-owner TypeError is also retained; read-only verification supplied final
preservation without repeating owner input. A separate later TestFlight memory
booking is outside this closed case and has its own restoration obligation.

Current totals are 24/24 (desktop 12, Android 6, iOS 6), no partial or unstarted
cases. These are accepted pinned functional cases across attributed cohorts,
not one current combined-release or global pixel/visual qualification.


### Native cursor hover: pinned Windows, Mac and Linux components

NP-01 / NP-02 / CP-09: the [native cursor hover record](../validation/native-cursor-hover.json)
keeps the previously accepted ten Windows GetCursorInfo/LoadCursor observations
separate from the Mac and Linux components; no platform is qualified by another
platform's result. Hover is accepted on these cohorts; broader window-chrome, drag and other-DPI
validation remain pending. PR #818's implementation is already merged.

On the native arm64 macOS host (observed 27.2.1), installed signed GUI0.17.27
from source `feddda29` showed an arrow in the interior, horizontal glyphs at the
left/right edges, vertical glyphs at the top/bottom edges, the corresponding
paired diagonals at all four corners, and an arrow after return. Ten native
window captures used nine move-only events and no other input. All PID/birth/
image/window/foreground/topmost/pointer guards passed; the original pointer,
foreground and unchanged 1000×1277 window geometry were restored. This qualifies
hover at the observed 2× scale, not dragging, resizing, other DPI or a global
current-release claim. No stock/private cursor-constructor identity is inferred
from the visual glyphs.

The ten public images are explicitly **derived cursor ROIs**, copied from
reviewed, pixel-preserving regions of the native captures. Each records
its exact canonical pixel rectangle, decoded dimensions, source SHA-256 and
byte size. Every decoded ROI pixel equals the corresponding canonical region;
there is no scaling, color conversion, repainting or reconstruction. Full
production Settings captures stay private, with only hashes, sizes and local
availability published. No personal paths, account/workspace names or private
production content are included.

Earlier within-window crops clipped the glyphs and remain unclassified; they
are not reported as wrong shapes. The earlier system AX getter failed before
input and its cause remains unknown. No app/helper/runtime change, new framework,
TCC or OS-permission change was used to obtain these observations.

On Linux/X11, cached genuine GUI0.17.24 from source `697daa9a` showed the
interior arrow, both edge axes, all four diagonal pairs and the returned arrow
in ten native 24×24 cursor samples. The 752×516 window and 1024×768 display
were unchanged. Normal GUI exit and supervisor/unit/cgroup drain passed; the
original pointer and foreground were restored, and Linux95's protected actors,
catalog, policy and fixtures were preserved. The helper was pinned separately
to lab source `06fe82b7`; this is not a current combined-release claim.

The ten Linux PNGs and original native ARGB files are published unchanged.
Decoded PNG bytes equal the original ARGB-to-RGBA channel permutation, retaining
premultiplied channel values. Shapes are visually classified from the native
pixels, without relying on a cursor name or reconstructing a glyph.

The original Linux controller **failed its postcondition after all ten cursor
observations**: a caller import without `-B` created a 63,414-byte bytecode file
with 65,536 allocated bytes. The observations and positive restoration are
accepted separately; the whole controller phase is not reported as passing or
bytecode-free. A separate caller-only correction added `-B` to the existing SSH stdin argv.
An actual guest Python 3.12 cold import failed without it (one bytecode file)
and passed with it (no bytecode); native and process APIs were forbidden. This
qualifies only that caller correction, not the original failed phase. No native
replay, resize/drag or other-DPI qualification is implied.


### Native narrow desktop host inventory

The [narrow inventory record](../validation/dev-tunnels/desktop-narrow-inventory-native.json)
qualifies signed Mac GUI0.17.26 against the distinct Linux HOST0.17.24 at policy95.
At 375×838 logical pixels and 1× scale, the retained account populated the host
directory and one ordinary host selection displayed existing session rows. The
Running row and Refresh sessions, Save as profile, Connect and Terminate controls
fit inside the narrow pane. No session target or session action was selected.
Normal GUI/helper/supervisor drain, original display and geometry restoration,
account/profile preservation and both hosts' actor/catalog checks passed.

The full original remains private because it includes unrelated background
windows; its name, size, hash and local review availability are recorded. Creation
forms, other cohorts/scales and mobile pixel identity remain outside this check.
The earlier Mac self-host Busy refusal remains unexplained under #922. A temporary
375×378 ordinary-wheel UI fixture passed once and was removed; it is diagnostic
evidence, not a retained automated regression.

### Scoped iPhone Files recovery and Simulator folder attempt

The [attributed native record](../validation/dev-tunnels/files-native-boundary-recovery-components.json)
records the user's current iPhone report: Files opened, then opened again after
one 15-second lock/unlock and explicit Reconnect following normal same-identity
HOST29 recovery. The EOF cause and a permanent cure are not established.
A separate `d596c9f1` Simulator run reached Linux Files Ready, but its one name
entry failed with XCTest NoKeyboardFocus: caret/empty field, no software keyboard,
and Create disabled. It made zero Create/duplicate attempts; Windows was not
attempted. Normal close and preservation passed. Actual iOS Linux/Windows
folder creation remains unobserved; this is not a proven product focus cause.
A later d596/R9 visible-key attempt opened Files on both servers, but each
single field tap showed no software keys. Neither sent a Create or duplicate
request. The owner subsequently accepted the existing component coverage and
deferred these direct checks without requiring physical-phone validation for
the current item-25 closeout; they remain unobserved.

### Scoped iOS Local Delete integration

MOB-13: a private arm64 Simulator `host-clients` artifact at `e5b582ed` passed
Local Delete review, Cancel and fresh Confirm for a newly owned 31-byte file and
empty folder against Linux HOST24/epoch95 with Write/Delete ON. Independent
checks proved exact preservation after Cancel and exact absence after Confirm;
no external cleanup removed either entry. Original Documents files, metadata
and retained preview copies were preserved. Remote OFF-grant independence has
separate automated composition coverage. In a separate API37 run, the
0.17.30 Android development APK passed Local Delete Cancel and fresh Confirm
for an owned 31-byte regular file and empty folder against Linux HOST24 with
Write/Delete ON. The scoped iOS Simulator/Linux RO107 run above adds native
OFF-grant evidence. A separate Android/Linux OFF-grant component verifies the controls, download and Local Delete; wider native cases remain pending.
[Android component record](../validation/dev-tunnels/mobile-files-android-native-components.json)

The [component record](../validation/dev-tunnels/mobile-files-ios-local-delete-native.json)
retains the optional remote-name context refusal before tap/type and the final
Windows SSH-observer timeout. Both suspended VMs resumed, all Simulators shut
down, and macOS/Linux preservation checks passed; final Windows process
preservation remains unverified. No remote mkdir, keyboard-focus fix, complete
pair, current-release or broader lifecycle qualification is implied.

### Allowed location and Start in (source increment; native pending)

DT-05 / HOST-04: while Disabled, review one Allowed location and optional Start
in separately. Blank must retain the historical allowed-root start. Review an
absolute child and `~` for the registered computer OS account; outside, missing,
inaccessible, ambiguous and link paths must refuse without widening consent or
creating folders. A helper lacking `capabilities files-start` must refuse an
explicit start field before cloud setup or native service changes; an omitted
field must preserve older-helper compatibility. Disable/update/migration must
retain the exact root/start/write/delete policy. Existing signed native root
consent does not qualify this new initial-directory choice.

DT-07 / MOB-11: connect Desktop and iOS/Android to an advertised start directory,
verify first listing is that child, Up reaches virtual `/` and stops there, and
physical root/child labels never become request paths. An older server starts
at `/`. Revoke the account/policy during opening and require no stale metadata
or initialized view. Start becoming unavailable must refuse that Files opening without creating it
or falling back; unrelated HOST/shell startup must still work with a valid
allowed root, and an explicit authorized root browse must remain possible.
Malformed protected policy remains refused normally. Explicit `/` includes
supported subordinate local mounts under existing permissions/security gates;
Windows unsupported mounted-folder/reparse cases remain refused. No all-volume,
link-following or complete mobile-pair acceptance is implied. These new native
cases remain unrun; existing attributed Files components retain their own limits.


### Explicit Allowed locations and independent Start in (native pending)

DT-05 / HOST-04 / HOST-06: review one to eight absolute allowed locations while
Disabled, retaining the existing global Read only/Read and write and separate
Delete choices. Review Start in independently, including `~` for the registered
host OS account. It must resolve within the reviewed union; reject malformed,
outside or ambiguous values before effects. An omitted legacy start retains the
old behavior. With several locations and blank Start, verify the review names
the selected root or the chooser, depending on the selection. Enter a child
inside a nested location and verify the review shows both the initial path
and the Up boundary. A Start-only edit of a legacy grant must retain the
singleton read rules. The new allowlist review explains ordinary-data reads. Verify
normal reconfiguration, stopped update and native registration preserve the
whole policy, including Start in. Old helpers/clients must refuse the explicitly
new scope before setup effects or metadata disclosure. Source serialization
bounds, including the unchanged pending-journal limit, do not qualify these
native registration/update cases.

DT-07 / MOB-11 / DTFILES-01/02/03: use controlled Desktop and mobile clients to
select each available location, start at the advertised child and display full
physical paths. Up stops at the selected root; the existing Remote menu returns
to Allowed locations. No opaque selector appears in breadcrumbs, delete review,
preview/editor locations or transfer labels. Offline locations remain unavailable.
At 360/375 points preserve normal insets, 44-point controls and several file rows.
Switch locations while work is queued: jobs, reviews and handles retain their
original root and destination; selection never retargets or replays work.
Revoke the account/grant and require inert controls and hidden retired metadata.

Qualify ordinary contained reads through supported Unix subordinate local mounts
and shared data directories using owned fixtures, including OS denial, unsafe
object types, raced replacement and retained-object checks. An explicit root
substitution must refuse, including a same-inode Linux bind cover with a different
mount ID. Exercise Linux regular-file reopening with a procfs mount from another
PID namespace using an owned fixture. Verify macOS local APFS/nodev with ownership
ignored can serve supported reads and refuses Mkdir, upload staging and Delete
review. Verify Linux refuses mutations through an unsupported subordinate
filesystem and supports the permitted control. On Windows, test local NTFS
identity and root replacement and verify ReFS and reparse/mounted-folder routes
are refused. The Windows-only production-service regression
`rooted_files_list_native_af_unix_as_unsupported_without_opening_data` creates a
real SDK AF_UNIX socket file under an owned private NTFS parent, closes the
socket before listing, verifies its native tag and retained identity, and
requires an Unsupported/read-only row plus file/directory read refusal. A
regular canary must still list and read, and exact owned cleanup must succeed.
The [attributed native record](../validation/dev-tunnels/files-native-boundary-recovery-components.json)
records required Windows CI execution at source `a34db798`, tested head `f0af45b7`:
AF_UNIX refusal/control/cleanup passed, and the separate owned-image case passed
actual NTFS-mounted-child and ReFS OS read controls, production refusal and an
ordinary NTFS read. Both exact images detached and owned cleanup passed. The
VolumeGUID parser regression passed on Windows. These qualify backend cases,
not deployed GUI/mobile workflows or the blocked Linux mount-identity case.
The earlier volume execution's unlabeled Invalid remains a separate failure;
its exact operation and payload, and therefore its cause, remain unproven.

Missing locations or Start in must leave unrelated HOST/shell
service available. Move or replace a parent after staging upload or reviewing
Delete and verify further writes/publication/deletion refuse with recovery
and originals preserved. Mutation controls and failures must reflect current
eligibility. Existing grants and OS
permissions must not be broadened for a test. The user's `/` plus `~` example is
not consent to change the production HOME grant. Separately pinned native
allowlist client components retain their recorded scope; wider mount, race and
account qualification remains pending. Isolated macOS API and in-process
components are not whole-product acceptance.
The opt-in ignored component
`filesystem::tests::macos_noowners_allowed_location_reads_and_refuses_mutation`
requires `FESTERM_MACOS_NOOWNERS_TEST_PARENT` to name an existing dedicated,
quiescent directory controlled by the operator, below an already-mounted local
APFS/nodev/noowners volume. It checks the production macOS floor and actual held
mount flags, qualified pre-mount ancestors, raw OS mkdir/write controls, a Files
read, and denied Mkdir/upload staging/Delete review with grants enabled. It uses
exclusive tiny names and exact identity/content cleanup; unexpected objects or
changed identities retain a reported fixture debt. It changes no mounts or OS
permissions and does not use recursive shared-volume cleanup. Mode/UID on a
noowners mount do not prove inter-user exclusivity; the operator must exclude
other writers, and check-then-unlink is not an atomic name-replacement defense.
The optional shell suite runs it only with the explicit parent; a requested run
fails unmet native prerequisites. A [pinned macOS 27.2.1 native run](../validation/dev-tunnels/macos-noowners-files-native-component.json)
passed this exact component once on an existing local APFS/nodev/noowners
mount: raw OS mkdir/write/read and Files read succeeded; Mkdir, upload staging
and Delete review were Denied without effects. Exact child and parent cleanup
left no fixture debt. This supplies only the mounted in-process Files component;
HOST/client, VM, alias/race and whole-#938 qualification remain pending. Other mode/ACL
conditions may also refuse strict mutation; the test does not claim exclusivity
of the noowners cause.

A separately attributed follow-up in that macOS API record ran the current
production directory advisory once on the operator's existing noowners volume:
`OpenReadableDirectory` returned `read_only=true`, ordinary read succeeded, and
Mkdir, upload staging and Delete review were Denied with global grants enabled.
The raw OS write control and exact cleanup passed. This is in-process API
qualification, not a deployed HOST/client visual check.

A [Linux production reopen component](../validation/dev-tunnels/linux-foreign-procfs-native-component.json)
ran the same source-pinned binary once in the ambient PID namespace and once
in a distinct PID namespace with the original procfs, user and mount namespaces.
Each invocation matched its own original object and read the expected 13 bytes;
the foreign test process itself reported PID 1 while procfs identified its outer
PID. The candidate executed as UID/GID 1000 after capability removal and
`no_new_privs`. The marker-only test adaptation, isolated lock graph, initial
lock refusal and clean closure remain attributed. This does not qualify a
same-inode bind cover, unsupported subordinate mount or deployed HOST/client.

A separate [Linux Desktop to Mac HOST component](../validation/dev-tunnels/macos-noowners-host-client-native-component.json)
connected before an owned APFS/local/nodev/noowners volume was mounted beneath
the unchanged allowed root. Refresh discovered it; private `0700` and shared
`0770` Markdown files rendered in actual preview. One 48-byte shared-file
download matched its source hash, and normal Local Delete restored the empty
destination. One offered New directory attempt was Denied without a new child;
this does not isolate noowners from cross-device refusal. Normal image disposal,
client exit and all three original host checks passed with no remaining debt.
The record preserves the earlier historical-host selection failure and fixture
eligibility correction. This is a pinned HOST/client component, not another
mount matrix, mobile, current-source or combined-release qualification.

The server's readable-directory advisory now reuses strict current-parent
qualification, so an otherwise readable shared or noowners directory can disable
mutation controls even when the configured root qualifies. Regression coverage
must retain a readable shared-parent case, a qualifying private control and
fatal request-budget checks. The native component above used the older advisory:
its offered New directory and server refusal do not qualify the corrected
control visually. A separate Linux-client/Mac31 component passed private→
shared0770→private Upload/New directory control state and read-only tooltip,
with the same Local public file selected. Reuse that scoped visual with the
accepted noowners API and older mounted reads/refusal; no repeat transfer or
whole mounted-volume matrix is needed for this advisory-control check.

The new macOS scope currently requires the qualified 27.2.1 containment
boundary. On older macOS versions, verify explicit refusal before setup effects
and preserve legacy singleton operation; do not substitute a weaker lookup to
make a native test pass. The dedicated Mac VM reports 27.2.1; the last observed
main CI Mac runner reports 26.7.2, so its unsupported-platform result is separate
from positive native qualification.
The helper's `files-locations` capability now uses that same native floor,
rather than compiled protocol support alone. The actual CLI regression checks
the platform-dependent boolean without creating host state; the existing
helper-admission regression checks that unsupported replies cannot reserve
consent or alter native services. The separate HOME test proves runtime refusal
on an older platform, not the earlier setup-admission result. Base, Start and
legacy singleton capability checks remain separate.


For DTFILES-05 / DT-07 and MOB-11, the scoped corrected iOS result above
covers Start unavailable before fresh opening and explicit same-host recovery.
Apply the remaining native checks to an owned Start directory. Remove or
rename it and verify that default opening refuses. Also exercise removal after
Start metadata succeeds but before the first listing. **Choose location…** must authenticate the original
account, stable host, key, installation and principal before showing current
locations. The first folder request follows explicit selection of an available
root. With a missing or changed identity, require normal host selection. Legacy
hosts, malformed metadata and account/guard failures refuse clearly. Preserve the
original directory and all unrelated data. Portable framed and rendered fixtures
do not qualify this native recovery case.


Read-only link preparation for DTFILES-02 / DT-07 and MOB-11 provides native
metadata helpers and component tests. Strict/legacy operations retain link
refusal; qualify the separately negotiated client path extension below. Positive macOS 27.2.1 and
Linux retained-link extraction prerequisites do not qualify a resolver or user
workflow. The standalone Windows probe timed out with no output; protected state
was preserved, but its extraction result is unknown. Run the repository's actual
Windows NTFS primitive tests, including reparse edit controls, before accepting
that junction component. Native Windows symbolic-link qualification additionally
requires relative-file and absolute-directory controls, original-target identity
preservation and exact no-follow cleanup. A local privilege deferral is not a
positive native result; required CI must run both forms without changing OS
permissions. Mac private-parent metadata qualification must include an owned
actual OS Home fixture, complete ownership-enforcing private ancestry, fresh
root/parent checks, stale proof and raced-FIFO refusal. The existing NODEV route
and ordinary regular-file regressions remain required. These native metadata
components do not qualify client link navigation. Later link-read qualification must use two allowed roots and an
outside canary, exercise directory and regular-file aliases across the union,
refuse outside intermediate hops before traversal, and verify alias/descendant
writes and replacement proofs remain refused even after path cutover to the same
object. Retain same-handle page/chunk checks, account/root retirement and existing
limits. No grant broadening or OS permission changes are part of these checks.


DTFILES-02 / DT-07 / MOB-11 read-only alias extension: on each supported host,
use owned fixtures in two allowed folders and an outside canary. List file and
directory links, enter a directory link and download/preview a linked file.
Show directory links as folders, propagate read-only access to descendants,
preserve the original virtual alias in queued paths and show full host labels.
With Write/Delete enabled, refuse alias upload, mkdir, Delete and replacement
proof, including a same-inode name cutover; direct allowed targets retain their
normal supported operations. Unknown, outside, ungranted intermediate, dangling
and looping targets remain unavailable. Directory metadata must come from the
same opened cursor as its pages. A cancelled, exhausted or invalidated cursor
must release native resources and remain closeable without replay. Change a
root/alias/parent between pages or chunks and verify no further disclosure.
Revoke the account/grant and verify inactive metadata and controls retire.
Qualify owner and runtime alias Start without default fallback, while old clients
keep strict refusal. Capture desktop and mobile views with several ordinary rows,
read-only aliases and an unsupported entry; an unreadable ordinary file must not
prevent listing its allowed parent. Native whole-workflow and mounted-volume
qualification remain pending; the focused in-process suite is not a replacement.

Resource qualification for that extension must include repeated `dir/..`
witnesses, deep ordinary directories, adjacent alias rows across short pages,
and several simultaneously held reads/cursors. Popped witness identities are
coalesced, not silently replaced. Keep per-request live and retained stream
native descriptor costs within 48, including two Unix iterator descriptors and
conservative native scratch. A graph can hit that resource limit before the
maximum eight hops. One resolved alias per page reduces peak resources; the
existing 1024-page Desktop snapshot bound can therefore refuse an alias-heavy
folder before its entry limit. This is a documented availability tradeoff, not
permission to publish partial output on actual resource/fence failure. Verify
runtime Start does not renew its original deadline/token and that leaf `file/`
or `file/.` payloads never become ordinary file reads. Reserved host staging
prefixes remain inaccessible through both relative and absolute aliases.


### Automatic host maintenance and live export (ADR 0091)

DT-05 / DT-08 on-demand repair: on an isolated signed installation, press
**Diagnose & repair** with access off and no installation; verify it stays off
without a download or native setup. On an approved stopped host, verify a single
host restart while durable shells retain their identities. Exercise Starting,
missing history, changed protected scope and Cancel/Off during observation.
With older components or edited permissions, verify the visible Cancel-default
review appears without opening Details, names interruption and every grant, and
does not mutate before Confirm. Verify unknown native effects remain failures
and exact-operation recovery never substitutes another signed release.
For an interrupted upgrade that has reached CleanupPending, verify Diagnose
shows the saved interruption without paths or release strings, and the top-level
Review cleanup action opens Cancel-default confirmation without opening Details.
Confirm retries only that exact host: it cannot Disable, Enable, Start or launch
a saved local profile. If cloud presence remains, verify independent provider
review is offered without a DELETE; if authenticated absence is verified, verify
Removed and that the next launch neither enables a host nor starts a shell.
Matching stale maintenance metadata may retire at that point; foreign or
unreadable records remain. Controlled native/GUI and real-provider cleanup
qualification remain separate from the deterministic routing and journal tests.

HOSTSETUP-01 / HOST-02 / HOST-04 / HOST-06 / DIAG-01 Windows restore: on an
isolated signed Desktop installation with a matching still-present tunnel,
removed Task Scheduler registration, stale same-host maintenance intent and
a retained stopped saved profile, verify startup does not reinstall or enable
anything. Diagnose offers both reviews; Cancel leaves cleanup pending. Confirm
**Restore with access off**, verify a single current signed stopped task for
the same account/binding, unchanged saved profile and other durable sessions,
and no provider create/delete or remote listener. Explicitly connect the
original saved profile while off, then separately review Enable and verify
real same-tunnel attachment. Interrupt before and after registration and
confirm only an exact reviewed retry resumes it. Offline, absent or changed
tunnels, pending native updates and a Removed installation must not restore.
Model coverage does not replace signed Windows Task Scheduler, native
credential store, provider, or confirmation usability evidence; those are
pending.

DT-02 usability: Profiles shows Search/New Profile without a repeated heading;
its compact Dev Tunnel profiles entry still opens the offline recipe list at
wide and narrow desktop widths. Controller/structural cases are automated;
fresh installed native and assistive-technology usability evidence remains
pending. Headless captures cannot qualify cloud reachability or native vaults.
Structural tests cover the shared visible keyboard-focus outline, disabled
Diagnose during consent, changed-setting disclosure and cancellation feedback.
Native keyboard order, focus return and screen-reader delivery remain pending.
The independent UI review also measured a pre-existing shared affirmative-button
contrast shortfall (white on `ACCENT_ACTION`, 3.924:1 versus 4.5:1 for normal
text). Its visual-system correction remains a separate DT-02 usability follow-up;
this workflow change does not introduce a local color override.

Start completion component coverage uses
`desktop_remote_access_start_post_effect_history_contention_resolves_without_replay`
and `desktop_remote_access_start_completion_retains_absolute_bound_and_strict_failures`.
They exercise real history-lock contention and strict deadline/scope/cancellation
cases through the production completion helper. These are not attribution of an
earlier installed checkpoint failure; native update, final journal settlement
and next-launch recovery remain separate checks.

HOST-03 synchronization component coverage:
`native_adopted_terminal_rejects_oversized_history_sync_without_disconnect`
uses an owned daemon to verify local refusal above the 512 KiB live history
limit and a later resize receipt on the same connection, without shell input.
The opt-in regression does not qualify an installed relay/GUI stream or explain
a native EOF; those remain separate DT-05 checks.
`native_adopted_terminal_rejects_oversized_resize_without_disconnect` covers
local rejection of a 292×64 SDK resize and a later supported resize on the same
connection. The headless `maximum_dimensions_caps_backend_resize_and_preserves_unconstrained_viewport`
test checks a large viewport, no repeat resize after acknowledgement, and an
unconstrained control. Native DT-05: at a wide desktop or tablet viewport,
connect, type, zoom and resize without disconnecting; verify the reported
tunnel grid remains within 256×128. An already oversized local source's initial
snapshot refusal is a separate boundary, not a passing remote attachment.

DT-05 / DT-08: qualify the simplified Settings and running-session-first client
on an isolated current signed installation. Existing historical lifecycle
results above do not qualify this new composition. Native evidence is pending.
In one retained run, enable with a single saved account; edit permissions without
applying (no mutation), then Apply; restart on the same version; update while On
and while Off; interrupt replacement and verify useful failure Details and Off
without replay or grant expansion. Verify unchanged host/account/key, catalog,
policies and live shell generation. An absent/removed installation must remain
absent at startup. Multiple accounts require a choice, and required sign-in
stays foreground.

For fresh Windows first setup, use an owned disposable user context whose OS
LocalAppData exists but `fes/fesTerm/data` does not. First Enable must initialize
only those missing app-owned parents and then continue through normal signed
setup/consent; no directory repair step is required. Check each created parent's
native current-user-only DACL. Existing safe parents keep their ACLs; an unsafe
ACE, reparse component, foreign/headless installation, recordless leaf or corrupt
journal must refuse without permission reset, adoption or service effects.
Retain first results and originals. The portable old-Enable regression reproduced
PrivateStorage before publication; the corrected source and Windows-native ACL
fixtures still require execution and installed qualification. This does not
identify the owner PC's separate catalog-profile/Store-unavailable failure.

With one current-daemon local persistent shell, export its profile while a
sentinel process is running. Connect from Desktop and mobile to that exact
shell, toggle export Off/On twice and verify access withdrawal/restoration with
unchanged runtime/generation/writer and sentinel. An older helper, ambiguous
sources or a disconnected unverified source must refuse export without saving
routing changes or publishing a replacement launch recipe. When no shell
exists, verify explicit Start & Connect; an already-listed logical live shell
must offer only Connect. New host shell stays separate and capability-gated.
Automated tests cover deterministic controller, journal, daemon and dispatch
boundaries, including step failures across Disable/Update/restore Enable and
reopened records with changed host, account, origin, release or target version.
These modeled faults do not prove native process-crash recovery. Fresh installed
upgrade and pathological recovery qualification is tracked in [#1000](https://github.com/fes/fesTerm/issues/1000);
signed native lifecycle, visual/usability and actual service acceptance remain
distinct pending evidence.

The signed Windows 0.17.35 component preserved a first-ON Busy warning after
Enable's service start and final scope had succeeded. Logs then recorded a
second initial Start credential check returning Busy. One read-only Refresh
cleared the warning with the same Listening worker and epoch; the original
shell survived. This recovery does not qualify the automatic first result.
The correction must qualify a single completed native start even when ancillary
history is absent, with no second Start or required repair click. Native
qualification of that correction passed in the signed 0.17.36
[component record](../validation/dev-tunnels/host-upgrade-0.17.36-components.json).

The [public 0.17.39 component record](../validation/dev-tunnels/host-upgrade-0.17.39-components.json)
adds a Linux automatic 035 On127 → 039 On129 upgrade and a separate ordinary
provider connection to the same existing shell. The restored sentinel and shell
PID 156654 matched; normal client Quit left all 15 pairs and HOST healthy.
The original closed observer failed an incorrect unchanged-lease expectation;
separate captured-data validation matches the released disconnect fence
(revision 5/writer 3). The original failure remains retained. Windows normal
stopped-036 recovery to 039 Listening108 was observed, but firewall consent
prevented profile checks and whole-cloud-byte stability remained unqualified.
These components do not qualify later #1024/#1025 Windows fixes, physical mobile,
wide recovery or the complete #1000 matrix.

A separate editor-only Off/On cycle then withdrew and restored that exact
source in genuine provider inventory, preserving writer epoch 3 and all original
actors. Both first Saves passed; normal Quit and owned cleanup passed. The record
retains an earlier private-workspace fixture failure before any Save and a later
PNG collector refusal separately from the native component proof. No fresh
terminal I/O was sent in this cycle.

### Existing-profile publication after an On upgrade

The signed Mac 0.17.37 automatic On upgrade preserved the original running
shell and reached Listening, including the UI report. Its first explicit
profile On Save then refused with Busy. The shell and immutable binding were
retained; the subsequent profile Off/On and client checks were not attempted.
The diagnostic identifies the export boundary, not its inner lock holder.

For GUI:HOST-03, qualify the acquisition-only correction with one profile On
Save against that exact running generation, then one live Off/On pair. Each
step must preserve the original daemon, child, generation and immutable binding.
After detaching only the owned local frontend, connect through fresh host
discovery to that exact live session and verify retained history plus one
public echo. No Start & Connect, replacement shell, takeover, manual journal
edit or repeated Save after an uncertain result qualifies this check. Keep
the actual terminal grid within the existing supported bound before attachment.
A same-Mac client result is diagonal component evidence, not a Windows-to-Mac
or other cross-platform matrix result. Retain the first result and native
closure evidence; deterministic lock tests do not substitute for this check.

The [signed Mac 0.17.38 component](../validation/dev-tunnels/host-upgrade-0.17.38-components.json)
qualifies original-profile On/Off/On on release source `7268e0f8` (#1011 and
#1012), after zero-repair 037 On79 → 038 On81 upgrade. First On5/Off6/On7
preserved daemon 60276, shell 60282, generation 1796214406268 and both binding
hashes. A separate reviewed same-Mac takeover Cancel preserved the local writer;
fresh Confirm attached that exact generation and returned the public shell PID
and original sentinel. After closing only its owned remote attachment, fresh
Running/Connect reattached without Takeover and returned a public echo. Final
source state was On7/unattached and HOST038 remained healthy/listening81.
All originals survived. Normal Quit preceded the canonical alarm by 303.8 seconds;
owned frontend/wrapper/carrier were absent. Canonical status remained failed
with shutdown unverified because original helpers 42533/60276 were intentionally
retained; this is not global cleanup. The first 037 Busy result remains a failure
with no newly inferred inner cause. No new Windows client, complete 24-case
matrix, #1013 wide-product or physical mobile UI qualification is supplied.
The later #1014 mobile UI/main `b5db4f3a` is not the executed release source.


### HOST compact wide recovery

Status: production composition candidate; local constructor, shared-quota,
frontend adapter and actual HostRuntime/native-PTY component checks pass. Fresh
applicable CI, provider service and native GUI/resource qualification remain
gates. The [pinned native component](../validation/dev-tunnels/host-compact-recovery-native-component.json)
passed old-decoder cancellation and actual 384×90 native model handoff before
ADOPT/Resize. This is not desktop GUI, physical mobile, RSS or release
qualification (#1013).

In a separately admitted disposable fixture, retain an existing 384×90 styled
screen with modest history and public sentinels. Capture daemon/shell birth,
logical/generation and writer identity before attachment. Require the recovered
screen/history and exact same generation to reach the frontend before ADOPTED,
then require confirmed native activation and public I/O. No early Resize,
Create/Ensure, replacement shell, queue replay or history truncation can make a
refusal pass. Keep existing live Resize/SYNC limits and measure the actual
post-adoption size separately.

The native component uses the existing local API and actual gated child PTY
output for both styled screens and four retained short hard-broken lines under
HOST Create's unchanged 4 KiB history policy. Actual native bincode stayed below
8 MiB while HOST JSON exceeded it; the production compact encoding fit the wire
cap. Same generation/grant, exact ticket, one writer transition, original local
displacement/no replay, new I/O and normal owned cleanup passed. The synthetic
old-decoder FF fixture's 512 KiB history envelope is separate. Static codec
fixtures use exact independently verified immutable policy copies per connection;
they do not qualify cross-connection policy-mutex contention or mutable-policy
revocation, and production Busy is unchanged.

A later pinned native case uses one actual HostRuntime Compact32 constructor:
control and terminal both pass through serve_stream, the existing pinned inner
SSH loopback owner proof and the real native PTY. Control retires after initial
fixture creation before terminal attachment; the runtime and budget domain stay
the same. The 384×90 full-screen/history, same-generation/grant/ticket, writer
transition, displacement/no-replay, later allowed Resize and cleanup assertions
passed again. This qualifies runtime role dispatch with the loopback fixture
owner, not a provider-hosted service, the full desktop GUI, concurrent policy
contention, larger history, CPU/RSS or physical mobile. The first adapter run's
Malformed refusal before Create is retained: it incorrectly passed a cached
runtime issuer into the protected permission-template constructor. The test-only
template correction leaves issuer projection and production validation intact.
An initial zero-selected portable run is also retained without qualification;
the corrected explicit HOST feature graph selected the required tests.

Fresh native runs then requalified the 4 KiB remote baseline and exercised
512 KiB and 8 MiB public OS-local profile requests under the fixture's exact
current owner policy, consent/revision and protected issuer. Existing child
emit-frames output substantially filled the local histories: 524,000 charged
bytes across 524 ordered lines, and 8,387,960 bytes across 7,834 lines. Full
384×90 primary/alternate styles and retained history reached the component
frontend before ADOPT/Resize, with the same identity/writer and cleanup checks.
The 8 MiB history shape encoded to about 6.1 MB of native bincode under the
unchanged 8 MiB native cap. These controlled short-line shapes do not qualify
other history/content extremes, production desktop lifecycle/enrollment UI,
provider service, GPU rendering, CPU/RSS or physical mobile. Exact sources,
binaries and actual model encoding facts are separately pinned in the component
record; earlier native results are not attributed to later fixture changes.
First fixture compiler and assertion-style lint failures remain retained.

The first fresh CI on source07387878 failed four unoptimized 8 MiB deadline
checks: portable encoding on Linux/macOS, the Mac native case's prelaunch
capacity check, and Linux's actual attachment. Those failures remain retained;
4 KiB and 512 KiB native cases passed on both platforms. One isolated Mac
release-profile 8 MiB case then passed with optimized test/helper/child and
unchanged production 15-second deadlines. The capacity-only helper now has a
separate finite 60-second test budget; the private synchronous codec proofs use
the same finite capacity allowance with independently injected deadline/cancel
checks. The existing native CI job uses a coherent
optimized graph. Fresh CI for that adjustment is still required. About one-second
samples observed a maximum combined RSS of 154,704 KiB across the exact owned
test/helper/child identities; these are sampled observations, not true peaks,
full process-tree CPU, an RSS quota or complete resource qualification.

Explicit production constructors select Compact32 before quota aliases or Files
preparation; generic defaults stay Legacy8. Validate the same one-snapshot and
client counters across foreground, account and background workers, including
late codec unwind after cancellation. Desktop/mobile adapter checks must install
384-column primary/alternate contents and full ordered retained history before
next layout or outgoing Resize. The earlier desktop fixture uses the production
AppState budget with SessionController/HostSession, without SessionTab adoption
or a rendered frame. A later desktop regression uses that production budget and
an actual SessionTab: full 384-column primary/alternate contents, styles and
ordered retained history are installed before peer-observed ADOPT. A headless
TerminalView egui layout explicitly supplies the existing 256-column maximum;
the model stays at 384 columns until Attached and the backend resize
acknowledgement. This verifies owner adoption and layout ordering, not the full
DesktopApp's option selection, native GPU/window rendering, FF fallback, larger
native history or CPU/RSS. The mobile fixture polls an installed connection
without showing terminal layout. Native GUI/layout, other history shapes and
resource bounds, and physical mobile checks remain open; the unavailable physical device is not a
waiver.

Compare fitting sparse-wide legacy bytes and a styled compact fallback with the
current client. The frozen older decoder must refuse both before ADOPTED: FF
refuses before model construction, while fitting legacy bytes hit its existing
geometry check after bounded model construction. Require pending-ticket
retirement and continued original-writer I/O. Preserve the first refusal. Initial desktop/mobile snapshot failure must
not immediately reattach. For an earlier adopted mobile viewer, separately test
its existing one-foreground same-target retry on a later lifecycle event; do not
label all reconnects explicit-only.

Record actual wire/raw/capacity, old/new model, parser scratch and renderer/GPU
peak overlap plus CPU/deadline/cancellation on release-like desktop and physical
mobile. One permit is per shared budget domain; 64 MiB projected storage is not
an RSS ceiling. Test slow peers, incompressible/malformed input, account/worker
drop during decode and slot retention until actual unwind. No composition
activation or platform acceptance follows from the host debug measurements.

### macOS development launch context (developer tooling)

For #1001, the isolated macOS development build passed canonical `--check`
startup, regular-window/icon observation and normal Quit with exit0, verified
shutdown and no remaining helpers. The same binary refused missing-root and
mismatched-HOME contexts before MCP key generation, with exit1, fixed guidance,
no stdout and no state writes. An exact-path Launch Services request left no
development frontend and did not change personal configuration, HOST lifecycle
or diagnostic-run namespaces; its raw exit status was not observed. Both frozen
stdio modes passed real contained-worker tests with cleared environments; the
program-worker fixture also passed its default executable path. These are
macOS developer-tooling components, not a product GUI edge or proof of
supervisor liveness. Production/unmarked builds and other OSs bypass the guard.
The recorded duplicate-frontend incident does not attribute every reported
local disconnect or change explicit session takeover policy.


### Launcher profile selection and recent order

For LAUNCH-07/14/15, single-click a saved profile below a more recently used
profile. Verify that selection changes but Last Used and row order remain
unchanged. Start it with double-click, Enter or the row-menu Connect action;
only that connection attempt may update Last Used and recent order. Repeat
with keyboard navigation and with both name and recent sorting. The separate
Profiles management surface retains single-click Edit. The deterministic UI
regression checks actual row geometry, stored timestamps and dispatch; native
mouse/keyboard acceptance remains separate.

### Dev Tunnel session already in use

For HOST-01/HOST-03/DIAG-01, keep an exact exported shell attached on the
Desktop host, then discover it from a second Desktop client and mobile.
Verify **In use** and **Take over…**, with Cancel initially focused. Cancel
must preserve the original writer. Confirm once must attach the same generation
with retained history, disconnect the previous writer only after adoption, and
never create a replacement shell. Change account/host or refresh to a replaced
generation during review; the old confirmation must refuse. An ordinary
Reconnect must never silently take over another client. On an attachment
failure, retain the finite cause beside Reconnect/Close in the same terminal.
Record server/client versions and grid sizes; these native checks remain
separate from deterministic scope, wire and banner tests.

### First profile-sharing failure and recovery

For HOST-02/HOST-03, with one supported local persistent shell running, fail
its first sharing publication before effects (for example, master access Off)
and separately exercise an interrupted/uncertain publication. Local Connect
must retain the original route and generation without creating a hosted sibling.
After restarting fesTerm, explicitly reopen the same local shell and Save:
confirmed publication settles without re-export; a retry requires exact
protected and native NoEffect proof. Unknown state must preserve recovery
identity. Off may reduce the exact stored receipt; Delete must refuse while
cleanup is unresolved. Keep originals and record the first failure rather than
repeatedly saving until success. Automated completion/store tests remain
separate from installed upgrade and real-service qualification.

For the same recovery check, verify that the editor and Cancel remain responsive
while the daemon is unavailable. Reopen an unfinished On profile after restart:
its checkbox retains the desired On state without claiming it is already
available; Duplicate starts with sharing Off. With two windows, close the owner
around a completed recovery save. A sibling must reconcile the saved fact or
show a reconciliation requirement, without remaining indefinitely busy or
restoring stale pending intent. An unrelated profile added on disk must survive
recovery adoption and the next ordinary autosave. These composed portable
regressions do not substitute for native window/lifecycle acceptance.

For HOST-02/03 / MOB-06 mobile card presentation, automated headless geometry
covers 280/320/390 pt widths, long names, equal full-width actions and a 44 pt
semantic overflow target. Offline screenshots include occupied, idle and
not-started cards, the secondary menu and concise takeover review. This is
presentation evidence only. On a physical phone, review long-name truncation,
VoiceOver full identity/status and overflow actions, mobile palette, and Cancel,
Escape/backdrop dismissal before an explicit exact-session takeover. Existing
permission, unknown-target and reviewed-scope checks remain required.
