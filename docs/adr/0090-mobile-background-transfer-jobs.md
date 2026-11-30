# ADR 0090: Mobile background transfer jobs and recovery

- **Status:** Accepted (item26 component scope, 2026-11-30)
- **Date:** 2026-11-29
- **Supersedes:** None; extends ADRs 0055, 0060 and 0067

## Context

The owner authorized backlog item 26: mobile background uploads/downloads,
automatic file-channel reconnection and recovery of interrupted work. Both
mobile transfer engines currently belong to a Files view/connection. Native
inactivity invalidates the ordinary foreground authority, and dropping a view
or process loses the queue. Existing transfer temporaries are not recovery
capabilities. A path, size/mtime, matching contents, old review or saved account
reference cannot authorize replacing an object after reconnection.

This changes lifetime and durable-state ownership, so it requires an explicit
decision. It does not authorize background terminal input or shell continuity
(item 27), change Keychain accessibility, or broaden filesystem grants.

## Decision

### One bounded job owner

The shared mobile composition root owns a bounded transfer-job owner independent
of the currently displayed Files panes. Only an explicit transfer action, with
the background preference enabled and current foreground/unlocked admission,
can create a background job. The preference defaults on; a saved opt-out remains
off. Connections requiring prompted credentials retain foreground transfers.
Preview, browse, Delete, mkdir, host/session
actions and recording retain their existing foreground request lifetimes. An
eligible idle HOST Files socket may briefly remain parked as described below;
parking permits no background file requests. A background
time assertion is not network, account or filesystem authority.

Each job has a random ID, a monotonically increasing attempt, a captured inert
target/credential reference, exact source/destination bindings and a durable
phase. Native notifications contain generic transfer text and actual aggregate
byte progress, never paths, account names, credentials or terminal output.
Only one current attempt can own publication; late native/transport callbacks
cannot complete, cancel or publish its successor. Queue, history, retry budget,
staging bytes and event storage stay bounded.

### Native time owners

iOS 26 and later use an immediate `BGContinuedProcessingTask` request. Arm a
finite UIKit assertion before submission and acknowledge its acquisition before
I/O. Older iOS retains that finite, expiration-controlled fallback. Use the
final bundle identifier's permitted wildcard and real progress/completion.
The OS expiration callback can also mean user cancellation: retire the attempt
and require explicit recovery rather than automatically fighting that decision.
Cold recovery on a fresh authorized foreground launch uses only finite UIKit time; it never submits a new continued-processing request without an explicit transfer action. Force-quitting does not authorize a background relaunch.

Android uses a real, non-exported `dataSync` foreground service on the supported
API range, started by the visible user action and acknowledged after foreground
promotion. Its application-context/task owner must outlive the Activity, use
attempt-fenced callbacks, and stop when work settles. Honor Android timeouts,
device/privacy loss and explicit notification cancellation. `START_NOT_STICKY`
does not pretend to run a cold Rust owner before initialization; persisted jobs
can recover after a fresh authorized foreground launch. Do not request a new
notification permission merely to pass a test.

UIDT was evaluated. It requires per-job scheduler-selected DNS/socket routing
through account HTTP, relay WebSocket and SFTP connection setup. Globally binding
the process would also move unrelated shells and is rejected. A supported
foreground transfer service preserves the existing transport and provides the
bounded behavior required here; Android 15+ shares a six-hour dataSync budget per 24 hours. Notification denial can hide drawer controls while service execution remains possible. It is not represented as UIDT or unlimited
background execution. HTTP-only iOS background URLSession does not transport the
existing protocols and is not a reason to replace them with HTTP.

Native API references: Apple's [continued-processing guidance](https://developer.apple.com/documentation/BackgroundTasks/performing-long-running-tasks-on-ios-and-ipados)
and Android's [foreground-service timeout policy](https://developer.android.com/develop/background-work/services/fgs/timeout).

### Process and view lifetime

Retain one process-owned profile store, transfer-time owner and journal owner
under the original private directory identity. Android credential/root services
use the application context and a retained JVM reference, independently of the
Activity. The narrow vendored winit patch exits a destroyed Activity event loop
and permits sequential recreation only after the old loop is dropped; it does
not allow concurrent loops or change other platforms.

