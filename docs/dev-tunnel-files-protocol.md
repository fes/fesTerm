# Dev Tunnel host filesystem protocol

This is the host/client integration contract for ADR 0067. Host implementation
lives in `festerm-tunnel-bridge`. Its portable `client` feature also exposes the
sequential `file_client::Client` engine. Desktop composition uses ordinary
`open_files_reviewed` (browsing/review) plus pinned `open_files` (transfers)
and the existing SFTP file-manager presentation and queue for browse,
upload/download, mkdir and bounded read-only previews. Reviewed deletion uses the separate Open3 extension below; rooted v1 write
consent never authorizes deletion. Rename, links and chmod remain unavailable.
The [pinned Desktop graphical components](../validation/dev-tunnels/files-native-0.17.24.json)
and [provider boundary components](../validation/dev-tunnels/files-provider-native-components.json)
record scoped results across the three host platforms. Mobile integration and
broader combined-release Desktop qualification remain open. Portable
Rust DTOs/constants are in `file_protocol.rs`. Do not send these operations as
terminal input, invoke a remote shell, or fall back to SFTP/local files.

## Legacy rooted authorization and existing installations

Everything is default off. On either a new installation or an existing host:

- `--file-root ABSOLUTE_DIRECTORY` enables enumeration and downloads.
- Add `--allow-file-write` to enable uploads and mkdir.
- Rerun with `--file-root` without the write switch to change to read-only.
- `--disable-files` revokes all rooted filesystem access.
- Omit these flags to preserve the installed policy. `--allow-file-write`
  requires `--file-root`; disable cannot be combined with either.
- A different helper release still needs `--upgrade`. Policy changes stop only
  the exact owned hosting workers, then restart with the new grant; tunnel,
  host key, account and daemon generation remain unchanged. In-flight filesystem
  streams close rather than retaining their old grant. Revocation does not
  require a live daemon or available cloud account.

PowerShell installer equivalents: `-FileRoot`, `-AllowFileWrite`, `-DisableFiles`,
and `-Upgrade`. The POSIX installer forwards the long flags above.
Do not invoke these options against a live installation without its owner's
approval. These flags require a release containing this implementation.

Roots must exist and be absolute local directories. Ancestors and traversed
directories must satisfy the repository's trusted-owner/non-foreign-writable
policy; permissions are never repaired. The configured absolute root is private
installation metadata, not public destination JSON.

The legacy `--allow-file-read` remains separate and cannot be combined with a
rooted grant. Rooted mode keeps legacy `file_read: false`: old clients must not
gain unrestricted snapshot reads as a side effect of enabling a root.

## Transport and negotiation

Use the existing host-key-verified relay endpoint and configured virtual port.
Open a **separate forwarded stream**, independent of terminal attachment. File
streams never acquire, displace or reclaim the daemon's terminal attachment.
The host still pins the connection to its advertised exact target identity.

Frames retain the bridge framing: one kind byte, four-byte **big-endian** payload
length, then exactly that many bytes.

| Kind | Direction | Payload |
| --- | --- | --- |
| `13 DISCOVER` | client → host | Two-byte big-endian `2` |
| `14 DESCRIPTION` | host → client | Filesystem discovery JSON below |
| `30 OPEN` | client → host | Filesystem open JSON |
| `31 REQUEST` | client → host | Request JSON, at most 65536 bytes |
| `32 RESPONSE` | host → client | Response JSON, at most 65536 bytes |
| `33 DATA` | either | Four-byte big-endian request ID, followed by at most 65536 data bytes |

Discovery remains a one-request stream which the host then closes. Version 2
discovery replies:

```json
{"version":2,"target":{"name":"example","pid":123,"generation":"1793737311317"},"filesystem":{"version":1,"write":true,"chunk_limit":65536,"page_limit":64,"handle_limit":8}}
```

`filesystem: null` means disabled. An older host may refuse discovery version 2:
report unsupported; ordinary terminal use can continue via unchanged version 1
discovery. Never infer filesystem permission from terminal authentication or the
legacy snapshot-read flag. Existing version 1 discovery JSON, HELLO,
CAPABILITIES and terminal frames are unchanged.

On a new file stream, send kind 30:

```json
{"version":1,"target":{"name":"example","pid":123,"generation":"1793737311317"}}
```

The exact advertised target must match. Success is kind 32 with ID 0:

```json
{"id":0,"result":{"type":"ready","capabilities":{"version":1,"write":true,"chunk_limit":65536,"page_limit":64,"handle_limit":8}}}
```

A refused/unsupported opening closes the stream. Subsequent requests use
nonzero, strictly increasing **u32** IDs. Process one request at a time; no
pipelining, reconnect replay, handle reuse across streams, or transfer resumption.
All JSON field names/types and enum spellings are defined by the portable DTOs.
Unknown fields/operations and malformed framing refuse. Each frame/read/job has
a 30-second deadline. A request's native-job deadline is captured before queuing
its work. Only a transient `WouldBlock` from a fresh protected-policy read may
wait within that same budget, with cancellation checked before another read.
Request, disclosure and publication share the budget; changed grants or other
errors refuse immediately. The filesystem operation and wire request are never
replayed, and no approval is cached across a wait. `ping` can keep an otherwise idle stream alive.
Desktop Files clients ping both independently opened browsing and transfer
streams every 20 seconds while idle. A transfer Ping completes before the queue
admits another command; a failed Ping retires only that Files tab and drains its
queued work. It never reconnects or replays an operation.

## HOST Files opening amendment (reviewed contract)

This architecture-reviewed server extension has separate source and native
acceptance gates. It does not describe qualified deployed HOST support.
The preceding discovery/opening and installer switches remain the legacy
session-bound contract; they are not HOST settings or a HOST fallback.

HOST uses existing ordinary-v1 authentication on its verified provider route.
Add only role `files`, signed byte `2`, to `StreamRole`; existing `control`/`terminal`
and bytes `0`/`1`, proof domain, challenge fields and accepted/denied envelopes
stay unchanged. Ordinary dispatch uses the signed role, with no extra role byte.
Advanced enrolled-owner byte `2` refuses. The protected HOST settings must be
ProviderOwner with an explicitly configured filesystem grant to open file
operations. An authenticated ordinary Files probe may learn that files are off.
Unknown-role rejection/closure on an older host never means files are enabled
or absent, and never authorizes a different transport. No fields are added to
strict existing HOST terminal/control capability responses.

