# HOST v1 contract and owner admission

Stages 1–2 of [ADR 0084](adr/0084-host-based-dev-tunnels.md), tracked by
[#681](https://github.com/fes/fesTerm/issues/681). The ADR remains **Proposed**.
These contracts and the local durable backend are now consumed by the default
headless build's explicit signed setup/foreground consent, separate owner-key/
permission approval and authenticated run. Configure defaults disabled; compiled
features and imported recipes confer no listener/ACL/migration authority.
Paired runtime lifecycle and terminal routing use fresh protected admission;
standalone control remains inventory-only. This is runnable source, **not native
endpoint acceptance**. Independent combined-source review, real release/cloud/
vault/service and client first-connect/device gates remain open.

## Dependency and API boundary

<a id="authenticated-runtime-composition-uninstalled-integration"></a>

### Authenticated runtime composition (explicit headless integration)

The bridge's opt-in `host_runtime` module provides these concrete APIs:

- Portable `authenticate_client(ClientConnection, ConnectionPermit,
  ClientOwnerKey, OwnerBinding, StreamRole, CancellationToken)` consumes an
  already pinned connection, reserved aggregate permit and existing native key.
  It exchanges bounded owner challenge/proof frames and returns the same
  connection/permit, never creates a key, trusts a changed host or retries.
  Desktop/mobile callers must finish foreground trust/enrollment first.
- `StreamRole::Control` then uses
  `ControlClient::on_authenticated_stream`, `handshake` and `request`.
  `StreamRole::Terminal` uses `host_terminal::establish`, snapshot adoption and
  the existing terminal handle. The role byte is sent only after owner proof.
  Every terminal stream authenticates independently; control authority is not
  transferable to another channel.
- Relay-only `HostRuntime::new(SessionControl, Arc<A>)`, where `A` implements
  `ProtectedPolicySource`, shares actual native control and terminal adapters.
  `Arc<HostRuntime>::serve(&mut HostConnection, CancellationToken)` consumes the
  existing relay listener; `serve_stream(HostStream, CancellationToken)` handles
  one actual SSH stream. Raw sockets, verified-owner arguments and asserted
  principals are intentionally absent. This paired composition advertises only
  current protected capabilities and the backend's current issuance namespace:
  Ensure/Create/ExplicitEnd execute on control; Attach/Detach execute only on
  independently authenticated terminal streams. Standalone `NativeControl::new`
  remains inventory-only, so a control-only consumer cannot imply terminal support.

The whole proof exchange and role admission have bounded deadlines; blocking
protected-policy/vault work retains its aggregate client permit even if its
waiter cancels. No policy guard spans network I/O. Existing frame/byte budgets,
per-operation current-policy checks, native authorities, receipt-only detach
publication and FIFO terminal output scheduling remain unchanged.
Both host-side policy acquisitions retry only Busy against the same original
15-second authentication deadline, reacquiring protected state each time.
The host reserves 100 ms within that deadline for a bounded authentication
`{"message":"refused","reason":"busy"}` frame; the portable client returns
`Error::Refused(Refusal::Busy)` at either phase rather than treating contention
as denial, absence or a successful authentication. The client never reconnects
or retries the proof. Cancelled blocking work retains its reserved client charge
until it drains; no verifier or lease is cached across a Busy wait.

Authored tests use signed SSH over exact-owned native loopback sockets,
including queued rekey with original-binding preservation and cross-connection
proof rejection. The opt-in native case additionally routes two owned daemon
terminals and verifies exact input isolation, independent inventory and
persistent detach. The four focused native TCP SSH tests pass on macOS; the
owned-daemon case passes after normal integration of the qualified session
correction (`8ebbaf29`) at `ae1ef27a`. Both independent terminal streams route
exact input, live control inventory remains available, and correlated detach
preserves both persistent daemons. Under concurrent native routes the read-only
inventory may return correlated Busy; its bounded fixture retry retains the
operation and requires eventual exact attached inventory, not a weakened refusal.
Additional actual signed-SSH/owned-daemon cases exercise original-issued
Create retries, Ensure, exact end and authoritative absence before recreation;
stale generation and adoption-gated takeover; key, host and session revocation
on live input while persistent local attachment remains usable; and real
temporary heartbeat/transport-loss deadlines. The native actor checks fresh
protected attachment authority on every frame/action and before output/replies,
not only at authentication or its periodic liveness check. Its 20-second
heartbeat renews the daemon-owned 60-second connected deadline; unexpected
closure records TransportLost under the original authority, never intentional
detach success. The daemon owns the subsequent 60-second grace/expiry. Transient cleanup Busy
retries only within the existing 15-second deadline, always reacquiring current
policy and original authority; denial, stale authority or revocation never retry.
Pending cancellation and lost-transport fixtures deliberately hold policy for
200 ms to prove cleanup survives contention rather than abandoning its ticket.

The fixed setup adapter (`7e27edd5`) and session correction (`28e0391a`) are
normally integrated. Production `CurrentOwnerPolicySource` retains the actual
selected-store enrollment lease and verifier. Constrained runtime test
policy/vault state is not native-vault, Dev Tunnels service/rekey or installed
qualification; first-connect approval, verified helper provenance and exact-head
independent review remain prerequisites. Installation/CLI activation is separate.

`festerm-host-protocol` contains transport-independent serde/UUID contracts.
It has no sessiond, PTY, GUI, native-store, cloud or async dependency. A separate
crate is necessary because placing shared contracts in the bridge would make
sessiond depend back on a crate that already depends on sessiond.

- `identity.rs`: canonical lower-case hyphenated UUIDv4 `HostId`,
  `LogicalSessionId`, `PrincipalId`, `OperationId`, `ConnectionId`,
  `AttachmentId`, `LeaseId`; `new`, `FromStr`, `TryFrom<String>`, `as_str`,
  Display and validated serde. Labels, hostnames and imported IDs grant nothing.
- `GenerationId::new(u128)` wraps the existing nonzero daemon incarnation,
  encoded as a canonical decimal JSON string. It is not replaced with a UUID,
  PID or logical session identity.
- `Epoch::new(u64)` rejects zero; `next` rejects exhaustion rather than wrapping.
  Epochs must be protected/journaled; restarting must never restore old consent.
- `wire.rs`: `Envelope<Request>`, `Envelope<Response>`, `Creation`, `Recipe`,
  `Lifetime`, `Target`, `Capabilities`, lookup/refusal/lease representations.
- `inventory.rs`: `AuthorizedInventory::capture` filters protected metadata
  before sorting/pagination; `page` requires the same host, principal and epoch.
- `resources.rs`: `Budgets::reserve`, `admit_client`,
  `ClientBudget::reserve_terminal_bytes`, RAII permits, `SessionGrant`,
  `LogicalState` and `AdmissionFence::revalidate`. These are not credentials.

The bridge's opt-in **`owner-auth`** feature adds `owner_auth.rs` without
changing default listeners or legacy frames. It reuses repository
Ed25519/getrandom/zeroize primitives already used by MCP; it does not depend
on the automation broker or import its authority.

## Wire and parsing

HOST uses marker `festerm-host-v1`, version 1. It is **not**
`festerm-bridge-v1`, bridge protocol 4, or a terminal recovery schema.
`Envelope` carries marker, version, host ID, operation ID and a tagged body.
Every logical/terminal operation has an explicit target; there is no default
session or fallback to a legacy attachment.

`decode::<Envelope<Request>>` / `encode(&envelope)` validate the whole message,
including nested recipes, cursors and returned inventory. Unknown/duplicate
fields, trailing JSON, invalid encodings, unsupported tags/versions and oversized
messages refuse. The encoder has a bounded writer, not an unchecked intermediate
serialization. Call these APIs at a wire boundary; raw `serde_json` decoding is
not the semantic-validation API. Public fields let trusted callers build values;
`Validate` must also precede storage or use after mutation.
Before adopting any reply, `Envelope<Response>::validate_for(&request)` checks
host/operation, response kind and logical/generation/attachment correlation,
including temporary creation lease ownership.
Decoding inspects the bounded envelope header first: a mismatched marker/version
returns UnsupportedVersion even when its future/legacy body has an unknown
schema. Current-version bodies still undergo full strict decoding. Zero-field
tagged variants are Rust struct variants (`Request::Capabilities {}`,
`Lifetime::Persistent {}`, and the non-running lookup results), preserving the
same JSON while rejecting extra authority/lifetime fields.

The transport reads a four-byte big-endian payload length and refuses
zero or more than 65,536 bytes **before allocating/reading the body**. One body
is one JSON object. The initial codec stage alone installed no listener; the
current explicit headless runtime consumes the authenticated framed transport.
Authentication uses the same bounded codec for `OwnerChallenge`/`OwnerProof`.
Terminal bytes never enter this control codec; the existing bounded
snapshot/input/output protocol and explicit recovery adoption remain unchanged.

## Operations, recipes and lifetime

`Request` separates Capabilities, List, Lookup, Ensure, Create, Attach, Detach
and ExplicitEnd. Attach/end pin logical identity **and exact generation**;
detach additionally captures attachment and optional lease/epoch. Lease and
lease epoch must either both be present or both absent. Takeover remains a
separate explicit request subject to daemon and host policy.

`Creation.attachment` captures the future attaching tab even before a frontend
lease is acquired. Temporary creation reserves its durable owning lease for
that attachment **before spawn**, returns it in `Response::Ensured`, and starts
the bounded grace if attachment never completes or the create reply is lost.
The later Attach must use that binding (or an explicit atomic lease transfer);
persistent create does not implicitly attach or become temporary.

`Ensure` is explicit resume-or-create intent, not permission to interpret a
failed lookup as absence. `Create` refuses an existing/uncertain reservation.
An operation ID identifies a journaled request/result; retries must compare
the entire owner/logical/recipe/lifetime intent and return conflict if it
changed. Stage 2 implements the local journal/spawn algorithm below; remote dispatch
and reviewed enrollment/channel integration remain prerequisites.

`ListProfiles` returns only enabled entries from the host's protected local
catalog; an entry remains discoverable while its shell is stopped. `EnsureProfile`
carries only that stable logical ID, catalog revision and attachment ID. The host
resolves and revalidates the saved recipe under the same journal boundary as
ordinary Ensure. Portable client metadata is not registration authority, and
generic Ensure/Create is denied for catalog-owned identities. Profile-scoped
creation does not grant ad-hoc shell creation permission.

The unreleased HOST envelope additionally carries `issuance_epoch` on
Ensure/Create requests, which require it. All other requests must omit it;
otherwise validation returns Malformed. `IssuedOperation { id, epoch }` captures
the current
protected namespace from authenticated capabilities for a **new explicit
action**. `Envelope::issued` constructs that request; the server obtains the
same pair with `issued_operation`. Responses echo the epoch and correlation
checks it, including refusals. Admission fences bind it independently of the
per-operation cancellation epoch. Bare OperationId client APIs must refuse
Ensure/Create. An uncertain retry retains the original pair and immutable
intent; reconnect, capability refresh, Stale or Unknown must never automatically
replace its epoch. A retired namespace yields Stale/Unknown, never a new create.
Only host-local journal serialization can rotate the namespace and safely retire
its operation ledger. Rotation cannot discard active generations or revocation
fences. Exact-target lifecycle requests remain generation/lease fenced and must
omit the creation-issuance epoch. Legacy daemon/bridge wire is unchanged.

A runtime capability advertisement enabling Ensure or Create must carry its
current protected issuance epoch. Protected enrollment templates omit it;
project the actual runtime issuer under reservation before advertising or
admitting creation.
For Ensure/Create, owner admission returns Stale if the policy has no advertised
epoch or the request's epoch is newer; older epochs remain unchanged for the
durable ledger to decide.
Verifier replacement retains the highest observed issuance epoch even while
creation is disabled, and refuses a lower replacement. This in-memory guard
does not replace durable journal/rollback protection across process restarts.

Inventory pages contain bounded per-target `unknown` metadata, repeated across
pages alongside the healthy session page. `capture_with_unknowns` filters both
sets by protected owner/sharing/revocation before publication. One uncertain
record cannot hide healthy peers, and a partial/omitted inventory never proves
absence; exact Lookup/Ensure must still reconcile protected native evidence.
In protected native inventory, a private-source fence's Unknown/Busy becomes
only that entry's Unknown metadata, without its label/summary. Fresh per-record
owner policy and aggregate publication admission still run; their errors,
including Unknown/Busy, remain hard refusals. Foreign/revoked records stay
filtered. This never grants attachment, declares absence or revokes the source.

The unreleased HOST envelope additionally carries `issuance_epoch` on
Ensure/Create requests, which require it. All other requests must omit it;
otherwise validation returns Malformed. `IssuedOperation { id, epoch }` captures
the current
protected namespace from authenticated capabilities for a **new explicit
action**. `Envelope::issued` constructs that request; the server obtains the
same pair with `issued_operation`. Responses echo the epoch and correlation
checks it, including refusals. Admission fences bind it independently of the
per-operation cancellation epoch. Bare OperationId client APIs must refuse
Ensure/Create. An uncertain retry retains the original pair and immutable
intent; reconnect, capability refresh, Stale or Unknown must never automatically
replace its epoch. A retired namespace yields Stale/Unknown, never a new create.
Only host-local journal serialization can rotate the namespace and safely retire
its operation ledger. Rotation cannot discard active generations or revocation
fences. Exact-target lifecycle requests remain generation/lease fenced and must
omit the creation-issuance epoch. Legacy daemon/bridge wire is unchanged.

A runtime capability advertisement enabling Ensure or Create must carry its
current protected issuance epoch. Protected enrollment templates omit it;
project the actual runtime issuer under reservation before advertising or
admitting creation.
For Ensure/Create, owner admission returns Stale if the policy has no advertised
epoch or the request's epoch is newer; older epochs remain unchanged for the
durable ledger to decide.
Verifier replacement retains the highest observed issuance epoch even while
creation is disabled, and refuses a lower replacement. This in-memory guard
does not replace durable journal/rollback protection across process restarts.

Inventory pages contain bounded per-target `unknown` metadata, repeated across
pages alongside the healthy session page. `capture_with_unknowns` filters both
sets by protected owner/sharing/revocation before publication. One uncertain
record cannot hide healthy peers, and a partial/omitted inventory never proves
absence; exact Lookup/Ensure must still reconcile protected native evidence.

`Recipe { shell, args, cwd }` uses an argument vector, never a shell command
string. Optional shell means the host's default and requires an empty argument
vector. Shell/cwd are nonempty when present, at most 4,096 bytes; at most 32
arguments, each at most 1,024 bytes; combined recipe at most 16 KiB. Control
characters are refused. These are execution recipes as the configured OS user,
not sandbox or filesystem/MCP grants. Native shell/cwd eligibility is still the
session manager's responsibility. Recipes compare structurally; don't normalize
them into shell text. Name is a bounded label (128 bytes), never identity.

`Lifetime::Persistent {}` survives detach/host-bridge exit, not OS reboot.
`Temporary { reconnect_grace_seconds: 60 }` accepts only the initial 60-second
policy; qualification is pending. An owning `TemporaryLease` carries a distinct
lease ID, monotonic epoch and attachment. The daemon-owned durable supervisor implements
intentional-disconnect termination, unexpected-loss grace,
generation-fenced expiry and atomic takeover/lease transfer independently of
bridge uptime. Stale detach must not kill a replacement. Attaching a temporary
client never converts an existing persistent session into temporary lifetime.
These are local APIs, not evidence of mobile/network lifecycle qualification.

## Local durable session control (stage 2)

`festerm-sessiond::host_control::SessionControl` depends on the shared contracts,
not the bridge, GUI or setup crate. `open(root)` selects the installed helper;
`with_helper(root, helper)` is a trusted installation/test seam, never a request
field. All record parsing is bounded (4 MiB active journal, at most 64 logical
records and 128 operation digests; lease records at most 4 KiB). Existing
private-directory, ownership, no-follow, exclusive-file, atomic-replace and
synchronization protections apply. No credentials are serialized.

The private journal try-lock serializes owners/logical IDs without queued
workers. Native starts additionally use the existing per-name start lock shared
with ordinary launch/managed repair. Saturation is Busy, never another launch.
Read-only native snapshots use complete private atomic checkpoints without
holding the mutation lock across file/ACL I/O. Mutations retain the validated
directory handle and serialize fresh CAS checks/publication; legacy nonprivate
reads remain locked. Native admission still fences exact generation and writer.
HOST reserved launches retain ADR 0085's owned-journal policy: matching native
metadata alone cannot adopt a generation whose exact launch journal is missing.
The ordinary detached-launch compatibility path keeps its existing policy.
The parallel lifecycle/enrollment foundation uses one shared staged,
fsynced, no-replace publication helper. Its interrupted-write regression remains
at the shared storage boundary; setup additionally tests its delegated wrapper,
so integration does not restore a divergent publication algorithm.
Uncertain pending reservations count against the two-create bound until safely
adopted or explicitly abandoned locally. `issuance_epoch(owner, admit)` durably
publishes the current namespace; a caller captures it once in `IssuedOperation`.
At operation capacity, atomic namespace rotation clears the compact ledger.
Before publishing a rotated namespace, a fresh admission callback receives that
actual new epoch under the same reservation; its guard spans durable publication.
There are no per-request receipts or per-logical tombstone archives. A captured
retired/future scope is Stale before reconciliation or effects, never refreshed
into creation. Within the current scope, full immutable intent includes owner,
creation fields and create-only semantics; retries recover only the recorded
generation. Explicit new operations can still resume live sessions after rotation.

At logical capacity, only the minimum one requesting-owner, nonrevoked,
known-Absent record may be reclaimed, with atomic namespace rotation. Other
owners' records and revoked fences are untouched. A fresh explicit request may
reuse the **same logical ID**, with a fresh generation; after full record
reclamation its disposition is Created rather than retained-history Recreated.
The durable generation high-water survives retirement and clock rollback.
Exactly 64 private physical native names bound permanent name locks and
per-name bounded lifecycle logs. These are implementation slots, not logical IDs.
Generation launch/lease/socket artifacts are removed only after positive proof.
At capacity, stored Running/Ending records are not automatically treated as
Absent: an authorized inventory/inspection can reconcile owned dead generations,
then the caller retries Busy with its original unchanged operation and scope.

`retire_local(owner, exact_target)` is supported protected **local maintenance**,
not a wire operation. It can retire a known-Absent identity or abandon an
ambiguous Launching reservation. Abandonment seals its generation lease under
the native start lock, then must acquire the lifetime daemon lock and positively
verify exact registry/generation absence. On journal contention, a bounded
read-only protected checkpoint can only return Denied for a foreign/missing
logical owner; a matching owner still receives Busy, never authority from that
snapshot. A corrupt checkpoint fails closed as Storage. The locked transaction
revalidates every ownership/generation/revocation check before any effect.
Owner journal/native-start contention is Busy; unavailable native registry
evidence (including its contended lock) or malformed/missing required evidence
is Unknown, never absence. A durable artifacts-retired
checkpoint precedes deletion, so crash recovery completes cleanup idempotently.
Delayed helpers cannot recreate removed old generation locks or obtain a live
lease. Only successful proof restores capacity and permits later same-ID creation;
old captured requests remain Stale.

Running sessions refuse retirement. Revoked sessions remain accounted, including
live persistent shells; revocation does not kill them or forget local management.
`observe_local` and `end_local` operate on exact protected owned generations.
Only `reconfirm_local(owner, target, observed_revision)` after known absence and
new explicit local consent may retire a revoked fence. These are not remote
administrative APIs. Storage errors fail closed. Version-1 prerelease journals
are unsupported; missing halves of an existing journal never reset its namespace.
No automatic migration/deletion/adoption is authorized; local investigation must
preserve live shells and the default-No exact-generation migration stop rule.

Each method's admission callback receives fresh protected `AdmissionState`
(`SessionGrant`, record revision, effect and `issuance_epoch: Some(current)`)
under journal serialization. Project that actual epoch into fresh owner policy
for Ensure/Create; never recursively call the issuer accessor under this lock,
use a constant, or freshen the original `IssuedOperation`. It
returns a scoped policy guard covering durable effect commit or publication.
The guard is released before waiting for native startup/attachment IPC; a fresh
guard checks the actual post-commit state before publication. Revocation can
therefore proceed while a previously committed creation finishes. A late denial
returns `CommittedButNotPublished`, not absence or successful cancellation.
Do not compare the initial absent fence with the deliberate running result:
freshly authorize the actual state/revision. The endpoint must revalidate again
at physical delivery and retire revoked connections/attachments.

- `ensure(owner, issued_operation, creation, create_only, cancelled, admit)` journals
  original recipe/lifetime/attachment intent and a fresh reserved generation
  **before** launching. It invokes the real non-attaching helper, never creates
  an in-memory-only success, and records the exact native identity. Resuming a
  live session needs no creation permission; fresh creation checks current
  absence and the separate creation grant. `create_only` refuses an existing
  logical record. Same operation with changed intent conflicts; different
  operations cannot bypass a running/unknown reservation. Running recipe
  collisions refuse without replacing the process.
- `lookup` / `inspect` and bounded `inventory` reconcile private metadata without
  frontend admission. `inspect` supplies the protected grant plus actual
  summary; `inventory` filters owner/revocation before labels and returns healthy
  `sessions` alongside bounded authorized `unknown` targets. One bad native
  record does not hide healthy sessions. Empty inventory
  never substitutes for lookup absence. Denied, revoked, storage errors, replaced
  generations and unbound uncertain launches are not Absent. A bound dead
  incarnation becomes authoritative absence; a later explicit ensure can
  recreate with a fresh generation and edited future recipe.
- A crashed/lost-reply creation can adopt only its reserved generation and
  fingerprint. A reservation without enough native evidence remains Unknown,
  even across repeated requests; investigate locally instead of deleting the
  journal or blindly spawning. Cancellation after committed creation returns
  the actual outcome with its cancellation observation. No terminal input is
  journaled, resent or replayed. A temporary unadopted result also supplies opaque
  `initial_lease_authority`: `cancel_initial_lease` can stop only that original
  creation before any pending/adopted transfer, never authorize terminal access.
- Replaying an already committed Ensure still reconciles its exact native lease
  under nonblocking locks. A held generation lease can therefore return Busy
  before publishing the stored result, without changing its journal, lease or
  issued ledger. Retain the original issued operation and immutable creation
  intent across that contention; do not submit another spawn or infer absence.
  Success must retain the exact generation and original creation disposition.
  Busy is not success, and another refusal is not an interchangeable retry hint.
- Reconciliation with no exact launch journal cannot write a fresh reservation
  or execute a helper, even when an active persistent daemon lease exists.
  Revoked records do no native reconciliation. Transient native observation
  failure reports Unknown while preserving the bound Running phase/revision;
  it does not fabricate another pending creation.
- `attach` returns **`PendingAttachment`**, not Attached success. Its existing
  `PersistentSession` exposes the deferred recovery snapshot. The endpoint must
  forward it, wait for frontend adoption, acknowledge adoption, then poll
  `attachment_outcome` for persistent or temporary ownership commit. Every
  host-controlled attachment is ticketed and returns an opaque owned
  `AttachmentAuthority`. Local admission `FSA5`
  extends `FSA4` with one canonical 36-byte operation ticket; it is not a remote
  HOST frame or protocol downgrade. Only a protected pending lease accepts it.
  The sole daemon writer loop commits lease epoch/attachment transfer immediately
  beside writer replacement, after adoption. An obsolete disconnect cannot end
  the new owner. Legacy admission cannot bypass a temporary lease. Existing
  persistent/legacy daemon attachment and takeover remain unchanged.
  Before reservation, registry/per-generation lock contention is nonblocking
  Busy, including the first attachment after Ensure. Once a pending reservation
  is written, failure to prove cleanup or publish admission can instead return
  OutcomeUncertain; neither refusal proves frontend adoption or writer transfer.
  A caller retains its original issued creation
  operation, exact target and attachment intent; Busy is not absence or authority
  to issue another creation. Fixture coverage holds the exact lease lock and
  proves unchanged lease bytes/operation ledger before admitting that attachment.
  Recovery waiting is nonblocking for the daemon loop: the current writer keeps
  handling input/output while the one candidate adopts. Post-snapshot terminal
  and control output is staged by bytes (at most 512 KiB, including allocation
  headroom), not by the live client's 64-frame queue. More than 64 small chunks
  can therefore survive delayed adoption and drain in order before newer output.
  Saturation
  cancels the candidate without stealing the current writer. After ADOPTED, the
  candidate worker still waits for actual daemon ownership commit before
  accepting terminal commands. A new client's configuration, admission or refusal
  write failure is local to that client, never daemon/PTY shutdown; listener
  failures remain errors. No native wire or recovery deadline changes.
- `with_attachment_authorized(authority, admit, action)` holds current policy and
  per-generation lease guards across one nonblocking local action. Exact grant
  revision, native PID/generation liveness, writer epoch, ticket and optional
  temporary binding must match. It performs no global journal locking/parsing,
  maintenance, spawn, registry scan or native IPC. The callback has
  `issuance_epoch: None`: this path neither reads nor advertises a creation scope.
  It must still supply fresh protected owner/connection policy, never a copied
  admission fence. `with_pending_attachment_authorized(authority, admit, action)`
  separately permits recovery retrieval/adoption for the exact live
  pending transfer (or that same committed transfer), never Attached success.
  Network waits must occur after these guards drop. Daemon transfer commit
  retries transient lease-lock contention for at most one second, also capped
  by its observed pending and lifetime deadlines, then fails without displacing
  the old writer.
- `cancel_attachment(authority, admit)` serializes with daemon transfer and reports
  cancelled before commit versus the actual committed `Option<TemporaryLease>`.
  `maintain_lease(authority, disconnect, admit)` renews only
  the adopted current lease; intentional disconnect stops that exact lease;
  first unexpected loss starts 60 seconds of grace without duplicate loss
  notifications extending it. Without a bridge, the last renewal expires in at
  most 60 seconds. Generation-scoped private deadlines survive bridge/supervisor
  restart; the actual daemon loop also applies a monotonic cap, including during
  output backpressure and recovery waits. No bridge process must stay alive to
  run cleanup. Restart does not renew a lease. Intentional detach produces an
  opaque `DetachmentReceipt`; `with_detachment_receipt_authorized` rechecks fresh
  policy, exact grant/writer and committed lease revision for **publication only**,
  even after temporary stop. Ordinary terminal actions still reject stopped
  leases; state change/revocation fences the receipt. Persistent detach advances
  writer epoch without stopping the shell. Retain the original authority for
  outcome/cancellation/heartbeat/cleanup; never mint a fresh fence from a stale one.
- `end` returns **`EndOutcome::StopRequested`**, a durable exact-generation stop,
  not observed process exit. Reconcile absence before sending an Ended result.
  Before that stop intent commits, contention returns Busy without changing
  the target/lease. The control route deliberately returns OutcomeUncertain
  after durable StopRequested, never Ended. Retain the same operation and exact
  target across precommit Busy; do not repeat stop after observing its commit.
  Local consent revocation fences pending/native remote admission; persistent
  shells remain alive. The future endpoint owns closing already established
  revoked remote relays. No local administrative API becomes remote by default.

Windows host-controlled starts refuse denied job breakaway rather than claiming
bridge-independent lifetime while sharing its job; legacy native launches keep
their documented fallback. Native qualification of that refusal and successful
independent ConPTY-tree ownership remains required.

The owned Unix integration fixtures launch repository `festerm-pty-test-child`
processes and real detached daemons. Build that child before running
`cargo test -p festerm-sessiond`. Windows ConPTY/job/breakaway, Linux service,
reboot, update/uninstall and physical-mobile grace evidence remain native gates.
No installed service, real user session, account or cloud resource is touched.

`LookupResult::Absent` is explicit and distinct from Denied, Offline, Unknown,
Busy and Incompatible. Only reconciled protected metadata under current admission
may produce it. A parsed client copy or an empty/partial inventory is not proof
of absence and never grants execution. Revoked records require new explicit
authorization; absence must not erase tombstones. `Refusal::OutcomeUncertain`
requires reconciliation, not another spawn. Reconnect never replays input.

## Concrete initial owner authentication

### Why an additional proof is required

The legacy tunnel uses scoped host/connect bearer tokens, host-key pinning and
inner SSH `auth_none`. Neither a bearer connection nor a client-supplied GitHub
numeric account ID proves a person to the inner host. `/user` verification in
the provisioning client cannot be silently promoted to end-to-end remote
principal verification. HOST therefore uses **explicitly enrolled owner signing
keys** in addition to the existing private service ACL and host-key trust.
There is no new identity provider, borrowed OAuth token, anonymous ACL or
management-token authentication.

<a id="enrollment-and-secret-boundary-transport-integration-still-gated"></a>

### Enrollment and secret boundary (native/first-connect qualification gated)

1. A foreground local setup operation authenticates the configured OS user
   through existing protected setup/consent boundaries and selects the intended
   provisioning account. It creates a stable host-local owner `PrincipalId`.
   Reuse `host_identity::HostIdentity`'s stable UUID and SHA-256 host-key
   fingerprint from its protected identity file; do not generate a competing
   host identity or replace it from client metadata. Enrollment consent uses
   the existing `profile_hosting`/`setup_storage` owner-only storage principles,
   separately from portable configuration.
2. Each authorized device generates a dedicated **per-host** `OwnerSigningKey`.
   Its seed is stored through existing native `SecretBytes`/opaque-reference
   vault storage by default. A deliberate headless-only protected-file selection
   may instead hold the credential and anchor, bound to that installation/origin.
   There is no automatic vault-failure fallback or desktop/GUI file policy.
   Never store it in TOML, portable recipes, exports, cloud metadata,
   command arguments, environment variables or logs. `OwnerSigningKey` has no
   Debug/Clone/serde; exported seed views are zeroizing.
3. Via a trusted operator channel, transfer only the public key to the host.
   The local operator explicitly confirms the exact host/owner/device key and
   records it in owner-only protected consent (maximum four keys). Existing
   grants demonstrate the storage boundary; no remote enrollment endpoint or
   automatic account-based key adoption is permitted. Additional devices need
   another explicit local enrollment, not proof copied from another channel.
4. Account IDs remain public provisioning hints. Public keys map to the
   configured owner only, not an asserted GitHub user or creator-specific ACL.
   Permission/key changes advance protected host/grant epochs before publication.
   Removing a device invalidates its live/pending admission. The authenticated
   runtime closes affected streams using fresh policy; the local enrollment
   helper itself owns neither transport nor client first-connect UX.

The opt-in `festerm-host-setup/owner-enrollment` feature now implements protected
local persistence through `Store::owner_enrollment() -> OwnerEnrollment`.
`initialize(identity_filename, account)` loads the existing stable `HostIdentity`
through the verified private installation handle (never generates a replacement)
and requires the exact existing Provisioned host/account binding before creating
a local principal with no keys or permissions. Arbitrary pre-provision account
selection is refused. Each policy read reloads that exact identity;
changed/missing host identity or a changed provisioning account refuses admission.
`enroll(revision, key, confirmed_fingerprint)`, `revoke` and `rotate` compare the
current revision; fingerprint confirmation is exact `ED25519-SHA256:` of the raw
Ed25519 public key, distinct from the SSH host-key fingerprint. Four active keys
and 64 lifetime entries bound the store; revoked-key tombstones cannot be
reenrolled. Key import does not enable access or shell creation.
`approve_permissions` is separate host-local consent, never a remote request or
config import. Creation also requires existing host settings permission; a later settings deny
masks effective creation without invalidating the stored record or blocking
revocation/permission removal. New creation approval still requires settings
consent. Remote
admission additionally requires the lifecycle's Provisioned phase (not a Ready
claim). The default headless controller consumes this API through separate
foreground `approve-owner`; there is no remote/implicit enrollment. Client
foreground approved-context/key/index and UI qualification remain separate.

