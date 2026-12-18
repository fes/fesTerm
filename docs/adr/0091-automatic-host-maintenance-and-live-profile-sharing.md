# ADR 0091: Automatic host maintenance and live profile sharing

- **Status:** Owner-approved workflow; implementation and native qualification in progress
- **Date:** 2026-12-01
- **Supersedes:** ADR 0084/0085's normal-path manual Disable/Update/Enable sequence only; their identity, native publisher and exact-session boundaries remain in force

## Context

The owner approved a compact host Settings page and running-session-first
client workflow. Normal users should not operate the host setup diagnostic
sequence themselves. Separately, exporting a local profile currently registers
a launch recipe even when its existing shell has a different private-session
identity. This can offer a duplicate shell instead of access to the running one.

## Decision

The desktop access switch expresses the desired state. On one admitted worker,
compose the existing protected observations, Disable, authenticated Update,
Enable and Start operations. An app-version update automatically maintains an
existing host and restores its previously protected on/off choice. Account
selection uses the bound account, or a single unambiguous saved account; an
ambiguous choice or required authentication remains interactive. Startup never
creates a removed or previously absent host without an explicit enable action.

Each mutation still requires a fresh exact protected snapshot, native publisher
qualification and the original account/binding. A bounded private maintenance
journal preserves the approved settings and desired state before a temporary
Disable. An uncertain in-flight mutation is not replayed or inferred successful.
Explicit Off can still revoke a freshly observed matching host, including
while a prior worker drains. Corrupt maintenance metadata is retained as a
diagnostic rather than preventing that exact protected reduction. Reviewed
abandonment removes only maintenance metadata after proving the matching host is
disabled, with no pending lifecycle or native replacement operation.
After the exact host reaches `Removed`, a matching maintenance journal is
retired on refresh or successful uninstall, including across app upgrades.
The lifecycle tombstone proves native cleanup and authenticated cloud absence;
an observed pending or unreadable native replacement still fences retirement.
The host is not recreated, enabled or connected, and foreign or corrupt
maintenance records stay intact. `CleanupPending` never reenters ordinary
Disable or Enable. Uninstall retries remain foreground and exact: a cloud
resource that still exists is never deleted automatically and the provider
review is separate from authenticated absence.

On Windows Desktop, **Review restore** is a separate foreground confirmation
to cancel incomplete removal. It uses the bound account to re-observe the
exact retained tunnel, then proves the old task and settled update's tasks
absent and the host runtime lease free. Only the exact current signed package
may reserve and register a new stopped task under the cleanup epoch. After
verifying that registration, the lifecycle advances to `Disabled` with the
same installation, binding, settings and catalog. This gives saved profiles
their local Connect route back without opening remote access or changing
running sessions. Normal Enable still requires separate consent. A matching
older maintenance record is retired only after disabled restoration completes;
it never authorizes or resumes the restore. On interruption the task
reservation is retained for another exact reviewed attempt, or for cleanup
when the native outcome can be confirmed.
Absent, changed, foreign or unverified cloud evidence does not authorize
restoration. `Removed` remains a tombstone; ordinary startup never selects
this path. There is no provider creation, deletion, or endpoint-ready claim.

Permission edits remain drafts until Apply settings; typing a folder path must
not repeatedly stop the host. Applying a policy change performs the necessary
disable/apply/restore steps automatically. Sharing, shell creation, termination
and file write/delete are still separate owner choices, not consequences of an
app upgrade. Diagnostics and legacy exact-operation recovery live under Details
or appear after failure. There is no per-paint mutation or unbounded retry loop.

On-demand **Diagnose & repair** has narrower consent than the access switch.
It reuses protected Refresh, Start and the existing Review/Confirm maintenance
path. Off/absent is normal; no implicit install, enable or permission edit occurs.
Only an unchanged approved stopped/failed host with the current release may
restart automatically. Starting is observed within the existing twelve-read
budget. Upgrades and edited policy require a foreground confirmation that names
their effects; retained or uncertain original work is never guessed or replaced.
Cancellation and explicit Off dominate the continuation.
The reviewed maintenance operation separately fences its displayed policy
against retained original approval before any mutation. A mismatch refuses;
normal automatic startup retains its existing originally approved policy path.
Explicit Apply settings and repair confirmation pin every submitted setting;
their failure retries use the same policy fence after a necessary scope refresh.
Ordinary desired-state retries retain the original maintenance behavior.
Reviewed maintenance yields after one exact successful Start, settling only its
maintenance intent and leaving bounded read-only readiness to the controller.
Missing or stale history cannot replay Start inside the maintenance worker.
Interrupted, foreign, changed-host, changed-release and changed-target
maintenance records are typed diagnostics, not replay authority or raw
provenance paths. A local profile tied to a cleanup-pending host reports the
exact repair route without launching a fallback shell; a removed host instead
explains that a separate local profile is required.