After ordinary Accepted, switch to the existing rooted framing (one kind byte,
four-byte big-endian length). The host sends new kind **34 HOST_FILES_DESCRIPTION**
frame (at most 4096 bytes), strict JSON:

```json
{"version":2,"scope":{"host":"11111111-1111-4111-8111-111111111111","installation":"22222222-2222-4222-8222-222222222222","epoch":"29"},"filesystem":{"version":1,"write":false,"chunk_limit":65536,"page_limit":64,"handle_limit":8}}
```

`host`/`installation` use the existing validated HOST ID representations. `epoch`
is a canonical nonzero decimal u64 string taken from current lifecycle
`Snapshot.epoch`, not `OrdinaryHostInfo.policy_epoch` (enrollment revision) and
not `SessionPolicy.host_epoch`'s request namespace. The scope must match the
actual authenticated host route and installation. Keep account, absolute root,
credentials and daemon/session identifiers out of this message. `filesystem:null`
confirms off for this scope and the host closes after the greeting; a connection
failure or missing/malformed greeting does not confirm off.

With non-null capabilities, the client sends kind **30 OPEN**, strict JSON at
most 4096 bytes, on that same stream:

```json
{"version":2,"scope":{"host":"11111111-1111-4111-8111-111111111111","installation":"22222222-2222-4222-8222-222222222222","epoch":"29"}}
```

All three scope fields must exactly match both greeting and current protected
serving scope, and ordinary authorization must still hold. Version 1 or a legacy
`target` field refuses; no PID/session lookup is permitted. A stale/denied opening
may receive existing kind 32 `{"id":0,"error":"denied"}` and then closure;
malformed/unsupported openings close. On success, send the **unchanged** rooted
v1 kind-32 ready response (ID 0), whose capabilities must match the greeting.
Subsequent kinds 31/32/33, operation schemas, increasing request IDs, handles,
chunk/page limits, errors and timeouts remain exactly rooted v1. HOST opening
version 2 is not a change to legacy discovery version 2 or rooted operation
version 1. Kind 34 is legal only after authenticated Files-role dispatch; neither
legacy discovery nor Control/Terminal streams receive it.

The HOST server factors the existing rooted operation loop behind this opening
rather than manufacturing a legacy `Target`. Its single shared rooted service
uses one existing two-stream pool across all clients of that exact protected
scope and retains native-job permits until work actually ends. Prepared roots
cannot be rebound to a newer lifecycle scope even when the root path is equal. Client opening is a distinct entry to the
same bounded operation engine, preserving legacy `Client::open` behavior.
Handles never cross stream/scope boundaries. There is no automatic reconnect,
resume, finish replay or scope refresh within an existing stream.

For an authenticated HOST opening only, an exhausted shared two-stream pool
returns the existing kind-32 response `{"id":0,"error":"busy"}` after a fresh
Disclosure admission. The admission keeps its existing aggregate HOST charge
until native work actually ends, including after async timeout or cancellation;
admission and response share the existing deadline. Revoked or failed disclosure
must not emit Busy or free another stream's slot. Legacy rooted opening remains
unchanged. Busy is a refusal, not authority to retry or replay work.

Client opening transport failures distinguish receiving host details from
awaiting host confirmation. These fixed diagnostic phases retain the I/O error
kind; they do not classify cancellation, deadlines, protocol or remote refusals
as transport failure. A write failure while sending OPEN keeps its original
transport classification. No path, URL, account or response body is added.