The private installation journal lease serializes enrollment, lifecycle and
fresh admission. `current_policy() -> CurrentOwnerPolicy` owns that short lease
and exposes `verifier()`: authorize against it and return the guard as the
backend admission callback's `G`, so reservation/publication retains the policy
guard but drops it before startup/attachment waits. Reacquire for final effects.
`with_current_verifier` is a short closure convenience, never network I/O;
cached verifiers are not current policy.
Every policy mutation advances the grant revision, fencing pending proofs and
live admission. Observed lifecycle epochs advance a persisted high-water.
The native vault holds a fixed approximately 100-byte revision/record-digest/
predecessor anchor, not the full policy JSON (which must fit neither Windows'
2,560-byte credential limit nor one credential per history entry). The policy
remains bounded to 16 KiB and 64 historical keys in protected private files.
A complete prepared record is synchronized before anchor update, followed by
atomic committed-record publication. Initial creation first durably reserves the
exact opaque reference, then uses `SecretStore::create_reserved` without replacing
existing data, so failed creation/publication retains a recoverable receipt.

Interrupted publication or stale disk state refuses ordinary admission.
Explicit local `reconcile()` under the installation lease only publishes the
prepared record matching the selected store's exact revision/digest/predecessor.
It validates installation/origin/storage, existing stable identity, account,
forward revision and retained compromised-key tombstones. A merely newer,
tampered, foreign or uncommitted prepared record is not consent. If the current
record already matches the anchor, uncommitted proposals are ignored. Missing
anchors, corrupt predecessor evidence and old full-JSON anchor formats require
local review, not reset/adoption or silent format migration. Native locked/
unavailable errors request unlock/retry, with no storage fallback.