For a supported existing local persistent shell, profile export binds its
authenticated source to the saved profile's logical identity. Profile Off/On
changes the publication lease while preserving the daemon, runtime root,
generation and writer. It does not release the source. A native source
capability version 3 explicitly qualifies reversible publication pause; the
optional protected lease `publication_paused` bit denies remote admission without
permanently sealing the binding. Generic older private sharing remains compatible,
but an older source cannot be silently treated as supporting profile toggles.

Unsupported, ambiguous or unverified existing shells refuse export with a
useful explanation. No recipe is substituted for them. Imported bound profiles
reuse only their exact running generation; an ended source cannot implicitly
start a replacement. Clients list running sessions with Connect, retain
Save/Terminate under Details (upper-right overflow on mobile) and offer New host
shell separately when permitted. Mobile uses a single name/status row, equal
full-width primary actions and concise Cancel-first takeover review.
Both client dispatchers refuse recipe Ensure for an already-listed live logical
identity, independent of the UI label.

Native registry snapshot observation may reopen at most four times after
proving that its retained regular-file descriptor was unlinked and the current
non-followed name identifies a different regular inode. Each new descriptor
must pass all existing private owner, mode, ACL and single-link checks before
any bytes are read. Missing, symlinked, unsafe or unchanged entries fail closed.
This registry-only POSIX observation handles concurrent atomic checkpoints;
it never retries Ensure or launch, accepts an unlinked file, repairs permissions,
or changes vault readers. Windows keeps its original read path.

An already-started readiness watch also tolerates a missing fresh report within
its original twelve-observation budget. Listening completes it; a stopped,
failed or exhausted observation exposes an actionable failure. Cached absence
never starts a new watch or a native mutation.

After a successful native Start, ancillary run-history contention may be
reobserved within that same operation's original absolute deadline. Only
`RunHistory/WouldBlock` is retried; the full protected snapshot and cancellation
are checked before and after each read. No native operation is repeated, and
other refusals or expiry remain failures. This completion read does not settle
or replay an earlier uncertain maintenance checkpoint.

A first live-profile publication keeps the original local route until its exact
protected association is confirmed. Durable pending metadata holds a stable
candidate identity and versioned source/recipe digests, never native authority.
A failed or uncertain publication cannot redirect local Connect into a new
hosted shell. A fresh explicit Save may settle an exact confirmed association
without re-exporting it. Retrying after restart requires both protected catalog
and authenticated exact-source proof that no publication took effect; catalog
absence alone is insufficient. Off uses the stored exact receipt to reduce
access, or retains unresolved intent. Delete cannot discard unresolved intent.
Startup and ordinary local connection never replay pending publication.

Recovery proof and its conditional profile save run on the existing background
operation slot. The policy guard spans proof and save, without waiting for UI
acknowledgement. A shared commit marker blocks stale ordinary autosaves until
the actual saved profile fact is adopted, including when Cancel arrived after
the write. Owner loss latches reconciliation rather than leaving sibling windows
permanently busy. Adoption preserves unrelated disk and live profiles; conflicts
refuse. Current UI privacy denials cannot be re-enabled by a late result.
The selected-source compare/save is serialized in process; it is not a
cross-process filesystem CAS. Ordinary Off/Delete continues only after the
recovery guard drops and the original request remains current.

Non-running profile catalog Save uses the same operation slot and conditional
writer. A current Desktop lifecycle lease spans catalog preflight, configuration
save and catalog commit. Missing or foreign lifecycle state refuses before
creating catalog directories or saving a new binding. Disabled installations
retain existing metadata edits and reductions; new or renewed sharing requires
Provisioned state and explicit opt-in. The catalog comparison binds its namespace,
issuance and the selected profile/session/generation/binding/grant facts, while
merging unrelated rows and operations from current state.
The live catalog-owned path carries fresh consent from the current Save caller;
ordinary synchronization cannot renew a concurrently reduced permission. A new
Save while a catalog operation finishes receives a finite refusal before any
configuration write, rather than entering the legacy live-export queue.