Protected HOST consent is `Settings.filesystem`, off by default and omitted when
off; enabled is the existing strict `{root,write}` policy in protected storage.
Root/write/off changes follow confirmed Disable, Disabled-only configuration
and newly reviewed Enable. Ordinary Disable alone preserves configured settings.
Existing Desktop/headless surfaces without file-consent review refuse an existing
nonempty policy rather than silently erasing or re-enabling it; typed protected
configuration is only the server primitive, not completed user-facing setup.
The Files stream rechecks current protected scope/policy for each native request
and reply/data disclosure, plus a final admission before upload publication.
Unknown/busy/revoked scope closes/refuses, never reuses a cached grant. See
[ADR 0067's cutover rule](adr/0067-rooted-dev-tunnel-host-filesystem.md#revocation-and-publication-cutover):
work/disclosure already admitted before cutover can finish afterward. Leases are
not held over native or network I/O, Disable cannot undo an OS operation, and a
lost/suppressed finish response remains an unknown publication outcome. Existing
safe cleanup/restore may run after cutover; it cannot authorize another write.

Implementation acceptance requires the finite tests listed in ADR 0067, including
strict old-message compatibility, proof-role separation, no-daemon operation,
exact-scope refusal, bounded admission and publication/cutover interleavings.
Real signed HOST policy changes and desktop/iOS UI remain separate native gates.

## Reviewed DELETE extension

The [reviewed native deletion record](manual-validation.md#reviewed-desktop-files-deletion)
links accepted components and the remaining packaged checks. Ordinary Files role2 and the initial kind34
HOST description2/capabilities1 stay unchanged. Legacy rooted v1, HostOpen2 and
its Ready/operation bytes stay unchanged; Open2 refuses the new operations even
when protected delete consent exists. No new auth role/crypto domain is added.

After the base greeting, explicit kind30 HostOpen3 echoes the same exact scope.
Only this mode receives distinct kind32/ID0 ReadyV3:

```json
{"id":0,"result":{"type":"ready_v3","capabilities":{"version":3,"write":true,"operations":[],"chunk_limit":65536,"page_limit":64,"handle_limit":8}}}
```

ReadyV3 uses a bounded explicit optional-operation list (for example
`operations:["delete"]`), not a new policy
language: at most 16 names, each 1–32 UTF-8 bytes without control characters.
Unknown optional names are ignored and grant nothing; duplicate known names
refuse. Only implemented, explicitly consented operations are advertised.
Common write/limit fields must match the greeting and existing bounds. Open2
accepts only old Ready; Open3 only ReadyV3. Wrong-mode replies refuse before any
operation. Delete requires protected delete=true and write=true; upgrading grants
nothing. New clients may require Open3; old helpers refuse it before mutation.
No automatic downgrade/reconnect/fallback/replay. An unframed close/timeout is
unavailable negotiation, not proof of old-helper/off/absence.

Proposed strict operations, retaining existing frame/ID/path/JSON limits:

```json
{"id":1,"operation":{"op":"review_entry","path":"/notes.txt","purpose":"delete"}}
{"id":2,"operation":{"op":"delete","review":1}}
```

Review returns `entry_review`, a handle and actual File/Directory metadata,
retaining native identity/rooted parent/type/change stamp. Each purpose-bound
review occupies one existing handle slot; Close releases it, Delete consumes
its valid token once. Foreign/stale/wrong-purpose tokens cannot consume another
review. Only regular files and empty directories qualify; links/reparse refuse
without following them. Native removal rechecks emptiness and returns
`not_empty` for new children. Observed success returns `deleted`.

Fresh request/disclosure/publication admission surrounds exact capture,
verification and removal. Pre-removal refusal restores without replacing a
concurrent entry; failed restore retains the capture and uses existing
`recovery_required`/validated bounded virtual path. Never unlink a foreign
replacement at observable boundaries. Unix relies on the trusted reserved-capture
namespace, not identity-atomic unlink against arbitrary same-user OS writers.
Missing/dropped/suppressed results are terminal unknown, no replay
or inferred success/rollback; existing native-job charges outlive async timeout.

Protected delete defaults false/omit-false and requires write, full Disabled-only
foreground consent and fresh Enable epoch. Existing static `capabilities` stays
byte-identical; separate `capabilities files-delete` returns strict schema1 plus
`host_files_delete_v3` boolean before setup/update effects, with existing bounded
authenticated read-only probing. This proves compiled support, not permission.

Desktop prepares no more than eight direct children, all-or-no-dialog, with
worker-owned handles; Busy preserves transfers and Cancel closes all reviews.
Confirm runs sequentially, stops at first non-success and reports confirmed,
unknown and untouched entries separately. See [ADR 0067](adr/0067-rooted-dev-tunnel-host-filesystem.md)
for native primitive gaps and required evidence. Rename/chmod, links, recursive
or oversized-batch delete, Mobile and full CLI parity remain queued.

## Portable client engine

`file_client::Client` consumes an already host-key-verified **separate legacy
bridge stream** and an exact target. Discovery consumes its own stream and
checks that same target; disabled grants return no filesystem capabilities.
The engine does not acquire credentials, connect to a relay, authenticate an
ordinary HOST role, attach a terminal, launch a tab or authorize a local path.
It adds no file operation or grant. `Client::open_host` is the separate opening
for an already ordinary-Files-authenticated HOST stream, validating the host and
installation plus the server's lifecycle scope before echoing it. Account/relay
client composition and top-level desktop/iOS entry points remain separate.

The client exposes bounded directory pages, stat/read handles, streamed
uploads/downloads, mkdir, ping and explicit close. Handles are bound to their
connection and issuance; a foreign or retired handle cannot name a new object.
At most the advertised eight handles and one upload are tracked. Frames,
canonical offsets, response IDs, chunks, metadata and names are checked before
use; unexpected frame kinds/oversized headers refuse before payload allocation.
No directory or file is buffered in full. Empty nonfinal directory pages with
skips must be continued. EOF does not release a handle.

Local source/sink ownership belongs to the caller, including safe staging and
publication. Upload sources must contain exactly the declared size followed by
EOF; failures abort the stream. Cancellation, deadline, malformed input and a
dropped in-flight operation close the affected stream; dropped high-level
transfers also abort while waiting on local source/sink I/O. `cancel()` closes
an idle client immediately. A supplied cancellation token interrupts active
work and is checked before another operation. There is no reconnect or replay.
An unacknowledged/malformed finish returns `UncertainFinish`; a dropped finish
future is also an unknown publication outcome, and that client cannot be reused.
A reported virtual recovery path is for deliberate host-local operator recovery,
never an automatic client delete/rename/retry instruction. Capability metadata
alone does not establish a still-live grant.

The duplex regressions exercise this engine against the existing legacy server;
scripted peers cover malformed replies, empty pages and lost finish responses.
They do not qualify ordinary HOST authentication, relay service, signed native
filesystem behavior, packaged UI or crash recovery.

## Paths, handles and operations

Paths are UTF-8 **virtual absolute** POSIX-style paths: `/` is the configured
root, `/notes/a.md` is below it even on Windows. Do not send drive letters,
host-absolute paths or a source cwd. Reject `.`/`..`, repeated/trailing separators,
backslashes, controls, Windows ambiguous/reserved names, components over 255
UTF-8 bytes and total paths over 4096 bytes. `.festerm-transfer-*` names are
reserved. The strict operations do not follow symlinks/reparse points. Unsupported entries are
marked `unsupported`; unrepresentable/reserved names are counted as skipped.
Directory iteration is native order, not a sorted or immutable snapshot.

Requests have this shape:

```json
{"id":1,"operation":{"op":"open_directory","path":"/"}}
```

Success: `{"id":1,"result":{...}}`. Failure:
`{"id":1,"error":"conflict"}`. Exactly one of result/error is present. Fixed error
codes: `invalid`, `denied`, `not_found`, `exists`, `conflict`, `busy`, `io`,
`recovery_required`. No raw OS error text or host absolute paths are returned.

| Operation fields | Success result (`type` plus fields) |
| --- | --- |
| `stat`, `path` | `stat`, `metadata` |
| `open_directory`, `path` | `directory`, `handle` |
| `read_directory`, `handle`, `limit` (1–64) | `entries`, `entries:[{name,kind}]`, `done`, `skipped` |
| `open_read`, `path` | `file`, `handle`, `metadata` |
| `read`, `handle`, `offset`, `length` (1–65536) | `read`, `offset`, `length`, `eof`; immediately followed by one DATA frame, including an empty DATA payload after its ID at EOF |
| `begin_upload`, `path`, `size`, `expected` (null or open-read handle) | `upload`, `handle` |
| `write`, `handle`, `offset`, `length` (1–65536); immediately followed by one matching DATA frame | `written`, `offset` (next upload offset) |
| `finish_upload`, `handle` | `finished`, `size` |
| `close`, `handle` | `closed` |
| `mkdir`, `path` | `created` |
| `ping` | `pong` |

Metadata is `{kind:"file"|"directory",size:"decimal",modified_ms:null|"decimal"}`.
Directory sizes are zero; modification times are milliseconds since UTC epoch.
Offsets and sizes are **canonical unsigned decimal strings** (u64, no leading
zeroes except `"0"`), avoiding JSON floating-point precision loss. IDs/handles
and chunk lengths are JSON integer u32s. DATA's request ID must match its
request/response; chunk length must match the JSON declaration.

At most eight handles and one upload exist per stream; at most two filesystem
streams are admitted per host. Blocking jobs retain their admission permit even
after a timeout, preventing accumulation of abandoned blocking I/O. `close` is
required after finishing an enumeration/download; it aborts an upload. EOF does
not implicitly close a read or directory handle. Enumeration may return an
empty page with `done:false` and skipped entries: continue until `done:true`.
No entire directory/file is buffered; recursive transfers are client-driven
enumeration plus mkdir and individual file transfers.

## Optional bounded download ranges

A reviewed HOST stream can advertise `read_range` in the existing operation
list. Opening versions, the base chunk limit and the legacy `read` operation
have the same encodings. An opted-in dedicated download client uses legacy
`read` when the capability is absent.

`read_range` takes the same connection-local read handle, canonical offset and
nonzero length as `read`. Length is the limit for each individual chunk. One
request yields up to eight consecutive `read` response and DATA pairs under its
original request ID. The client validates each offset, length and EOF against
the size captured by the open handle. EOF or an error ends the range. The
client sends another request only after consuming the range and still closes
the handle after EOF.

The server admits one chunk at a time and rechecks current policy, the rooted
open-file proof and the file stamp before disclosure. The client checks current
authority before receiving and before giving each chunk to its sink. One
30-second deadline covers the whole range on each peer. Each application read
or write step processes one chunk and the underlying transport keeps its
configured flow-control bounds. Cancellation, timeout or failure inside the
range retires the dedicated stream. The client issues Close only at a complete
wire boundary and selects the legacy path before opening the file. The
local publisher still owns staging, cleanup and final publication.

## Optional held download prefix digest

A reviewed HOST can advertise `read_prefix_digest` in its existing operation
list. The request takes a connection-local read handle and a canonical offset
no greater than the open file size. The reply echoes the offset and includes
the open file metadata and exactly 32 SHA-256 digest bytes as a JSON array.
It hashes the bytes from zero up to the offset and sends no DATA frame.

The operation uses the existing protected request and disclosure checks,
validates the rooted open file and its change stamp before and after hashing,
and checks cancellation and the operation's 30-second deadline between
fixed-size reads. It uses one bounded native buffer and retains the stream's
charge while native work drains. Older clients ignore the optional name. When
the name is absent, a client can verify a prefix with ordinary bounded
`read` requests on the same open handle. It must honor a refusal from a
HOST that advertises the operation.

The digest verifies prefix contents on the current held handle. It is neither
a stable file identity across connections nor evidence of unchanged suffix
bytes during an interruption. After verification, the caller can read from
the offset on that same handle and apply the ordinary per-read checks. Local
staging and publication remain the caller's responsibility.

## Uploads, replacement and cancellation

Create is the default (`expected:null`): an existing destination refuses, both
at begin and at atomic publication. Upload offsets must be sequential starting
at zero, without sparse gaps or retries. `finish_upload` requires the exact
declared size and syncs staging contents before publication. Empty files need
begin plus finish, without a write frame.

To explicitly replace, first `open_read` the same path and retain that handle;
show its metadata in the client's overwrite confirmation. Pass its handle as
`expected`. The host verifies file identity and change stamps at begin/finish.
A changed version refuses rather than overwriting silently. Handles are
connection-local version tokens, not persistent hashes or reusable permissions.
Downloads also refuse a changed open file instead of mixing file generations.

Replacement captures the original without overwriting another name, then
publishes the new file atomically without replacing a concurrently created
destination. A conflict restores the captured original without overwrite.
If restoration/cleanup cannot be proven safe, preserve evidence and return
`recovery_required` with `recovery_path` in the same virtual namespace. This
reserved name is for deliberate **host-local operator recovery**, not a client
delete/rename API. Never blindly retry a finish after an uncertain connection
loss; rediscover/stat and obtain fresh explicit consent.

When local source/sink I/O returns an error between complete wire exchanges,
the client may close that exact transfer handle once within the original local
I/O deadline. A confirmed Close consumes the handle and attempts server staging
cleanup while keeping the framed stream usable; it does not guarantee unlink
success on every OS failure. A missing or failed Close retains both the original
I/O error and cleanup error and closes the stream. Dropped futures, cancelled
authority, deadlines and unknown wire outcomes still close it immediately; no
transfer, Close or Finish is replayed. A local flush failure after an already
acknowledged read-handle Close does not issue a second Close. A late Close
acknowledgement never preserves the stream, and the current-account fence still
runs when local flushing returns an error.

Disconnect, close or cancellation cleans incomplete staging files when the
process can run cleanup. A force-kill/power loss can leave private staging or
recovery files; this is not durable crash-resumable transfer. New uploaded files
and directories are current-user-only; source ACLs, executable bits, timestamps,
links and extended metadata are not copied. Large transfers are streamed and
consume the OS account's disk quota; there is no RAM-sized whole-file limit.

This is not isolation from hostile code already running as the same OS user,
administrator/root, or external filesystem changes by those principals.
Symlink/reparse traversal and foreign-writable directory parents refuse.
Legacy rooted-v1/Open2 grants introduce no delete, general rename, chmod or
execution. Separately consented Open3 reviewed deletion is specified above;
general rename/chmod remain unavailable. Remote content is never persisted in
ordinary fesTerm configuration/workspaces.

## Opt-in deployed boundary qualification

The ignored `controlled_github_files_server_boundaries` test in the existing
`dev_tunnel_workflow_lab` SDK uses the normal provider/native-vault Files
connector, independently of shell/Create/Ensure tests. Its private, nonsecret
fixture selects the exact account, configuration, locator, `HostScope`, runtime
root and a new `festerm-boundary-` leaf (32–64 lowercase ASCII letters, digits
or hyphens), with explicit probe consent and existing-ready-key admission.
Before execution, the operator must verify the existing ready key record and
vault-reference metadata for that account/host; missing or mismatched state
blocks the run. This is not an existing-key-only connector or new credential
authority. Never export credentials or sign in/reset a key to force a pass.
The fixture's ready-key boolean records operator admission, not a source-side
record check: if that prerequisite is wrong, the unchanged normal connector can
create or complete key preparation. Such a run cannot satisfy this lab gate.

Under a separately reviewed read-only grant, place `canary.txt` containing
`fesTerm public boundary canary` plus one newline inside that new leaf. Create
a separate owned sibling of the configured root named by the same leaf, with
`outside.txt`, and an `escape` symlink (Unix) or junction (Windows) from the
inside leaf to that sibling. These are OS-placed fixtures, not uploaded files.
Record root/outside identities and hashes before and after; the test never
creates fixtures or cleans up unknown objects. No privilege/ACL change is part
of preparation.

Only the existing bridge `testing` feature exposes the fixed negative probes;
normal shipping builds have no probe API. It bypasses local path/write UX
rejection while retaining `exchange` account, cancellation, deadline and frame
checks. Traversal/drive/backslash/reserved-name probes require remote `Invalid`;
read-only mkdir/upload require remote `Denied`. Valid link paths use the normal
client and retain the remote `Denied`, `Invalid` or native `Io` classification.
Local rejection, EOF, `NotFound`, timeout or unexpected success is not boundary
acceptance. There is no arbitrary request/stream access, Finish, retry or shell
operation. A final Ping checks the still-owned channel.

Package smoke already retains the compiled Linux ARM64 SDK test artifact; no
new builder/signing is required. Execute its exact ignored test through the
existing bounded SDK runner, with `FESTERM_RUN_DEV_TUNNEL_FILES_BOUNDARY=1`,
`FESTERM_DEV_TUNNEL_FILES_BOUNDARY_RECORD` and matching
`FESTERM_SESSIOND_RUNTIME_ROOT`. Do not invoke the lab script's Cargo-building
`--run` path inside a capacity-limited VM. Source/local filesystem tests do not
qualify provider-authenticated boundaries on deployed Linux, Mac or Windows
HOSTs. The separately pinned [native component record](../validation/dev-tunnels/files-provider-native-components.json)
records those exact builds and outcomes; it is not a blanket current-cohort pass.
The read-only test covers link read/directory refusal only. The separate ignored
`controlled_github_files_write_server_boundaries` test reuses the same V1
fixture and normal connector, requiring a fresh write-enabled, Delete-off grant.
After the positive public canary read it calls normal `begin_upload` for the
valid `/<owned-leaf>/escape/denied-upload` path, with size zero and no replacement
handle. Only remote `Denied`, `Invalid` or `Io` qualifies refusal. An accepted
handle retires the channel and fails: no chunk, Close, Finish or retry is sent.

One additional fixed `testing`-only helper normal-stats only the owned
`canary.txt`, then sends the existing `ReviewEntry` with Delete purpose even
though Delete was not advertised. The server must return `Denied`; this is a
preparation refusal, never a Delete/confirmation request. Unexpected acceptance
retires the channel without further operations. The canary is read again and
Ping must succeed after the expected refusals. Local rejection, `NotFound`,
EOF, timeout and unexpected success never count as these boundaries.

Local real-service/framed tests cover the write-enabled link refusal,
reviewed-protocol Delete-off denial and existing account/cancellation/deadline
fences. Separately accepted provider runs are pinned in the native component
record above. Read-only upload denial does not qualify link-upload escape or
reviewed-Delete denial, and these tests make no Finish/publication claim.


## Opt-in established-stream owner revocation

The existing SDK has one separate ignored Linux-client test,
`files_revocation::controlled_github_files_live_policy_revocation`. It uses the
same native account/ready-key prerequisites and exact remote HOST/root fixture;
the remote server need not be Linux. It never edits policy, reconnects, creates
a shell or sends an upload, Finish or Delete. Native execution remains pending.
Keep the SDK's closed client configuration immutable and let the owner GUI edit
a separate clone: the existing native account guard compares the whole file.
Reuse that server's qualified WRITE runtime/ready-key route, not another host's.

Run the prebuilt SDK through the existing bounded process-group runner with
`FESTERM_RUN_DEV_TUNNEL_FILES_REVOCATION=1`,
`FESTERM_DEV_TUNNEL_FILES_REVOCATION_RECORD` and matching
`FESTERM_SESSIOND_RUNTIME_ROOT`. The strict record contains `files` (the existing
FilesBoundaryFixture), a fresh 32-character lowercase hexadecimal `nonce`, an
absolute `deadline_unix_ms` at most 600 seconds ahead, and `off_scope`. The latter
must preserve host/installation and use original epoch plus two for the normal
Disable then Files-OFF Enable cycle. No owner scope is guessed by the SDK.

The record's fresh private parent also holds four fixed control files. Ancestors
and entries use existing nofollow/private-file primitives; writes are exclusive.
All four must be absent before account access. The SDK writes `ready.json` only
after authenticating the original RW/Delete-enabled scope and reading the exact
31-byte public canary. It retains that connection and read handle. The operator
must already have the ordinary named Disable review visible, then write
`disable-submitted.json` immediately **before** explicitly confirming Disable.
After authoritative Disabled/pending-null/old-HOST absence and the separately
reviewed Files-OFF Enable settle, write `off-settled.json`. These two operator
markers are attestations to independently recorded native UI/state, not policy
commands or proof produced by the SDK itself.
Publish each operator marker atomically from a complete private temporary file
using the existing controller routine; never overwrite an earlier marker. Fully
validate the SDK's completed `ready.json` before confirming Disable.

Markers contain only `schema_version: 1`, the same `nonce`, `original_scope`,
`off_scope`, the exact `stage` (`disable_submitted` or `off_settled`) and
`unix_ms`. Reject stale/future timestamps, different nonce/scope, unknown fields
or absent confirmation. The disable marker requires successful read liveness
within five seconds. While awaiting transition the SDK reads only that canary
every two seconds, with at most 300 reads/9,300 public bytes and one original
absolute deadline. This avoids mistaking the server's 30-second request-idle
limit for revocation. Canary bytes are compared in memory, never logged.

The first failed read is retained as finite kind/time/count in
`first-failure.json`, including whether the disable marker preceded the request.
No subsequent Files request is made, even while waiting for the independently
observed OFF marker. Only closed/connection-retirement transport errors or an
actual remote Denied may qualify; timeout, malformed-protocol, local I/O,
cancellation/account change, an early failure or an unconfirmed barrier cannot
pass. Successful new reads begun after an observed
OFF barrier fail. Only the final `FESTERM_FILES_REVOCATION_PASS` marker completes
the SDK component. No message or metadata is a GUI restoration receipt.

The native campaign must restore the exact original RW/Delete grant through
normal reviewed Disable/Enable and drain the GUI/SDK within its original lease,
even if the SDK fails. Restore takes priority over another attempt. Preserve
original actor/catalog/binding/account/root and canary identities and hashes.
Disable necessarily stops HOST and its transport: this qualifies retirement
through the supported owner cycle, not isolated hot-policy enforcement, a
particular remote error cause or rollback of already admitted work. Lost-Finish,
opened-write-handle cutover and uncertain publication remain separate gates.

## Mobile read-only client

The existing `host-clients` mobile build can open Files from an authenticated
host inventory without creating or attaching a terminal. It reuses the mobile
Files panes with a separate ordinary Files channel and the same native account,
host/installation/principal, privacy and connection-budget checks. Files-off or
unsupported hosts refuse this operation without a terminal/SFTP fallback.

This initial client lists and inspects rooted entries, downloads regular files
up to 16 MiB into app Documents, and reuses the existing 4 MiB Markdown-preview
limit. A read-only grant disables Upload and refuses every remote mutation
locally; the write-enabled increment below handles a fresh write capability. New destinations are published
without replacement after retained-directory/file checks and a final account
check. Replaced parents/partials are not accepted as the original objects;
uncertain cleanup is reported. These are the existing negative identity fences,
not a guarantee against hostile same-user/root races.

Progress counts actual successful writes. Closing, cancellation, lock,
suspension or account retirement stops the owned connection. A queued download
cancelled before its Active claim sends no request and leaves later work on the
same stream; in-flight cancellation may retire that Files connection. Explicit Reconnect
uses only retained public target metadata to request fresh Files authority;
it never replays transfers. Retirement discards pending automatic preview
disclosure, including completed downloads, while preserving local files and
explicit local preview. Existing destinations pause in the shared conflict sheet
for Skip, Keep Both or explicit reviewed Replace. Keep Both publishes a fresh
name without overwriting; Replace validates the held reviewed local file and
publishes atomically without preliminary deletion. Changed targets refuse.
These local choices are available with a read-only host grant and grant no remote
write permission. The increment below adds write-gated upload and mkdir;
other remote mutations remain separate.
No wire format or host grant changes are introduced.
There is no crash-resume or durable partial-file recovery ledger in this slice. Device-native qualification
is still required; framed-service and UI tests are source evidence only.

### Mobile upload and folder creation

The opt-in client adapter composes bridge → SSH's existing neutral transfer
queue; it does not change the wire contract or host consent. A write-enabled
mobile view opens its transfer stream against the same authenticated host,
installation and lifecycle scope as browsing. No alternate service or terminal
fallback is admitted. Read-only views cannot enqueue uploads or remote mkdir.

The supplied Documents root is pinned before canonicalization; only Apple's
documented /var prefix is normalized. Root replacement or an existing leaf
alias refuses; the same retained identity fences source admission, local
listing/stat/mkdir and download staging. Ordinary Files preview reads use a
retained regular no-follow leaf and an actual bounded read. Each session creates
an exclusive private preview namespace; its copies remain in app Documents.
No existing cache is adopted or recursively removed on close, including when no
preview was requested. Existing SSH preview behavior remains unchanged. These
are negative identity fences, not atomic same-user race immunity.

Uploads admit only selected retained regular Documents files. The strict queue
constructor uses that admission for metadata and reads, with no raw pathname
fallback. The existing queue owns conflicts, actual transfer progress,
Skip/Keep Both/reviewed Replace, atomic publication and uncertainty. The sheet
projects only offered decisions. Each mobile upload is a single-item batch;
there is no cross-batch Remember option. Mobile
retains terminal events in its bounded presentation history; live snapshots are
not treated as a durable completion ledger. Local source cutover or account
retirement fences further reads. Returning a known refusal, an unobserved Finish
and incomplete cleanup keep their separate meanings and never cause replay.

New folder uses one validated name and an asynchronous result. Remote mkdir
requires current write authority; local mkdir uses exclusive private creation
relative to a trusted no-follow Documents parent. Closing the view does not
claim rollback of an already admitted folder operation. Rename, chmod/link and
durable mobile recovery remain unavailable; saved destinations and separately
reviewed Delete are described below. Native mobile write/conflict/lifecycle
qualification remains pending.


### Mobile saved destinations and reviewed deletion

The version-2 mobile profile document adds a distinct Dev Tunnels Files kind.
It stores public account ID, exact locator, pinned host/key fingerprint,
installation and principal only. A metadata-preserving version-1 migration
leaves existing entries intact; old version-1 loaders reject version 2 before
per-entry parsing or autosave. Save requires a known account. Account removal
retains the inert reference, without transferring authority to another account.
Open checks the provider-resolved host/key before native index preparation.
Installation/principal become known in the authenticated challenge and must
match before device proof signing. Policy epochs and streams are neither stored
nor restored. Browsing explicitly negotiates reviewed operations; a separate
plain transfer stream is pinned to the browsing scope. Legacy unpinned APIs
retain their behavior; there is no silent negotiation downgrade. Profile editing and
removal do not create, attach or end a shell.

Name edits compare the complete original destination, not only the profile
kind. Saved-origin Reconnect first requires the same existing record and exact
destination; a removed/replaced record is not adopted. Canceling Save as new
leaves that stale origin unchanged. The ordinary Files-only picker excludes
Advanced pairing, protected shell history and terminal import/actions. A fresh
open captures the UI-acknowledged privacy epoch once and registers that same
epoch; a concurrent native privacy callback cancels admission instead of minting
new authority from the updated global epoch.

Remote Delete uses the existing additional negotiated capability and the shared
FilesEndpoint on the browsing stream. A bounded review retains up to eight
exact file/empty-folder handles; only its ID, public entry names and freshly
reviewed kind/size reach the confirmation sheet. Both Local and Remote show
File with the reviewed size (or an explicit unavailable size), or Empty folder.
Cached listing kinds and sizes never substitute for this review. Incomplete
details cannot enable confirmation. Cancel or a stale selection/location/listing/authority
prevents commit. Browsing and downloads close any old review before accessing
the serialized client; keepalive may preserve a current review. Uploads remain
on their separately admitted same-scope stream. No host grant or protocol is
added, and write permission alone never implies Delete.

A deletion outcome preserves its confirmed prefix and total. A dropped mutation
reply is uncertain; a timeout while closing untouched handles after a known
reply does not invent an unknown mutation. Returned uncertainty also remains
in the numeric outcome snapshot, independently of the Desktop in-flight marker.
The last deletion result stays visible across repeated connection-failure frames.
Both remain explicit failures with
no automatic retry or replay. These source/framed/UI tests do not qualify native
mobile Files behavior, durable recovery, recursive Delete or background work.


Local Delete independently uses the pinned App Documents root in the same worker
and side-bound review sheet, without a remote capability or RPC. A current
successful listing and up to eight exact files/empty folders are required.
Prepare binds the current object, whose file size or empty-folder kind is shown
before confirmation. Review folder labels are sanitized presentation only;
actual virtual paths remain unchanged. Native
no-follow handles and one conditional capture/restore retain the existing local
writer permit through settlement. Unsafe restore preserves the capture with a
sanitized recovery locator only while its current rooted identity verifies; an
unverifiable location remains unknown. Recovery details stay separate from generic
counts/errors and disappear after later authority retirement. No recursive deletion, startup sweep,
durable recovery ledger or protocol operation is added. New Local Delete native
iOS/Android qualification remains pending.


### Optional display-root presentation

A reviewed Files stream may advertise `display_root` in its existing bounded
optional operation names. After authenticated Files opening and successful
native-root admission, a new client may send `{"op":"display_root"}` and receive
`{"type":"display_root","root":"/Users/example"}` using the existing request ID
and response envelope. The request carries no filesystem path. It is read-only
and retains ordinary per-request account, policy, deadline and disclosure checks.
Legacy/Open2 does not offer this operation. Ready and ReadyV3 greeting fields
and legacy bytes are unchanged; old clients ignore the optional name, and new
clients send no query when it is absent.

Desktop and mobile Files query the browsing stream once before the first
directory snapshot. The connection view retains the typed, Debug-redacted label;
Desktop clears its label on authority retirement. Desktop changes only the root
breadcrumb label; each clickable target and the inline path editor remain
virtual. Up is disabled at the configured virtual root. Ordinary SFTP labels
and path semantics are unchanged.

The response label is at most 4096 UTF-8 bytes, control-character-free and an
absolute POSIX, Windows drive or UNC display path. Portable validation does not
use the client's native path parser. Debug output redacts it. Both clients use
the existing filename display sanitizer when painting the label, replacing bidi/invisible formatters while
preserving ordinary RTL letters and the raw typed metadata. A local current-
authority check masks cached physical labels before polling, without filesystem
or network I/O. It lives only in the authorized view and never in inventory, credentials, profiles or request
path construction. All actual filesystem requests still use the virtual `/`
namespace with the configured parent fence and no-follow behavior. Old servers
fall back to Shared folder, without inventing a physical Home path. This adds
no mounted-volume, multi-root or symlink-following authority.

### Optional initial directory

Reviewed HOST openings may advertise `start_directory` in the existing optional
operation-name list. Only an observing client sends `{"op":"start_directory"}`;
the normal response result is `{"type":"start_directory","path":"/child"}`
using the existing enum tag conventions. The value is a virtual rooted path,
at most 4096 UTF-8 bytes, with existing <=255-byte valid components; it conveys
no authority and never changes the root/Up fence. The owner worker preflights the configured start with the existing retained-root
no-follow resolver before acquisition. Runtime preparation retains the allowed
root without requiring the start to exist, so loss of that child cannot block
HOST or unrelated shells. The metadata operation validates the start freshly
under current request/disclosure admission and refuses an unavailable start
without automatic fallback; malformed protected policy remains refused. Clients validate the returned shape and
start there without a second navigation or transfer replay. Mobile additionally
uses its existing rooted/name validator before publishing Ready, so a server
path unsupported by that client refuses initialization; normal Arabic names
remain valid. Desktop sanitizes rendered child breadcrumbs without changing
raw virtual targets. Start metadata Debug output redacts its path. Unadvertised/older
servers retain `/`; no historical greeting gains an unsolicited field.

Protected `Policy.start_in` is optional and omitted for the old default `/`.
It is independent of physical `root` display metadata. Owner absolute/`~` input
is converted locally before protected Settings publication; raw shorthand does
not travel on the wire. A new helper feature probe uses a separate
`capabilities files-start` command, leaving the strict old reply unchanged.
Native qualification of this increment is pending.


## Explicit HOST Allowed locations

A newly reviewed HOST policy may contain `locations` with one to eight absolute
`roots` and optional `start: {root, path}`. `root` is the protected list index;
`path` is a bounded root-relative virtual directory. This shape omits historical
`root`/`start_in` fields and is limited to 8 KiB encoded, including JSON escaping.
The lifecycle journal retains its 32 KiB limit with both approved Settings copies.
Cross-shape fields are rejected even when null. Historical singleton
`start_in: null` still decodes as the omitted start, and singleton serialization
and defaults are preserved. A Start-only edit keeps the historical singleton
read rules.

The staged helper must separately answer strict `capabilities files-locations`
with `{"schema":1,"host_files_locations_v1":true}` before acquisition/publication.
No field is added to historical capability replies. HOST description and opening
use explicit version 4 for this namespace; historical opening modes refuse it.
The existing ReadyV3 shape and version 3 capability DTO stay unchanged, with
optional operation name `locations`. Its request has no arguments and its reply
contains a bounded list of `selector`, `label`, `available`, and
`mutations_available`. Selectors are 32 lowercase hex characters, prepared once
per HOST grant and shared by browsing and transfer channels. They are not
persistent credentials or filesystem labels.

Each request path is `/selector` followed by the selected root-relative path.
Start metadata uses the same captured namespace. Multiple locations without a
start return `/`, a client-local chooser with no enumeration request. Clients
query locations before initial navigation, display the sanitized physical root,
strip selectors from breadcrumbs/editor/review/transfer labels, and keep Up
inside that root. Root choice never retargets queued jobs, open handles or reviews.
Old helpers and unsupported native roots report Files unavailable; unrelated
HOST/shell service continues. Missing or renamed start refuses initial Files
navigation without changing access or selecting a fallback.

A broad grant includes ordinary OS-readable data and supported subordinate local
mounts, including later mounts. Native complete-root no-follow lookup and retained
identity checks fence disclosure. Linux requires a supported local kernel
filesystem class, `openat2` and mount IDs from `statx` for exact freshness checks.
Regular-file data reopening uses the kernel's current-process descriptor path
inside a verified procfs mount. Windows supports only local NTFS for the new
namespace and retains non-reparse ancestor handles. macOS requires the recorded
27.2.1 containment floor and local APFS. Regular-file data requires either an
ownership-enforcing private full chain, or the separately qualified APFS/nodev
ordinary route. A failure after selecting the private route is terminal.
Unsupported filesystem classes stay unavailable. Strict operations retain link refusal;
the optional read-only path extension below separately admits contained targets.

Existing global write/Delete consent, complete strict trusted ancestor checks,
replacement/publication rules, channel/handle pools and deadlines remain whole
grant. On Unix, each strict absolute and relative mutation ancestor must pass
the filesystem check before the existing owner/mode/ACL checks. macOS requires
ownership-enforcing local APFS for mutation, including on volumes that permit
ordinary reads with ownership ignored. Linux requires the supported filesystem
class and mount ID for mutation. On Linux, mutation/review regular-file leaves
are pinned without crossing their qualified parent's mount, checked as supported
regular objects, then opened for data through that same pin. Supported directory
mounts remain available; separately mounted file leaves are refused for these
operations. The server rechecks the original contained parent against the
retained parent before new-scope upload and Delete effects.
Current-product Desktop/iOS/Android allowlist behavior remains pending native
qualification. Existing native evidence covers isolated API prerequisites.


An explicit failed-view **Choose location…** action uses a new foreground
authenticated opening pinned to the original account, stable host, key,
installation and principal. Missing or changed identity requires normal host
selection. The ephemeral navigation preference requires freshly queried
locations and current account/lifetime checks, then displays the client-local
chooser. It sends no Start, Stat, directory open or mutation before an explicit
location choice. DefaultStart requires a successful first folder listing for
an allowlist Start. ChooseLocation requires its own successful authorization and
uses only metadata from the fresh opening. Legacy metadata absence refuses
clearly. Native Desktop/iOS/Android recovery qualification remains pending.


## Optional read-only paths through links

An authenticated v4 allowlist stream may advertise `read_links` in its existing
ReadyV3 optional operation list. No opening version, protected setting or legacy
DTO changes. Each channel checks its own capability. Without this name, the new
client methods select strict requests before exchange; a failed new request
never retries using another operation or path.

| New request | Reply |
| --- | --- |
| `stat_readable`, `path` | `readable_stat`, `metadata`, `read_only` |
| `open_readable_directory`, `path` | `readable_directory`, `handle`, `metadata`, `read_only` |
| `open_readable_file`, `path` | Existing `file`, `handle`, `metadata` |

Existing `read_directory` on a new directory handle returns `readable_entries`
with rows `{name,kind,read_only}`, `done` and `skipped`. A strict directory handle
still returns historical `entries`. The opened handle fixes the page schema;
there is no mutable stream mode. Directory metadata and access come from that
same retained object, not a separate earlier Stat. Unsupported children are
read-only `unsupported` rows, with no target details. Deadline, cancellation,
resource and authority failures abort the reply instead of becoming neutral rows.

The resolver admits each target and traversal step inside the explicit allowed
union before following it. It retains source entries, participating roots,
traversed ancestry needed by `..`, and independently admitted final objects.
Absolute path prefixes select candidate roots, never grant authority. Upward
steps require qualified ancestry; moving into an enclosing allowed root needs
an independently checked relationship. No ambient canonicalize-and-reopen route
is used. Native metadata helpers alone do not authorize a target.
Virtual request paths keep their portable name restrictions. Unix link targets
retain their original native component bytes, with case-insensitive refusal of
the host staging prefix even before absolute-root selection. Trailing slash or
`/.` spellings are conservatively unsupported; they never normalize into a
regular-file read. Windows targets retain the native parser's recognized forms. A listed link is
resolved only after checking its original leaf form in the exact opened parent;
observed parent or leaf replacement aborts the page.

A resolution permits at most eight link hops, 4096 bytes per target/active path
and 32 KiB cumulative target text. One request shares 8192 native-work debits
and 2048 component visits across resolution, child rows and revalidation, within
its original 30-second job deadline and cancellation scope. Live request cost is capped at 48 native descriptors, as is retained stream
cost. Charge conservative helper scratch to the live request, and count popped
witnesses and both Unix iterator descriptors. Repeated equal
popped witnesses coalesce; changed identities refuse. Ordinary Unix traversal
does not retain a descriptor for every depth. Complex graphs can reach the
resource ceiling before eight hops. Each short page retains at most one resolved
alias, then continues on the same cursor. The existing Desktop 1024-page bound
can refuse alias-heavy folders before their entry limit. Actual budget/fence
failure still discards the whole reply. Existing chunk, handle and channel
limits remain. Fences verify retained root, source
parent, entry payload/name and target ancestry before disclosure and both sides
of pages/chunks. Observed change or failed checks refuse. This is a sequence of
retained-object checks, not an atomic whole-path snapshot.

Alias-derived paths and their descendants are read-only. Desktop and mobile
reuse their existing file managers and permissions to disable upload, mkdir and
Delete through those paths. Jobs retain their original alias spelling. Direct
access to an allowed target keeps the existing grant and strict mutation rules.
An opened readable directory also reports `read_only` when strict mutation
qualification cannot reopen that same held directory. This includes direct
shared or subordinate noowners directories whose allowed root still qualifies
for mutations. The advisory probe shares the request's native-work, descriptor,
deadline and cancellation limits. Eligibility failure preserves the readable
route; request-budget failures still abort. The flag is retained for subsequent
pages. It does not replace action-time checks or promise that later writes will
succeed.
All new readable file handles are ineligible for expected replacement proof,
including after the original name changes into a direct name for the same inode.
Replacement review continues to use strict `open_read`. Failed read/cursor fences
release their resources and leave only their existing bounded handle slot
closeable through unchanged `close`/`closed`.

Owner Start preflight and fresh runtime Start validation use the same bounded
resolver. A missing or denied Start still refuses default navigation; old clients
may refuse an alias through strict first listing. Native Desktop/mobile workflow
qualification remains a separate gate under DTFILES-02 / DT-07 and MOB-11.

## Mobile background job recovery (ADR 0090)

A supporting server may advertise the optional read-only `recovery_binding`
operation. It returns an opaque UUIDv4 encoded as 32 lowercase hexadecimal characters
without hyphens for the prepared filesystem
instance; channels from that preparation share it, and a new preparation changes
it even if the host scope remains equal. Older peers retain their existing
foreground wire behavior. A display path or host epoch alone cannot authorize
an automatic mutation after reconnection.

Opted-in mobile jobs capture that binding alongside the exact account and host
identity, then revalidate it through a fresh existing-key-only channel before
recovery. Missing or changed proof pauses automatic writes. Files view recovery
also verifies the original scope/binding and exact selector before listing; it
never remaps a label to a new allowed location. Previews and destructive actions
retain their foreground authority. Interrupted jobs restart from zero under
recorded private-stage custody; an unacknowledged publication remains uncertain
and is never automatically replayed. Native background qualification is tracked
separately under MOB-14.