`Store::owner_enrollment_with_storage(OwnerStorage::HeadlessProtectedFile)` is an
explicit advanced **headless-only** alternative. It records exact origin,
installation and storage selection, uses the same no-follow owner-only private
handle boundary, and refuses switching an existing policy to another backend.
Its `ExplicitHeadlessFileStore` holds credentials/anchors separately from public
policy metadata; `ClientOwnerKey::generate_headless/open_headless` preserve the
same per-host approved binding and opaque-reference semantics. This is not
unencrypted data in portable config, nor a fallback when SecretService is down.
Without that explicit selection, headless Linux needs its native SecretService.
**Weaker guarantee:** rolling back the whole selected protected file store/home
can also roll back its anchor and restore revoked state. That attack is not
claimed resisted; likewise native-store rollback itself is outside the native
anchor guarantee. Native private-path/credential/service qualification remains
manual; the library option exposes no setup UI or remote enrollment endpoint.

The host `Store` wrapper hard-enforces its protected journal's Headless origin.
The lower-level bridge/client file-store constructor cannot identify GUI versus
CLI callers: its `origin=headless` marker binds a namespace, not verified origin.
Client library selection is explicitly the trusted composition root's
responsibility. No desktop/mobile composition selects it today; future ones must
remain native-only. Any future headless CLI must obtain protected deliberate
opt-in and validate origin before selecting files, never infer consent from
portable settings, this marker or a vault failure (`HOSTAUTH-01`).