An opted-in Files view may make one automatic attempt on a fresh unlocked,
focused foreground return. It retains the exact remote and local folders and
the independent transfer owner. HOST restoration requires the original host
scope and prepared binding before listing the old selector. HOST restoration
uses at most three fresh existing-only opens within one eight-second opening
budget for typed pre-READY EOF or remote Busy; authorization, binding, protocol
and established-channel failures are not replayed. A failed automatic attempt
retains the original folder, binding and transfer queue for explicit Reconnect.
The HOST opening handshake shares one absolute 30-second budget across policy
reads, description, OPEN and Ready/Busy replies. Only native policy-lock
contention retries; denied or changed policy closes the attempt. An expired
opening cannot publish a late reply. SFTP restoration
requires saved credentials and the still-current original pin, with prompts
disabled. Pending mutations, uncertain deletion, changed preference or failed
proof retain explicit Reconnect. Native retirement cancels a reconnect without
waiting for another UI frame. An already admitted request or best-effort
handle CLOSE may drain within the existing request/operation deadlines; it may
not fetch another page or install a Ready view after cancellation. This grants
no background browse requests.

A background-enabled HOST Files view with a prepared binding and settled
panes/reviews may retain its existing idle socket for at most eight seconds
after the first inactive event, further limited by AppLock grace. Duplicate
inactivity callbacks cannot renew the deadline. Passive focus-loss frames preserve
the last settled eligibility; returning UI waits for both renderer focus and
native foreground/unlock confirmation, including after the old token retires.
Native cuts and resume validation serialize their epoch and exact-owner checks.
Parking admits no commands or
application keepalive requests. A focused, unlocked return revalidates the
original destination, account and local root (and the saved profile if present),
then checks the existing
channel under the original deadline before enabling the view. Lock, account or
target/settings/workspace loss, pending foreground work or expiration retires
the socket; the existing pinned reconnect remains the fallback. This changes
HOST Files only; SFTP retains its current reconnect behavior.

### Authority and privacy

Keep foreground host/inventory and destructive actions fenced as before. An
admitted byte-transfer attempt has a distinct cancellation lease: background
inactivity alone may retain it only while the native time owner and configured
privacy grace remain valid. Actual AppLock/device-protection loss, account
removal/sign-out, host/key/installation/scope/root changes, permission revocation,
Cancel and native expiration retire it independently of UI frames. Lock callbacks
only fence/cancel; they never reenter an AppLock mutex held by the callback.

Fresh authentication requiring a when-unlocked Keychain item waits for unlock.
Never persist or export its secret, silently change its accessibility, invent
trust, or open authentication UI in the background. Reconnection uses fresh
authority for the exact captured account and pinned destination. A separately
negotiated opaque prepared-filesystem binding prevents automatic mutation from
adopting a re-prepared singleton root even when its host epoch is unchanged.
Old servers remain usable in the ordinary foreground flow; missing recovery
proof pauses automatic mutation instead of guessing from a display path.

### Durable phases and recovery

Use a strict, versioned, bounded private journal, with a single writer, exclusive
staging, file sync, atomic rename and directory sync. Failed or corrupt storage
is a visible refusal, not permission to start an empty queue over uncertain
history. Public target recipes/opaque credential references are inert metadata;
secrets, live handles and replacement approvals are never serialized.

Persist admission before I/O and publication intent immediately before a remote
FINISH/rename or local publication. Persist a definitive observed result before
retiring that intent. An armed publication without a durable definitive result
is sticky uncertainty after crash, transport loss, cancellation or checkpoint
failure. No automatic retry, matching-hash adoption, destination removal or
replacement follows it. A fresh replacement needs foreground review.

Before publication is armed, a failed upload may restart from zero into a new
exclusive stage after source, parent, account and destination revalidation.
Track an unacknowledged OPEN/BEGIN or incomplete cleanup separately; do not
claim old staging disappeared or scavenge by filename/age.