Configuration and catalog are separate durable objects, not one atomic commit.
An unknown configuration outcome never increases catalog permission. A known
configuration commit is adopted even after Cancel or catalog failure, retaining
the same logical identity, consent and exact failed attempt. Acknowledgement is
fenced to the original Profiles tab, request and editor generation: it updates
saved identity metadata while preserving later typed edits. A sharing Save on an
unresolved attempt first performs a read-only exact row/native-grant check. A
confirmed not-applied result requires fresh checkbox consent before a new
Save using the same binding; changed or uncertain facts never replay the old
write. Ordinary local connection is unchanged, and this does not initialize,
adopt, archive or reset an already-incomplete host root.

## Alternatives considered

- Hiding manual controls alone leaves the duplicate-shell and lifecycle defects.
- Relaunching a shell on profile opt-in destroys running programs and identity.
- Reusing irreversible release for profile Off prevents subsequent On.
- Treating old helpers as pause-capable or replaying uncertain maintenance
  weakens existing generation and publication boundaries.

## Consequences

The composition root still owns intent and presentation. Existing native setup,
credential, protocol and daemon owners retain their responsibilities. Updates
may temporarily disconnect clients, while persistent shells survive. The new
capability needs current daemon qualification; old live sessions are preserved
and may report that in-place profile sharing is unsupported.

## Validation impact

- **Invariants introduced or changed:** Automatic normal-path maintenance of
  an already approved host; reversible exact-source profile publication; no
  duplicate shell when an existing shell is present. No broader OS permission,
  credential fallback, startup-at-login or cross-account grant is introduced.
- **GUI/action edges affected:** `HOST-01`, `HOST-02`, `HOST-03`, `HOST-04`, `HOST-06`, `DIAG-01`, `PROF-01`.
- **Automated tests required:** Automatic controller/native sequencing,
  on-demand off/absent preservation, approved same-scope restart, reviewed
  upgrade/permission changes, missing history and retained-work refusal,
  cancellation, bounded Starting observation, and repair visibility/consent
  outside Details. Compact desktop Profiles must retain its offline host route.
  Reviewed policy mismatch must refuse without native effects or journal edits;
  successful Start with pre-start terminal history must observe finitely rather
  than repeat Start or leave an indefinite progress state.
  Cleanup-pending diagnosis must require foreground review for exact Uninstall
  or Windows Desktop Restore; it must not queue Disable, Enable, Start or a
  shell. Prove exact account/receipt and Scheduler fences, same-reservation
  retry after an interrupted Create, safe disabled completion, preservation
  of catalog/profile authority, and discard of only superseded maintenance.
  Matching removed-host
  journal retirement must preserve foreign, corrupt and unsettled native
  replacement state and never enable a host. Saved local profiles must explain
  cleanup/removed state without reserving or launching a replacement.
  Also cover explicit Off after failure, checkpoint/scope mismatch refusal, same-source
  Off/On and old-capability refusal, and Desktop/mobile live-profile dispatch
  and layout regressions, including narrow mobile one-row headers, full-width
  actions, overflow hit targets and exact-scope takeover cancellation. See the
  traceability registry for exact test names.
  Start completion additionally covers real history-lock contention, unchanged
  scope, the original deadline, cancellation and non-contention refusals without
  replaying the effect. Component coverage does not attribute an earlier native
  checkpoint failure.
  A successful ProviderOwner Enable must not trigger another Start merely
  because optional runtime history is missing or stale. Cover a transient
  exact-scope completion witness, cancellation, scope changes and observation
  failures without persisting that witness or inferring Listening.
  After policy epochs advance, explicit On of an already Active known profile
  requires fresh same-host authority and exact private-source verification while
  preserving its immutable binding. Initial Bind/Switch remain epoch-strict;
  future epochs, changed identities, revocation and cancellation still refuse.
- **Native/manual evidence required:** `HOSTSETUP-01`: isolated signed Windows
  Desktop restore with a real retained tunnel, scheduled task and saved
  local profile. `DT-05` and `DT-08`: isolated signed host
  setup/update/failure recovery and live profile toggle with unchanged shell
  identity. New evidence must retain platform/build attribution.
- **Coverage superseded:** Manual click-sequence expectations in normal host
  Settings; prior signed lifecycle results remain historical component evidence,
  not qualification of this new automatic sequence.