`ClientOwnerKey::generate_native/open_native` store the generated seed and exact
`OwnerBinding` together through the existing native store. The handle exposes
only public bytes and an opaque reference for protected local credential
metadata. Reopening refuses changed installation, host/key, account or owner;
no OAuth credential borrowing is involved. Secret buffers are zeroized. Client
key deletion is retryable and distinct from host-side revocation.

The durable initialization receipt also fixes the selected backend, origin and
installation before credential creation. Every resume/reconciliation checks it;
switching native/file modes after an interrupted initialization refuses without
discarding either anchor or prepared evidence. Untyped old receipts require
local review, never automatic adoption. Reserved native creation is serialized
by the installation lease and random reference, not a native cross-process CAS.

### Protected permissions and current runtime issuer

Protected enrollment stores permission templates, not a runtime issuance
namespace. `Capabilities::validate_permissions()` checks their logical flag
relationships; wire `Capabilities::validate()` remains stricter and requires a
current epoch for advertised Ensure/Create. Enrollment refuses a persisted
runtime epoch. Enabling local creation permission without one is valid consent,
not an advertisement or authority to create.

Enrollment uses the distinct `OwnerVerifier::from_protected_permissions`
constructor, which refuses a supplied runtime issuer. Public
`OwnerPolicy::validate()` and `OwnerVerifier::new/replace` retain their strict
runtime-policy requirements, including the existing missing-issuer regression.