Finished local downloads are reconciled automatically while the app is freshly
focused and unlocked once its journal owner is loaded, independently of a host
connection or the current background opt-out.
One bounded worker waits for previously admitted native file I/O to drain. It
retires only exact recorded private partials under the captured native root and
parent, with identity/owner/mode/link-count checks and a current lifecycle fence
immediately before unlinking. A legacy cleanup flag clears only after a bounded
held-directory scan proves no possible private partial remains. Unknown names
are never scavenged. Selected known partials retire before shared-folder absence
checks so cancelled jobs do not block one another. Settlement compares the exact
terminal job snapshot; Upload and PublicationUncertain cannot use this path.
New ordinary local writes may join after admission; failed proofs retry only on
fresh foreground/local mutation or an explicit Clear finished action. A cleanup
permit advances the mutation epoch only for an actual confirmed namespace
removal, avoiding redraw retry loops. Busy deduplication also observes whether
prior native I/O has drained; that advisory never grants a permit. Clear finished may complete asynchronously
after durable cleanup. UI reports brief cleanup status rather than internal
custody or storage details. Save exclusion and prior native-I/O ownership remain
held through actual completion; no network or transfer replay is admitted.

Interrupted downloads retain one durable byte-offset checkpoint: the exact
private stage identity, source size and available modification stamp, synced
prefix length, and SHA-256 of those bytes. The first positive chunk is synced
and checkpointed; later checkpoints coalesce at 1 MiB or two seconds and at
completion. Data sync precedes journal advancement. A failed journal write may
already have renamed its snapshot, so the stage survives an uncertain checkpoint
acknowledgement. Version-1 journals migrate without inventing an offset; new
version-2 journals are refused by older builds rather than silently reset.

On recovery, reacquire the native mutation admission only after older admitted
file I/O drains. Reopen the exact private read/write stage with no-follow,
native root/parent/file identity, owner, mode and single-link checks. Verify its
committed prefix and the freshly authenticated source's corresponding prefix,
using the same source handle for the suffix. Only then adopt the stage for the
new attempt, truncate excess uncommitted bytes, and append at the saved offset.
Lock preserves the last already-durable checkpoint without admitting new I/O;
explicit Cancel retires it. Armed or uncertain publication never grants Resume.
Native writes retain their stage/admission until actual completion, even if an
async waiter is abandoned. No earlier writer can race a new attempt's truncation.

Supporting HOSTs negotiate read-only prefix hashing on the held source, returning
only its digest under the existing request/disclosure, policy, root, stamp,
cancellation and deadline guards. Older HOSTs and generic SFTP verify the prefix
with bounded reads; generic SFTP therefore rereads verification bytes over the
network but does not rewrite the local prefix. A positive HOST resume also
requires the original prepared-filesystem recovery binding. A fresh older-HOST
download remains supported without claiming an offset checkpoint.

Changed source facts/prefix, changed stage/parent/root or missing proofs pause
for review rather than silently discarding bytes and starting at zero. Size,
mtime and prefix verification do not promise an immutable original remote suffix
against undetectable changes; the new handle stays held through the coherent
remaining read. Jobs without a verified offset, including existing legacy jobs
and uploads, explicitly offer Restart transfer. Upload recovery keeps its
create-only new-stage and publication-uncertainty contract; it does not claim
byte-offset resume on ordinary SFTP or the existing HOST upload protocol.
Once staging may have started without a durable verified prefix, transport
retry and cold recovery require explicit Restart transfer too. A durable
restart-required marker survives process loss; migrating older journals derives
it conservatively from recorded staging or interruption. Fresh queued work and
verified-prefix recovery keep the ordinary bounded automatic retry path.
Background publication uses no-clobber and the existing native Save exclusion
through actual completion. Replacing an existing destination requires a new
reviewed foreground operation.

Checkpointed HOST downloads stream under the ordinary SFTP default file-size
budget (8 GiB), with an additional writer fence at the freshly validated source
size. They do not inherit the foreground HOST adapter's 16 MiB limit or its
30-second whole-transfer deadline. Each network exchange, local write, final
shutdown and checkpoint remains bounded; the native time owner and current
authority govern the complete job. The foreground adapter retains its existing
limit and explains how to enable background transfers for larger files.

Retries run on the job worker, with bounded exponential backoff and attempt
budget, cancellation and deadlines. A lost connection may reconnect; revoked
authority, changed identity, trust/auth prompts, unsafe staging and uncertain
publication do not become retryable merely because the network returns.
Explicit Cancel is durable and never automatically resumes. Process termination
retains recoverable state; no platform force-stop policy is bypassed.