`OwnerVerifier::capabilities()` is the runtime advertisement view: without an
issuer it removes Ensure/Create and creation permission while preserving
read/attach/detach capabilities. Do not publish `policy().capabilities` as wire
capabilities; that is the protected permission template.

Inside the protected backend composition/admission reservation,
`OwnerVerifier::with_issuance_epoch(actual)` creates an owned projection from
the current protected runtime issuer, retaining enrolled keys, owner/session
permission epochs and any issuer high-water mark already held by its receiver.
It rejects an issuer below that mark, including after a replacement stopped
publishing an epoch. Projection is immutable: it does not update the original
template. Each fresh enrollment/current-policy reload starts without an issuer
watermark, so this check applies only within one retained projection chain.
Rollback protection across reservations and process restarts belongs to the
protected durable backend. Never cache old enrollment as current authority just
to retain the in-memory check.
Only the issuer field changes; this is not a permission transition or owner
revocation. Never supply a request header, guessed/default epoch or cached
advertisement. A `None` hotpath state uses the original verifier and must not
advertise creation.

If issuing/inspecting the namespace rotates it under the reservation, capture
the final current scope under the protected callback and verify that it equals
the returned issuer before publication. Keep the existing protected admission
guard through the backend decision. This integration requirement does not
qualify an unimplemented endpoint or an unreviewed backend path.

A new advertised issuer applies to newly captured operations only. Never
refresh an uncertain client's original `IssuedOperation` or mutate its request;
older issuances remain the durable ledger's decision.


Protected enrollment stores permission templates, not a runtime issuance
namespace. `Capabilities::validate_permissions()` checks their logical flag
relationships; wire `Capabilities::validate()` remains stricter and requires a
current epoch for advertised Ensure/Create. Enrollment refuses a persisted
runtime epoch. Enabling local creation permission without one is valid consent,
not an advertisement or authority to create.

Enrollment uses the distinct `OwnerVerifier::from_protected_permissions`
constructor, which refuses a supplied runtime issuer. Public
`OwnerPolicy::validate()` and `OwnerVerifier::new/replace` retain their strict
runtime-policy requirements, including the existing missing-issuer regression.

`OwnerVerifier::capabilities()` is the runtime advertisement view: without an
issuer it removes Ensure/Create and creation permission while preserving
read/attach/detach capabilities. Do not publish `policy().capabilities` as wire
capabilities; that is the protected permission template.

Inside the protected backend composition/admission reservation,
`OwnerVerifier::with_issuance_epoch(actual)` creates an owned projection from
the current protected runtime issuer, retaining enrolled keys, owner/session
permission epochs and any issuer high-water mark already held by its receiver.
It rejects an issuer below that mark, including after a replacement stopped
publishing an epoch. Projection is immutable: it does not update the original
template. Each fresh enrollment/current-policy reload starts without an issuer
watermark, so this check applies only within one retained projection chain.
Rollback protection across reservations and process restarts belongs to the
protected durable backend. Never cache old enrollment as current authority just
to retain the in-memory check.
Only the issuer field changes; this is not a permission transition or owner
revocation. Never supply a request header, guessed/default epoch or cached
advertisement. A `None` hotpath state uses the original verifier and must not
advertise creation.

If issuing/inspecting the namespace rotates it under the reservation, capture
the final current scope under the protected callback and verify that it equals
the returned issuer before publication. Keep the existing protected admission
guard through the backend decision. This integration requirement does not
qualify an unimplemented endpoint or an unreviewed backend path.

A new advertised issuer applies to newly captured operations only. Never
refresh an uncertain client's original `IssuedOperation` or mutate its request;
older issuances remain the durable ledger's decision.