The batch worker catches its own unwind, fences only its reserved jobs and ends
its native runtime. It settles unfinished work as requiring explicit Resume,
retains stage custody and leaves armed publication uncertain before releasing
capacity. Terminal jobs and other batches remain unchanged. A failed durable
settlement remains a visible storage refusal; recovery can use only the last
durable checkpoint. This boundary does not claim to catch every transport-task
panic. Synchronous SFTP startup runs outside the job's async runtime and observes
both job and native cancellation before transfer admission.

## Alternatives considered

- Let the whole foreground privacy epoch survive backgrounding: grants unrelated
  browse, preview, terminal and destructive work a lifetime it was not given.
- Retain views/handles or replay the old queue after reconnect: neither survives
  process death safely and neither revalidates publication or credentials.
- Blind append, matching-hash adoption or filename cleanup: cannot prove stage
  ownership or settle uncertain publication.
- A parallel Java/Swift file-transfer implementation: duplicates authentication,
  boundaries, conflict decisions and queue behavior. Native adapters own time,
  notifications and cancellation; existing Rust transports own data operations.

## Consequences

The preference is on by default with an explicit opt-out, as requested by the
owner after the first phone test. Existing foreground transfers remain
available. Background support is OS-dependent and bounded. Unsupported/expired
execution, locked credentials and cases requiring review retain visible jobs.
Safe reconnect does not guarantee unattended completion after every interruption.
The optional HOST recovery binding needs a supporting helper for automatic
mutation; ordinary older-peer connections do not gain new semantics.

Background-only Files Transfers opens the durable job queue directly. It shows
newest work first, paused Resume/Cancel controls, and any rejected Resume in
the same sheet. Mixed foreground/background queues retain their separate
background queue action; a browse reconnection is not a prerequisite for
inspecting or explicitly resuming an independently owned job.

Remote Stat supplies the vetted download size before stage allocation and the
first byte. Progress retains that observed total even when the original listing
omitted it; this advisory observation never changes the saved transfer recipe
or its authority. The queue shows binary sizes and a proportional byte fill.
Native batch progress uses consistent file-weighted units, primed before I/O;
only durable Completed rows earn whole-file credit. This avoids an indeterminate
zero fraction when metadata initially omitted sizes.

The iOS foreground transfer action acknowledges the off-main scheduler
invocation within a 100 ms budget, without waiting for the OS grant. The same
worker retains the request through construction and submission; expired or
cancelled requests cannot begin a late submission. Finite assertion
expiration and continued-processing termination remain distinct paused reasons.
The latter can also be the system Cancel action, which Apple does not distinguish.
Neither reason authorizes automatic recovery or relaxes AppLock/root checks.

Foreground admission compares the transfer policy epoch captured before the
independent AppLock check. A native inactive/lock cut invalidates that snapshot
before it can re-enable cleanup or transfer admission; repeated inactive cuts
never extend an attempt's existing privacy deadline. Clear finished keeps the
original terminal-row snapshot, reports current pending/blocked state and never
silently includes a job that completes after the click.

## Validation impact

- **Invariants introduced or changed:** independent admitted transfer lifetime;
  bounded durable single-writer jobs; exactly-once native lease completion;
  publication write-ahead barrier; no replay of uncertainty; fresh target and
  credential validation; existing privacy, root and native Save protections.
- **GUI/action edges affected:** MOB-01, MOB-11, MOB-12, MOB-13; add a focused
  background-transfer edge MOB-14.
- **Automated tests required:** journal corruption/size/link/identity and sync
  failures; process restore before/after publication; callback/attempt races;
  retries, changed accounts/roots/sources/destinations, locked authentication;
  expired native owner/Cancel; private-stage identity and no-clobber; native
  adapter state machines and package identifier/manifest checks.
- **Native/manual evidence required:** real iOS 26+ background task runtime,
  progress, cancellation, lock, app switch and reopen on a physical device;
  real Android foreground service/notification and lifecycle/recovery on an
  owned emulator/device. Simulator build/foreground evidence cannot qualify
  OS-granted iOS background time. Preserve failures and scope attribution.
- **Coverage superseded:** None. Earlier foreground/native component passes
  retain their attribution and do not qualify the new background owner.

## Follow-on investigation

[Item27](../mobile-background-shell-continuity.md) evaluates bounded shell
continuity separately. Transfer runtime does not authorize background shell
requests or a shared keepalive grant. Its recommendation adds no runtime behavior.