### Real pinned SSH channel owner proof

The original blocker was concrete: vendored russh 0.62.5 kept its signed KEX
session identifier private and neither stream exported a shared connection
**and channel** binding. The narrow vendor patch now mints nonconstructible
`russh::ChannelBinding` values from that original session identifier and
role-labelled actual client/server channel numbers at authenticated open/
confirmation paths. The original identifier survives rekey; anonymous/no-KEX
outer relay streams never receive a binding. Exporter bytes are not a credential.

`VerifiedHost` still approves the exact SSH host key before the inner connection
can open channels. `ClientConnection` privately captures that actual pin and
channel binding; replacing its public stream invalidates owner signing. Server
`HostStream` retains its actual loaded stable `HostIdentity` binding, not a
client-supplied identity. Neither side accepts public trust booleans or caller-
constructed exporter bytes.

The portable `client,owner-auth` build includes client challenge/proof helpers;
server pending and authenticated-stream types additionally require `relay`.
The API is:

1. `HostStream::challenge_owner(&OwnerVerifier)` returns noncloneable
   `PendingChannelOwnerChallenge`; transmit its `challenge()` as bounded JSON.
2. `ClientConnection::prove_owner(&ClientOwnerKey, &OwnerBinding, &ChannelOwnerChallenge)`
   opens only native credentials with the exact current locally approved
   installation/host/key/account/owner. Explicit headless file credentials use
   `prove_owner_headless(&ExplicitHeadlessFileStore, ...)`, never native failure
   fallback. The challenge must match this actual pinned channel.
3. `HostStream::authenticate_owner(self, pending, &proof, &current_verifier)`
   consumes the exact stream/pending value and verifies current enrollment,
   epochs, nonce and monotonic expiry. Every result consumes the challenge.
   Success returns sealed `OwnerAuthenticatedStream`; `into_parts()` transfers
   the **same actual stream**, `VerifiedOwner` and `OwnerConnectionGuard`
   together. Keep the guard through shutdown; freshly authorize every operation
   under the protected policy lease. Do not combine authority with another stream.
   Failure returns opaque `OwnerAuthenticationFailure`; its `into_parts()`
   returns the same unauthenticated stream and typed reason, never owner
   authority. Send a bounded typed Denied/Stale reply under the endpoint's
   deadline, then close; the pending challenge remains consumed.

The signed message starts with
`fesTerm HOST owner client-to-host SSH channel proof v1\0`, the actual exporter,
then the existing canonical challenge (host/key, owner, connection, epochs
and nonce). Expiry is enforced by the host's monotonic pending-challenge
deadline; no TTL or expiry field is signed. This rejects relay/reflection,
different channels/connections,
old unbound signatures and replay. `require_owner_channel_binding()` remains
fail-closed for absent/mismatched bindings. Lower-level `OwnerSigningKey::prove`
is still only the legacy contract primitive, not a production stream adapter.
The helpers implement no listener or automatic challenge/framing loop; pending
slots, frame bounds, timeout/cancellation and real endpoint composition remain
the routing owner's responsibility. Independent review and native qualification
are required before exposing HOST.

First-connect UX is also deferred: use explicit advanced host-local public-key
import/fingerprint confirmation or an integrated foreground setup handoff, never
automatic bearer enrollment. The normal future flow must not require connection
JSON; this slice chooses neither new controls nor a pairing service.

### Authentication and admission algorithm

- Admit an aggregate client slot first. Verify the encrypted transport against
  the **locally approved** host ID/key, using the existing explicit unknown/
  changed-host trust flow. Discovery metadata is not approved trust.
- `OwnerVerifier::challenge` makes a cryptographically fresh 256-bit nonce and
  connection ID. Retain the non-cloneable `PendingOwnerChallenge` on that exact
  encrypted stream, with a monotonic 15-second deadline. Never index pending
  authority using an asserted client connection ID; only one challenge per
  admitted connection.
- `OwnerSigningKey::prove` checks the challenge against expected local trust,
  and signs a distinct fixed-field binary domain:
  `fesTerm HOST owner authentication v1\0`, protocol version, host ID/key
  fingerprint, owner principal, connection ID, connection/host/grant epochs,
  nonce. All variable encodings are fixed-size and canonical.
  **Only the same host-key-verified channel that received the challenge may
  invoke this API**; no cross-channel signing/forwarding oracle or downgrade.
- Consuming `PendingOwnerChallenge::verify` checks deadline, current enabled
  policy/epochs and a strict Ed25519 signature from one enrolled, non-weak key.
  Every outcome consumes the pending object; failed/late proof closes the
  connection. No account field is accepted as proof.
- The result is a non-serializable `VerifiedOwner` and non-cloneable
  `OwnerConnectionGuard`, not an access token. Keep the guard on the exact
  transport, not in an operation task; dropping it denies further admission
  even if work retains the verified owner.
  `authorize` separately checks current policy, host/principal/epochs,
  implemented/permitted operations, and independent `creation_allowed`.
  Supported Ensure can resume an authorized running generation while creation
  is disabled; absent Ensure/Create cannot execute without that grant.
  Temporary operations require their independent capability.
- Every logical operation additionally requires a **protected local**
  `SessionGrant`: matching owner/logical ID, explicit remote access, not
  revoked/unknown, and the exact running generation for attach/detach/end.
  New logical records can be prepared only from explicit authenticated creation
  intent under the manager's journal lock; absence cannot be inferred by deleting
  a denied/uncertain record. Manager integration must compare recipes and
  serialize reservations before effects.
- Capture the complete admitted request, connection/host/grant/operation epochs,
  host/principal/logical/generation/operation IDs and admitted logical
  state/record revision in `AdmissionFence`. Request contents are redacted from
  its debug output. A reused operation ID cannot change a recipe, attachment,
  takeover flag or other intent during reauthorization. The durable journal
  must still compare the entire intent on retries. `SessionGrant.revision` is a protected nonzero `Epoch` that
  advances on every record transition, including Absent → Running → Absent.
  Ensure/Lookup captures must change on a running-generation replacement even
  though their requests do not carry a generation pin. Revalidate against fresh
  authoritative state under the **same admission/journal boundary as the
  disclosure or daemon IPC**. Checking two copies of a captured fence is not
  revalidation. Never hold installation, policy or admission/journal guards
  across network I/O; revoke/cancel first,
  then reconcile late work. Connection retirement invalidates all its captures.

The separate bounded cloud-operation serialization lease may span its network
operation. It prevents duplicate cloud work, is not current policy/installation
authority, and does not retain those short-lived guards or prevent revocation.

## Aggregate admission and fairness

| Resource | Bound |
| --- | --- |
| Admitted encrypted clients / attachments | 4 / 4 per host |
| Protected logical session records / live sessions | 64 (including reservations/tombstones until safely retired) |
| Pending creates / control operations | 2 / 8 |
| Idempotency records | 128; unresolved results cannot be evicted to authorize a duplicate |
| Control JSON / control queue bytes | 64 KiB / 512 KiB, separately reserved from output |
| Terminal queued bytes | 2 MiB global and 512 KiB per client |
| Initial terminal snapshot | 8 MiB serialized; one in-flight transaction per shared host budget; separate from live queues |
| HOST declared history policy / restored history charge | 64 MiB / 8 MiB (declaration does not preallocate) |
| Authorized inventory page / snapshot | 16 / at most 64 entries |
| Pending inventory snapshots | One per admitted client; retire on 15-second control deadline/epoch change |
| Authentication / control deadline | 15 seconds each |
| Control idle / partial-frame deadline | 300 seconds before first byte / 15 seconds after first byte |
| Owner public keys / temporary reconnect grace | 4 / 60 seconds |

Permits are non-cloneable and release exact charges on drop. A per-client byte
permit retains its client slot even after the connection owner drops. Poison,
counter overflow and saturation refuse immediately; do not queue unbounded
tasks waiting for permits. Reserve before spawning/allocating; keep durable
session/idempotency charges until the journal safely retires records. Saturated
metadata requires explicit reconciliation/cleanup, not silent reuse of IDs.
Existing per-session frame, 8-MiB snapshot, channel and recovery limits are not
increased. These component budgets are not a process-RSS promise.

The endpoint must prioritize control/revocation, then schedule at most one
64-KiB terminal chunk per ready client in round-robin order. No terminal output
may use the reserved control budget. The helpers enforce capacity, **not an
implemented fair scheduler**; scheduler/deadline/channel-integration evidence
is a stage-3 gate. No locks may span network I/O.

Inventory filters owner/private/revoked records before pagination; no total
private count is returned. A cursor selects only within its retained
host/principal/epoch-bound snapshot. Forged offsets cannot add records or make
an authoritative absence claim. Refresh creates a new bounded snapshot;
epoch change invalidates all pages.
Reply correlation additionally requires each continuation to advance by exactly
`PAGE_SIZE` from the requested offset (or from zero for a first page). Repeated,
backward or skipped cursors refuse rather than trapping the client in a loop.

## Evidence and remaining gates

### Unexposed stage-3 framed dispatcher and paired transport core

`festerm-tunnel-client::host_control` implements the four-byte big-endian
framing, length-before-allocation refusal, aggregate connection/control/byte
permits, immutable account/endpoint/host binding and sequential RPC correlation.
Capabilities must complete before other requests. Both client and server enforce
the negotiated operation flags; unadvertised operations return correlated
`Unsupported` without executing the backend. The client preserves typed refusal
reasons even during handshake. Each client exchange has one
15-second deadline including writes; cancellation, dropped futures, invalid
correlation, incompatible versions and transport failures permanently retire
the stream. Replies preserve refusal/uncertain states; no failure becomes
absence and no request/input is automatically retried.

`ControlClient::issue_operation()` captures the negotiated creation namespace
in an opaque `IssuedControlOperation`, together with the immutable account,
endpoint and host binding. `request_issued()` accepts that original object for
Ensure/Create; reconnecting to the same binding never substitutes a newer
epoch. A different binding refuses locally before writing. Bare operation IDs
cannot create, and creation scopes cannot be attached to lifecycle requests.
Every reply, including local Unsupported and server refusals, echoes the exact
original scope; a wrong echo permanently retires the connection.

The bridge's opt-in `host-routing` feature provides `host_control::serve_control`,
not a listener. Its connection permit must be reserved before socket/task
allocation. It consumes a real `VerifiedOwner` and connection guard, checks the
current protected host gate before work/publication, and dispatches through the
minimal `SessionBackend`/`OperationAdmission` reservation seam. Workers retain
aggregate control/create charges after timeout/disconnect until blocking work
finishes reconciliation; reply-byte capacity also survives worker completion
through publication, without a release/re-reserve race. A fixed 512-byte refusal
reservation per connection preserves correlated `Busy` replies when operation,
create or normal reply capacity is saturated after decoding a request.
Protected file/vault policy checks run in the client-bounded blocking worker,
not the async executor. Policy contention before execution returns `Busy`;
after execution it returns `OutcomeUncertain`, because an effect may already
have committed. Denied/stale host gates retire the connection.
The server's explicit idle deadline is 300 seconds. A first byte starts a
15-second frame-read deadline; a decoded request starts a fresh 15-second
execution/publication deadline. Idle time does not consume startup time.
Disconnect drops the owner's guard and cancels late
admission. Pipelining is refused rather than queued. The backend must use fresh
protected grants/revisions under its reservation, not two copies of a fence.

Owned duplex fixtures exercise real cryptographic owner proof, private/foreign
inventory filtering, unknown/private lookup denial, pending revision/generation
changes, protected revocation, capacity release and paired transport failures.
They do **not** establish authenticated endpoint readiness.
The low-level client stream constructor supplies framing only, not a credential.

#### Real native-control and protected-policy composition

With `relay,host-routing`, `host_control::native::NativeControl<A>` calls the
actual `festerm_sessiond::host_control::SessionControl`: nonattaching protected
inventory/lookup, durable ensure/create/retry and exact-generation end. Its
`ProtectedPolicySource::current_policy() -> Guard` obtains fresh protected
consent. `PolicyGuard::verifier()` is used inside each backend reservation;
returning that owned guard keeps consent stable through durable effects, while
the backend drops it before startup waits and reacquires it before publication.
Creation authorization projects only the actual protected
`AdmissionState::issuance_epoch` into the current enrolled verifier inside the
backend reservation; it never reconstructs enrolled keys or advances permission
epochs. Capabilities are captured in that same reservation, not inferred from a
request header or a default namespace.
Virgin logical IDs get a provisional grant only inside the authoritative
creation reservation, under current authenticated execution permission. Missing
lookup grants are denied, not returned as public absence.

Each connection retains at most one 15-second inventory snapshot. Continuations
refresh actual protected metadata and refuse changed logical revisions or
generations or uncertainty targets before paging. Healthy sessions and
authorized Unknown targets remain distinct; inventory never acquires frontend
leases or turns a partial result into authoritative absence.
`StopRequested` returns `OutcomeUncertain`, not fabricated `Ended`; a caller can
reconcile the actual later absence through Lookup.

The headless binary's **default-enabled** `owner-routing` feature
adapts the real `Store::owner_enrollment().current_policy()`/`CurrentOwnerPolicy`
to these traits (`EnrollmentPolicy`/`EnrollmentGuard`) and selects the explicit
controller/CLI setup, owner approval and run. The adapter itself is thin
delegation, not a vault write, authentication bypass or Ready state. Configure
remains disabled; the compatibility no-default build refuses setup/run.
Production native vault/channel/service acceptance is not inferred from compilation.

Five explicitly invoked Unix owned-daemon duplex fixtures prove actual
ensure/create replies and lost-reply retry without duplicate native generations,
nonattaching inventory, denied virgin creation without false absence, exact
generation end, and independent control while a committed reply is withheld.
They also prove standalone inventory-only enforcement and current-policy
contention after an actual native commit without losing the connection or
duplicating the shell. Native effects use a **cfg(test)-only** backend capability
override, not a bypass in production framing or authorization.
The lost-reply case deliberately forces correlated Busy on an original-issued
retry, then explicitly retries that same opaque operation with an eight-second
fixture bound and still requires exactly one native generation. This does not
add automatic client retries or substitute a new issuance namespace.
CI builds the repository helper/fixture child and runs these fixtures explicitly
on Linux/macOS; they use a newly created project-local private root and verify
owned daemons stop before removing it. They do not use installed/user sessions.

**Composition boundary:** standalone `NativeControl::new` advertises/enforces
inventory only. `HostRuntime::new` additionally supplies the real adopted terminal
route, so its private control construction advertises current protected lifecycle
capabilities plus the issuer captured inside the native reservation. An issued
operation remains bound to its original account/endpoint/host/namespace on retries;
no client-provided epoch can advance current authority. Bare IDs cannot create.
Attach/Detach on control still return Unsupported; only their exact authenticated
terminal stream may acquire or release a frontend lease. ExplicitEnd returns
OutcomeUncertain until Lookup proves actual absence. None of these operations
installs/enables a listener. The legacy exact-generation bridge remains unchanged.

#### Unexposed paired terminal transport

`festerm-tunnel-bridge::host_terminal` adds a separate bounded terminal stream,
not an unbounded multiplexer. Binary tags 60/61 carry the same validated HOST
request/reply envelopes; they do not overlap file or observation tags. A
Capabilities/Attach exchange names an exact generation and attachment. The
server sends the existing recovery snapshot, waits for frontend `ADOPTED`, then
observes a protocol-2-or-newer native resize acknowledgement before publishing
the correlated `Attached`. Temporary sessions additionally require the actual
reserved attachment ticket/lease outcome. Pending recovery is never success.

Initial snapshots use the existing 8 MiB codec ceiling and a separate single
transaction slot; terminal chunks remain 64 KiB and live queued bytes remain
512 KiB/client and 2 MiB aggregate. SyncScrollback remains capped at 512 KiB.
The client rejects larger live history changes before queuing a frame, so a
caller can handle that refusal without losing the existing attachment. The
separate snapshot and declared-history limits do not enlarge this live limit.
Remote terminal grids remain bounded to 256 columns by 128 rows. Desktop and
mobile tunnel views constrain their resize requests to that grid before
dispatch; ordinary local and SSH views retain their normal viewport sizing.
Both asynchronous and queued HOST clients refuse larger SDK resize requests
locally, leaving the adopted stream usable for a later supported request.
The transaction slot follows actual native reader work through recovered-model,
frame and pending-adoption ownership, including cancellation and late completion;
all copies release before Live. The negotiated native payload/decode limit and
stored history charge are checked before restoration, while the HOST declared
history policy remains bounded to its 64 MiB default. Legacy paths are unchanged.
Pre-snapshot native recovery/codec failures return Incompatible, capacity returns
Busy, and errors after a partial SNAPSHOT close without an appended reply.
The slot bounds concurrent representations, not total RSS: terminal models, native
wire, JSON capacity and semantic-validation copies can overlap (ADR 0084 §10).
Non-snapshot/live frames retain
aggregate/per-client byte permits through queued delivery. Partial frames and
writes have 15-second deadlines; an idle live terminal is not a partial frame.
The portable `TerminalHandle` uses eight command/four event slots, immutable
account/endpoint/host/generation bindings, and no reconnect or input replay.
Detach returns an operation ID only; its validated reply establishes success.

The opt-in native adapter admits a bounded blocking actor before allocating its
one-slot work queue. Every action obtains fresh protected authorization under
the actual backend guard. Notification-driven output uses bounded FIFO turns
released before network I/O; independent authorization supervision can retire
a slow output connection. Intentional persistent detach closes only its
frontend. Temporary detach stops only the exact current lease; unexpected loss
reconciles pending adoption before applying the existing bounded grace.
All pending/committed actions, cancellation and maintenance consume the original
opaque backend `AttachmentAuthority`, including persistent attachments. An
intentional detach retains its exact opaque `DetachmentReceipt`; the writer
freshly reauthorizes that receipt immediately before replying, even after a
temporary stop. That receipt never authorizes terminal input or renewal.
Stale takeover cleanup cannot renew or stop the replacement.

The native server/scheduler are consumed by `HostRuntime` only after proof on
the exact pinned channel. The portable client is framing, not authority.
The bridge/library features are opt-in; the default headless build composes them
through explicit authenticated run. This is not native endpoint readiness.
Independent exact-head consumer review, cross-platform native qualification and
fair control-under-load evidence remain gates. No automatic listener,
fallback, file/observation/MCP
grant, setup authority or remote sharing/enrollment operation is added.

At the prior `1a66a935` milestone, all nine explicitly invoked owned native
routing fixtures passed, including
old-writer progress while a takeover snapshot is pending, exact two-session
bytes, temporary cancellation/detach and independent control during slow-output
revocation. Unix CI selects both control and terminal fixture modules. This is
local bounded fixture evidence, not production endpoint or native-service
acceptance.
That historical checkpoint did not qualify the later combined source. Current
fixed-head owned-runtime qualification and independent review are recorded in
[milestone progress](milestone-progress.md); native acceptance remains separate.

**Historical stage-3 boundary:** at that checkpoint these consumers were not yet
wired to the inner-SSH binding/enrolled-owner stream. Current explicit headless
run consumes that binding and the protected policy source; first-connect,
native-service/vault and independent combined-review gates remain open.
A host-key pin alone cannot supply the required same-channel non-forwardable
owner proof. Integration must consume that actual binding; no asserted principal, bearer,
arbitrary trusted boolean or random substitute is acceptable. Separate terminal attachment routing and
fair terminal/control scheduling remain integration gates. No default listener,
HOST advertisement, terminal/file/observation/MCP grant expansion, or legacy
reinterpretation is added by this core.

`crates/festerm-host-protocol/tests/contracts.rs` exercises the canonical ensure
fixture, malformed/version/legacy refusal, real operation/absence roundtrips,
recipes/lifetimes, privacy/pagination fences, concurrent aggregate budgets and
epoch/generation/operation changes. Bridge `owner_auth::tests` covers a pinned
signature fixture, foreign-key/tampered/cross-connection proof, deadlines,
revocation/rollback, exact shared-generation grants, request-intent fencing, default deny and
creation-disabled resume. Fixture seed `[7; 32]` is synthetic test-only material.
Review regressions exercise real current reauthorization across logical-state,
generation and revision changes, version-first refusal of actual legacy/future
shapes, strict zero-field variants and non-progressing pagination.
The three-platform CI quality matrix explicitly enables `owner-auth` in its
bridge relay test and Dev Tunnels clippy combinations, so these optional
security proofs compile, run and lint on Linux, macOS and Windows. A separate
strict `client,owner-auth` lib clippy step disables default features to preserve
the portable client-only boundary. This is
portable regression coverage, not native enrollment/channel/service acceptance.

Ordinary private local sharing uses the distinct
[`private_session_sharing` boundary](adr/0084-host-based-dev-tunnels.md#7-desktop-host-setup-and-sharing)
into an already-Provisioned NativeVault/Desktop host. Binding descriptors
explicitly discriminate `private-session-v1` from legacy installation authority;
legacy wire descriptors omit the default discriminator unchanged. Version-2
generation capabilities advertise authenticated `ProbePrivate`; version-1
helpers are explicitly unsupported for this source kind, without affecting
legacy use. The separate `native-private-source-v1` MAC binds the whole exact
operation/host/account/principal/namespace/epoch/generation descriptor.
Connected-local root metadata alone never authorizes sharing. Existing protected
records provide private preparation, separate explicit activation and exact
irreversible reduction; journal lookup is observation, never admission/readiness.
No owner-key, creation grant, new endpoint, legacy receipt fabrication or frontend
attachment is introduced.

Ordinary `connect_or_start` resolves its runtime root once and deliberately pins
`FESTERM_SESSIOND_RUNTIME_ROOT` in the helper's inherited environment, matching
the existing detached launch path. Its normal shell children consequently see
that same namespace, not a second/default-resolved root. No process-global
environment is mutated and the path is metadata, not sharing authority.

Private source fencing is a point-in-time capability/MAC and live held-lifetime
observation. Retained directory/lifetime handles do not hold a shared installer
lock or freeze the process/capability after that observation. Fresh operation
and frame admission must recheck it. Legacy installation sources instead hold
their shared installer/consent locks against cooperating writers; these distinct
exclusion guarantees must not be conflated.

The separate local [owned-migration boundary](owned-installation-migration.md#authenticated-binding-and-retained-root-boundary)
authenticates explicitly selected capability-enabled current daemons over their
original native endpoint, without entering frontend admission. Its `FSB1`
nonce/MAC exchange is local binding control, not a HOST client request or proof
of owner role. Anchored owner approval is separate from original source metadata;
bind/switch consume fresh protected owner/account/key/principal/claim/namespace/
epoch guards and actual native generation proof. Imported persistent records
route existing inventory, strict attachment and frame authorization to their
exact retained root; ensure/recreate/end/retirement are denied. Source revocation
seals remote access without stopping the ordinary shell or replacing its local
frontend. Release retains an exact one-way receipt before claims rollback.
The disabled lifecycle remains master-gated until normal separately consented
setup; older helpers without startup capability defer. Neither source grants nor
imported metadata mint owner/create authority. Codec refusal and controlled
current-source binding are not installed migration acceptance.
Migration must preserve protected state/account binding and offer manual
deferral. Stopping a live legacy session requires a **separate, default-No**
confirmation for that exact generation; setup/sharing consent never authorizes
restart. The existing codec fixture also refuses a purported remote migration/
restart request carrying setup/sharing assertions. It does not implement or
qualify the future local confirmation flow. Owned migration adds no stop
operation; its CLI rejects stop/restart/takeover flags.

Independent security review must evaluate enrollment/storage/revocation, domain
separation and replay resistance, pinned-channel non-forwarding, denial privacy,
and atomic admission integration before exposure. Durable session reservations,
leases, routing, native vault/service startup, Linux/Windows/macOS lifecycle,
signed packaging, migration and physical mobile reconnect remain subsequent
gates. No live-service, installed-service or native-device evidence was collected.
