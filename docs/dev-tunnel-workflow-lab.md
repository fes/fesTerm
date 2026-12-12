# Opt-in Dev Tunnels service-client lab campaign

The normal-workflow campaign uses controlled GitHub identities, actual Dev
Tunnels discovery/relay, native credentials and the provider-authorized remoting
contract in [ADR 0086](adr/0086-provider-authorized-ordinary-remoting.md). It is
explicitly opt-in. A client signs in, sees its hosts automatically and expands a
host to fetch authorized sessions/profiles. It never needs to type a fingerprint,
OwnerBinding JSON or a per-device approval on the server for this normal path.
Host setup still requires explicit protected access consent; legacy installations
retain OwnerOnly until reviewed migration while disabled.

**Current coverage:** all twenty-four pinned functional cases are accepted
(desktop 12/12, Android 6/6, iOS 6/6), with no partial or unstarted cases. The first mobile pair is
Android→Linux [creation OFF](../validation/dev-tunnels/android-client-linux-native-off.json)
and [creation ON](../validation/dev-tunnels/android-client-linux-native-on.json).
The pinned functional matrix is complete; identical overall visuals and
qualification of one current combined release remain separate. The
service-client runner below uses the
ordinary client facade with **fes-festerm1**. Its schema-2
fixture rejects the old manual-pairing fixture and uses a distinct completion
marker; old results cannot qualify this flow. The runner does not create GitHub
accounts, automate password entry, accept credentials in job payloads or enroll
owners. Source integration and real-service execution must pass before using
this runner as normal-flow evidence; do not reinterpret its old fixture.

## Controlled GitHub identities

Use normal, owner-controlled GitHub accounts. This campaign does not depend on
a provider-issued pool of test accounts. Assign the existing identities these
roles without adding organization membership or anonymous tunnel access:

| Role | Campaign identity | Expected result |
| --- | --- | --- |
| Host owner and authorized client | `fes-festerm1` | Same-account host discovery and authorized inventory/attachment. |
| Unrelated client | `fes-festerm2` | The first account's private hosts are unavailable; direct access is refused. |

For a newly required identity, its responsible human owner should:

1. Use [GitHub signup](https://docs.github.com/en/account-and-profile/how-tos/account-management/creating-an-account-on-github)
   with a controlled email address, complete email verification, and configure
   two-factor authentication and owner-controlled recovery access.
2. Choose an account arrangement consistent with
   [GitHub's account requirements](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service#3-account-requirements).
   Signup must be human-operated. The free-account allowance is one personal
   account plus one machine account used exclusively for automated tasks;
   do not create an unrestricted collection of additional free personal accounts.
   Existing campaign names do not establish their ownership or billing plan.
3. Keep passwords, second factors and recovery material in private storage
   outside the repository, fixtures, job payloads and screenshots. Record only
   the public login, expected numeric GitHub ID and assigned VM/client role in
   nonsecret campaign metadata. Do not copy native credential stores between VMs.

On each host/client, use fesTerm Settings to add the intended GitHub account and
complete its official browser/device authorization. Check the browser's signed-in
account before approving the request. Ordinary discovery needs no PAT, client
secret, manually entered host fingerprint or copied owner binding. A successful
GitHub login alone does not enable the host or opt a local profile into sharing;
complete those explicit fesTerm steps below.

Keep the tunnel private: Microsoft's
[default access model](https://learn.microsoft.com/en-us/azure/developer/dev-tunnels/security)
requires the creating account to host/connect. Test the owner on both ends,
then switch the client through the normal account UI to the unrelated identity
and verify exclusion. Shared-profile visibility and creation OFF/ON are separate
host policy checks, even for the authorized account. Never grant anonymous access
to make a negative case pass.

Capture application results after authorization, excluding passwords, device
codes, tokens and recovery material. Copilot's initial-screen comparison below
does not require enabling a subscription or sending a paid model request.
These are setup instructions, not evidence that a fresh native identity test ran.

## Desktop and mobile matrix

The native campaign covers 24 cases: each direction below with generic shell
creation disabled and enabled. Directions name the server first.

| Server | Desktop clients | Mobile clients | Cases |
| --- | --- | --- | --- |
| Windows | macOS, Linux | iOS, Android | 8 |
| macOS | Windows, Linux | iOS, Android | 8 |
| Linux | Windows, macOS | iOS, Android | 8 |

Each normal case requires account sign-in, automatic discovery and authenticated
host expansion without manual pairing; advertised **Lab shared** and excluded
**Lab private** in inventory and direct requests; actual terminal I/O,
the expected generic-creation permission, exact detach and durable reconnect,
and screenshots on both server and client. Preserve issued identities after
uncertain results; expanding the matrix never authorizes replacement creates.

The accepted desktop cases are separately pinned cohorts, not one current
release. Historical local references and supporting SDK routes stay attributed.

| Client → server | Creation OFF | Creation ON |
| --- | --- | --- |
| Windows → Linux | [Accepted](../validation/dev-tunnels/windows-client-linux-0.17.12.json) | [Accepted](../validation/dev-tunnels/windows-client-linux-0.17.12.json) |
| Linux → Windows | [Accepted](../validation/dev-tunnels/linux-client-windows-native.json) | [Accepted](../validation/dev-tunnels/linux-client-windows-native.json) |
| macOS → Windows | [Accepted](../validation/dev-tunnels/mac-client-windows-native-off.json) | [Accepted](../validation/dev-tunnels/mac-client-windows-native.json) |
| Linux → macOS | [Accepted](../validation/dev-tunnels/linux-client-mac-native.json) | [Accepted](../validation/dev-tunnels/linux-client-mac-native-on.json) |
| macOS → Linux | [Accepted](../validation/dev-tunnels/mac-client-linux-native-off.json) | [Accepted](../validation/dev-tunnels/mac-client-linux-native.json) |
| Windows → macOS | [Accepted, resource exception retained](../validation/dev-tunnels/windows-client-mac-native-off.json) | [Accepted](../validation/dev-tunnels/windows-client-mac-native-on.json) |
| Android → Linux | [Accepted](../validation/dev-tunnels/android-client-linux-native-off.json) | [Accepted](../validation/dev-tunnels/android-client-linux-native-on.json) |
| Android → Windows | [Accepted, attributed composite](../validation/dev-tunnels/android-client-windows-native-off.json) | [Accepted](../validation/dev-tunnels/android-client-windows-native-on.json) |
| Android → macOS | [Functional; visual text open](../validation/dev-tunnels/android-client-mac-native-off.json) | [Functional; visual text open](../validation/dev-tunnels/android-client-mac-native-on.json) |
| iOS → Linux | [Functional, attributed composite](../validation/dev-tunnels/ios-client-linux-native-off.json) | [Functional, explicit ON/OFF composition](../validation/dev-tunnels/ios-client-linux-native-on.json) |
| iOS → Windows | [Functional, attributed composite](../validation/dev-tunnels/ios-client-windows-native-off.json) | [Functional, mixed cohorts](../validation/dev-tunnels/ios-client-windows-native-on.json) |
| iOS → macOS | [Functional; current pairs agree](../validation/dev-tunnels/ios-client-mac-native-off.json) | [Functional; reviewed ON pairs agree](../validation/dev-tunnels/ios-client-mac-native-on.json) |

The first two iOS functional records are [Linux OFF](../validation/dev-tunnels/ios-client-linux-native-off.json)
and [Windows ON](../validation/dev-tunnels/ios-client-windows-native-on.json). They
retain System input, visible app-owned keys, foreground/saved exact-generation
reopening and fresh44×34/53×42 query/Copilot counterparts. Linux87 SDK policy
and Linux91 current client proof are separate. d570/8389 pre-rebase iOS26,
signed HOST24/26 and localGUI24 producers are not relabeled as metadata27.
Linux LC_ALL differs; fonts/physical scale and first refusal/unknown-cause
limits remain explicit. Windows full-background local originals stay private
with hashes/sizes/provenance; public evidence contains two iOS screenshots and
four byte-original reports. No image is cropped or recreated. Built-in UIKit
keyboard display, pixel identity and a uniform combined-release cohort are
not qualified. The [Windows OFF case21](../validation/dev-tunnels/ios-client-windows-native-off.json)
adds current80 existing generic-shell I/O/reopen and two fresh references,
composing separately accepted Windows72 SDK policy negatives. Original ON82,
all33 actors/catalog/29 operations and preferences were preserved/restored.
Its two Windows background captures remain private with hashes/provenance;
two original iOS screenshots and four raw reports are public.

The [Linux ON case 22](../validation/dev-tunnels/ios-client-linux-native-on.json)
adds one creation, System and app-key input, foreground reopening and two
query/CLI pairs under creation-ON epoch 93. Saved AttachOnly reopening occurred
in a separate phase after restoring creation-OFF epoch 95. SDK epoch 89 policy
proof remains separately attributed. The local font was at its default 14 points;
iOS used 14 or 11.5 points. The actual LC_ALL difference is retained. All 26 actors,
catalog a62d, 50 operations, the detached writer 7 of the new 7ec session,
original settings/display and normal cleanup checks were preserved.

The [Mac ON case 23](../validation/dev-tunnels/ios-client-mac-native-on.json)
adds one persistent login-shell creation at HOME, System and app-key input,
foreground reopening and a new saved AttachOnly profile. Both raw pairs agree
except for case labels and elapsed time, including PENDIN changes and descriptor
restoration. With the local font at its default 14 points, the full CWD suffix,
MCP wording and body wrapping agree with the corresponding ON iOS frames. Both
exact tall originals show Pull requests followed by an arrow; later review
corrected the earlier omission description without a new native run. The historical Android 11-point text
differences remain unexplained; this case does not establish identical overall
visuals, pixel identity or a fix based on unsetting environment variables.
The [Mac OFF case 24](../validation/dev-tunnels/ios-client-mac-native-off.json)
completes the functional matrix using the existing saved target under OFF49,
with actual input, foreground reopening and two fresh query/CLI pairs. Current
OFF body text, CWD, MCP wording, navigation, wrapping and palette agree at both grids. The earlier ON
navigation description was corrected from its exact originals; historical Android
text differences remain unexplained. Supporting OFF45
SDK proof is separately attributed and was not replayed. Original ON51 and
all 18 actors, catalog prefix `7ec3`, 27 operations, metadata and cleanup were verified at
the closed case boundary. A later TestFlight build-memory booking is separate.
The tall carrier exit 1 and post-owner observer TypeError remain recorded
infrastructure limits alongside independent positive restoration checks.

The Android pair uses APK `150c8371` (runtime 0.17.24), genuine Linux GUI/HOST
0.17.24 (`697daa9a`), SDK `ab2904e8` and Copilot 1.0.112. Both actual 54×24 and
54×47 pairs retain all ten matching query replies and original screenshots.
Creation ON adds one named Bash login shell, a local AttachOnly shortcut and four
SDK resumes; original creation OFF is restored at HOST91. The tall Android
Copilot normal UI quit is unqualified; separate exact-owned pidfd SIGINT cleanup
is recorded. Locale/font/scale and zero-server wording differences remain. The
later corrected 0.17.26 APK and PR902 are not the producer of these native passes.

The Android→Windows ON case uses corrected APK `e0d6b6c7`/runtime26, signed
HOST26 `edaceef4`, its newly created versioned26 daemon and pinned Microsoft
ConPTY resources, SDK `ab2904e8`, and genuine local GUI24 `697daa9a`. One named
Cmd shell starts in HOME, reconnects through the same tab and saved AttachOnly
shortcut, and receives four SDK resumes without another Create. Actual 54×24
and 54×47 pairs match every raw field except case labels and timing, including
all ten single replies and six environment fields. Local 10 pt/192 dpi metrics and
mobile physical font/cell uncertainty remain explicit. Both fresh CLI pairs and
all owned app/shell/SDK processes drain normally. The tall Android trust/quit
path uses the existing Extended Keys Return after the first Gboard attempt did
not commit; no cause is inferred. `aw74loff1` is the explicitly reassigned ON
short report; that ON record claims no reserved OFF local pair or OFF acceptance.

The Android→Windows OFF record is an attributed composite. The earlier
Windows72/shared `7946` workflow and SDK prove shared/private/stopped policy
behavior; its retained sessiond12/Inbox console counted only three replies,
with seven OSC observations absent. Fresh Windows76 parity instead uses the
existing account-authorized HOST-created `3c35` generation with current26
daemon/pinned resources. This generic shell is not a shared server profile.
Genuine input, reconnect and saved AttachOnly reopen require no new shell or
SDK replay. Fresh OFF 54×24/54×47 remote/local reports match every field except
case/timing, and fresh initial Copilot screens match logical layout and palette.
Original creation-ON policy is restored at78; owned processes drain normally.
Legacy/input first results, mixed GUI24/Android26/HOST26 cohorts and physical
metrics remain explicit. No uniform-snapshot or current-release claim follows.

The Android→Mac pair is accepted for pinned functional workflow: one ON43
creation with zsh login/HOME, genuine Gboard I/O, foreground/saved AttachOnly
reconnect, independently attributed ON/OFF SDK policy checks and two fresh
54×24/54×47 comparisons per case. OFF45 reuses the authorized existing generic;
original ON47, actors/catalog and display mode are restored with normal drains.
Android APK9796/sourceef0613d and genuine Mac HOST/localGUI26/edaceef4 remain
attributed separately from the cached supporting SDK.

For this historical Android 11-point pair, exact Copilot body text remains an
open visual gate: the local CWD label omits
`r22` and MCP wording differs, despite equal actual CWD, six environment fields,
ten query replies and nonexported COLUMNS/LINES. The differences persist in
OFF no-input captures five seconds later. Local11pt/1×/CUP and Android
post-resize capture limits stay explicit; fd2 is unclassified, not proved
non-TTY or misrouted. A fresh OFF local image can be byte-identical to ON;
separate CLI/window/capture provenance is retained. Functional acceptance
does not close exact body-text/pixel identity or combined-release qualification.

A [separate corrected Mac control](../validation/terminal-styled-run-wrap-native-macos-pr920.json)
verified the full CWD suffix `r22` and full MCP connected label at 54×24,
11 points and 1× scale after the styled-run wrapping correction in
[#920](https://github.com/fes/fesTerm/pull/920). This was a development GUI
whose source tree matches the merge. Public release 0.17.27 predates the
correction. The historical Android captures retain their original results.

The final Mac→Windows OFF case uses signed GUI/HOST21, its retained native15
daemon and separately pinned local19 references. The genuine stopped HOST15→21
update and separate Enable40 reached authoritative Listening, preserving all27
original actors. Its first final-scope observation warning remains recorded; no
clean first-Enable or combined-release qualification is inferred.
The Windows→Mac pair uses signed test GUI/HOST20 with retained client support
files, older Mac local R22 references and a separate SDK777 service check. The
first OFF phase completed functional I/O and normal drain but failed its carried
Mac disk threshold after an unproved whole-volume decline. That original failure
remains; later phases used an explicitly reviewed prospective8GiB operational
reserve and Windows admission policy with all continuing floors retained. The
128MiB private capture cap is not a public repository asset allowance. Later Mac
Disable/Enable and existing I/O are component evidence, not a combined release.

Mobile cases run the actual shared mobile client using `--host-clients` with
`scripts/build-ios-spike.py` or `scripts/build-android.py`. Record the exact app
source/build and whether execution used hardware, Simulator or emulator. Include
software-keyboard input and background/foreground reconnect. Simulator/emulator
results do not qualify physical-device lock, biometric or lifecycle gates.
The desktop service-client runner below cannot qualify mobile cases. Packaging,
headless fixtures and an available device do not count as a completed case.

The [pinned 0.17.12 Windows-client/Linux-server record](../validation/dev-tunnels/windows-client-linux-0.17.12.json)
qualifies the two existing controlled OFF/ON cases using composed functional,
visual and persistence evidence. It retains the original cleanup uncertainty
and the separate successful followup; it does not complete the 24-case matrix.

The [Windows 0.17.12 pending-Disable recovery record](../validation/dev-tunnels/windows-disable-0.17.12.json)
records same-epoch completion and a fresh Disable/Enable cycle. This lifecycle
qualification does not execute the full Linux-client/Windows-server pair.

The [Windows 0.17.13 cwd record](../validation/dev-tunnels/windows-cwd-0.17.13.json)
qualifies fresh signed-daemon `cmd.exe` startup in the selected directory on
Windows ARM64 (`HOST-02`/`HOST-03`). It does not qualify the full remote pair or
its `DT-02` Copilot comparisons; it adds no matrix case.

## Fresh Copilot visual parity in every case

Fresh actual GitHub Copilot CLI visual parity is an active acceptance requirement
under DT-02 and MOB-06 for all 24 cases above, including Desktop, iOS and
Android clients in both creation-policy phases. A successful service-client
phase, old terminal recovery screen, captured byte replay or CPU renderer test
does not complete this requirement.

For each case, pair a fresh Copilot process in the server's local fesTerm shell
with a fresh Copilot process reached through the actual Dev Tunnels client.
The owner's acceptance scope is the initial Copilot screen, including its
unauthenticated welcome/sign-in screen. Neither controlled GitHub account has
Copilot enabled. No Copilot sign-in, plan activation, model selection or model
request is required for this comparison; Dev Tunnels authentication remains
required independently. Compare the same initial state on both sides.
When generic creation is off, use an already-running opted-in shared profile
or an existing account-authorized HOST-created shell. Do not enable creation,
create, recreate or replace a durable generation merely to obtain a fresh
Copilot process. Verify and attribute the shared, private and stopped-session
workflow requirements independently; reuse is not a native acceptance waiver. Record the exact server/client app and helper source/build identities,
host/session generation and attachment, Copilot version and executable hash,
controlled working directory, shell and selected locale values. Pin the
same Copilot version, initial state, theme, font and font size/scale for the
comparison; record any unavoidable platform rendering difference explicitly.

Before launching either process, settle both terminal viewports at the same
columns and rows (for example 100 by 32). Record each terminal content rectangle
in logical and physical pixels, display scale and font metrics, excluding app
chrome and the software keyboard. A matching outer window size is insufficient.
Observe the actual PTY size before the launch input is accepted, then resize to
a second matched grid and repeat the observation. Record the selected `TERM`,
`TERM_PROGRAM`, `COLORTERM`, `LANG`, `LC_ALL` and `LC_CTYPE` values, distinguishing
unset values. Use bounded actual query/reply observations for DA1/DA2, DSR and
supported color/mode queries; verify one response per request and compare the
local and remote results at the same cursor, viewport and palette state.
Static server terminal identity is permitted for these fesTerm clients; do not
infer missing capability transfer merely because the creation request has no
terminal metadata fields. Do not substitute synthetic xterm probe replies. The opt-in
[terminal collectors](native-terminal-capability-probe.md) observe fixed queries
in the existing foreground PTY/console. The Windows test helper observes the
application-visible ConPTY/console stack, whose Conhost may mediate replies;
actual Windows collection and paired comparisons remain a separate native gate.

Capture the fresh local reference on the server and the corresponding actual
client screen at matching initial-screen checkpoints. Compare the visible
glyphs, backgrounds, wrapping, cursor and screen-mode behavior. Review each pair
for the same terminal layout and visible colors, with platform rasterization
and any varying initial-screen text identified separately. Retain both screenshots
and the bounded geometry/environment/query observations with the case identity.
Use only the dedicated controlled working directory; do not export arbitrary
terminal history, credentials, device codes or provider diagnostics. iOS/Android
evidence must show the actual application and its keyboard/rotation geometry, and identify hardware,
Simulator or emulator. A missing CLI, required runtime or usable Dev Tunnels
session leaves that case blocked. A missing Copilot entitlement does not block
the initial-screen comparison. Installation or a version command alone does
not establish an actual initial-screen visual comparison.

Keep the deterministic resize-before-input regressions separate from this native
visual evidence. Desktop retains input in its existing bounded queue while a
refused resize waits, retries the latest viewport and drains after acceptance.
Mobile forces a pending viewport resize before input; if it is still refused,
it reports **Input not sent: viewport resize rejected; disconnected.** The input
is not replayed. Check these paths, including sustained resize backpressure and
a superseded viewport, without claiming that a passing CPU test proves native
PTY ordering or Copilot appearance. Reuse the existing capture/render and client
controller harnesses; this requirement adds no VM adapter payload, mode or
protocol capability. Fresh native Copilot comparisons remain unqualified until
the paired records exist for every case.

## Protected create protocol and legacy reservations

New intents also pin `create_access = "owner_default"`. Microsoft documents
[creator-only private access by default](https://learn.microsoft.com/en-us/azure/developer/dev-tunnels/security#tunnel-access).
The native campaign received HTTP 400: individual-user ACL entries are currently
disabled by the service. New creates therefore omit access-control entries;
they never fall back to anonymous or organization access. Every resource query
explicitly requests the full ACL. New-mode receipts reject nonempty tunnel or
port ACLs and unknown ACL fields. The authenticated account, exact conditional
reservation and recorded resource incarnation remain required; an empty ACL is
not independent owner proof. Actual inner HOST key verification and explicit
protected access/creation policy remain required under ADR 0086.

A missing access-policy field preserves the old `github_users` intent. Existing
bound receipts retain that exact policy for observation and host-token checks.
An unbound legacy reservation cannot be reinterpreted as an owner-default
request. The explicit authenticated-absence/archive Reconcile path below covers
both legacy TCP and legacy user-ACL intents; submitted/uncertain originals,
receipts and bindings cannot be retired through that path. Unknown policy
values refuse. A fresh reviewed Enable after successful retirement pins the new
policy and requires matching signed helpers.

New HOST cloud intents pin `create_protocol = "auto"` in the protected resource.
Microsoft's [port protocol contract](https://learn.microsoft.com/en-us/azure/developer/dev-tunnels/cli-commands#advanced-manage-dev-tunnel-ports)
supports `auto`, `http`, and `https`; the native campaign observed a definitive
HTTP 400 for the previous `tcp` request. The outer service protocol does not
change the inner SSH/HOST handshake, protected access consent, private account ACL, or
shell creation grants. Receipt and host-token checks require the exact pinned
protocol as well as the existing resource and account bindings.

A protected resource without this field decodes as the legacy `tcp` intent.
Unknown values refuse. Provisioning never converts a legacy reservation to
`auto`, clears it, or issues a replacement ID. It refuses before credential
loading or network work, preserving both submitted/uncertain and unsubmitted
originals. `submitted = false` alone is not migration evidence.

Use the existing explicitly reviewed **Reconcile** action for an unsubmitted,
unbound legacy reservation with no receipt. It confirms the native account,
requires an authenticated exact-resource absence, then rechecks the exact
protected record, lifecycle snapshot and cancellation before retiring anything.
A present resource, submitted/uncertain original, receipt, binding, account
failure, or changed epoch refuses and preserves the journal. This path does
not delete a cloud resource or stop sessions.

Before clearing the reservation, Reconcile durably archives the exact original
private bytes. That archive also fences the old ticket: a crash before clearing,
or after clearing but before lifecycle release, cannot create a replacement on
that ticket. A subsequent Reconcile validates the archive and finishes only
that old lifecycle operation. Corrupt or mismatched archives refuse. After
Reconcile reaches Disabled, use a new reviewed **Enable** to obtain a later
epoch and a new pinned `auto` intent. The original archive remains preserved.
Do not delete or edit the private journal to continue the campaign. Uninstall
cannot retire an unbound reservation because it requires a bound receipt and
confirmed native stop; it is not a substitute for this recovery.

The previously released signed `festerm-host` 0.17.1 runtime contains the same
old protocol assumption. Updating the desktop source alone does not qualify
that runtime. Native campaign execution requires a reviewed, authenticated
candidate host bundle built with the protocol pin and exact receipt checks;
record its source, manifest and executable hashes separately from the old
signed bundle. Older runtimes reject the newly pinned resource schema rather
than receiving a silently changed intent.

## Scope and required fixtures

Use dedicated ordinary-user host and client VMs. The service-client runner
bounds Linux/macOS children with an owned process group. Windows uses an owned
kill-on-close Job: the child starts suspended with restricted inherited stdio
handles, is assigned and verified before resume, and the Job is terminated and
confirmed empty after either parent exit or timeout. Unavailable Job APIs,
refused assignment or unconfirmed cleanup are **blocked**, never pass.
Keep the host's signed service running while the client campaign executes. The VM lab must have a pinned,
reviewed fesTerm adapter that includes `dev-tunnel-workflow`, and the private host
configuration must explicitly allow that mode. The job payload remains `{}`.
The shared lab's usual exact-source staging, exclusive lock and watchdog apply.
Do not change unrelated VM security, permissions, snapshots or services.

The native runner regression suite is separate from the authenticated service
campaign:

```sh
python -m unittest discover -s scripts/tests -p test_dev_tunnel_workflow.py -v
```

At source `d0cf0a37ae0f4e1f23d15a52f590e5ea92b9b7c2`, the 2026-11-14 Windows
run using official CPython 3.13.17 ARM64 embedded passed 18 tests with one
Unix-permission-mode test skipped. The native Win32 layout/handle test and real
parent-exit, descendant cleanup, timeout and bounded-output cases executed.
This is process-ownership evidence only: authenticated service, native GUI and
iOS acceptance remain separate and unrun by this regression command.

On the host, use the normal fesTerm Settings/profile UI to:

1. Sign in as `fes-festerm1` using device authorization, enable remote access and
   choose that verified account. Setup requires the exact signed host bundle
   and working native service/vault prerequisites. Explicitly review account-based
   access; an older OwnerOnly installation needs its reviewed stopped migration.
2. Save a dedicated durable local-shell profile named **Lab shared**, and opt it
   into this computer's host catalog. Use an ordinary POSIX, cmd or PowerShell
   shell that supports `echo`, without a startup TUI or interactive login task.
3. Save another durable profile named **Lab private**, leaving sharing off.
   For the direct-UUID denial fixture, use a dedicated lab profile that was
   previously published and is now unshared, retaining its actual protected
   logical ID and revision. A never-published local profile has no HOST logical
   ID; do not invent one and call that proof of revoking a known target. The
   runner never publishes or changes the private fixture itself.
4. Start with **Allow remote clients to create shell sessions** off.
5. Start **Lab shared** locally before the creation-off phase. Remote Ensure
   may reuse that running generation but must not start a stopped profile.

On the client, use the normal account and host-discovery UI to sign in as the
same controlled identity, see hosts automatically and expand the selected host.
The ordinary facade verifies the provider route and actual SSH key, obtains
authenticated host details and prepares its native device key without a user
typing or copying those values. No saved recipe or owner approval is required.
Record the exact public tunnel locator and private profile's logical ID/revision
for the diagnostic fixture below; these are operator test inputs, not fields in
the normal connection UI. Display-name matching never grants authorization.

For interactive macOS setup, use `python3 scripts/run-macos-development.py
--output /absolute/private/new-client-run` from the checkout and keep its tracked
supervisor alive through testing. The directory must be new, outside the
checkout and under a trusted ordinary-user home. The launcher records the
isolated configuration at `new-client-run/config/festerm.toml` and the runtime
at `new-client-run/sessiond`. Retain those paths for the client campaign. On
Windows/Linux use the existing isolated native development/lab launch procedure
and its actual configuration/runtime paths. Do not point the campaign at a
personal production profile or copy a native vault between machines.

Account sign-in and protected host setup require the responsible operator. A
GitHub password or PAT is not an OAuth credential for this runner; the local
password record supplied in chat is never read by the runner or committed.
Complete GitHub's browser verification and any 2FA normally. The native store
must remain unlocked/available to the ordinary-user client process.

## Local operator record

Create `~/.festerm-lab/dev-tunnel-workflow.json` on the **client VM**, outside
source and artifacts. On Windows `~` is the ordinary user's profile directory.
The containing directory and native development directories must be private;
on Unix create them with mode `0700` and the record/configuration with `0600`.
Windows uses current-user-only ACLs, verified again by the native test. Existing
untrusted modes, aliases or ACLs are refused; the campaign never repairs them.

The record contains public fixture metadata and explicit input consent only:

```json
{
  "schema_version": 2,
  "account": "fes-festerm1",
  "configuration": "/absolute/private/new-client-run/config/festerm.toml",
  "runtime_root": "/absolute/private/new-client-run/sessiond",
  "locator": "REPLACE-WITH-EXACT-TUNNEL-ID.CLUSTER",
  "shared_profile_name": "Lab shared",
  "private_profile_name": "Lab private",
  "stopped_shared_profile_name": "Lab stopped shared",
  "private_logical": "REPLACE-WITH-PRIVATE-PROFILE-LOGICAL-UUID",
  "private_revision": 1,
  "generic_logical": "REPLACE-WITH-A-NEW-CANONICAL-UUID",
  "denied_logical": "REPLACE-WITH-A-DIFFERENT-NEW-CANONICAL-UUID",
  "creation_allowed": false,
  "allow_shell_input": true,
  "shell": "posix"
}
```

Use the private profile's actual logical UUID and current revision. Generate
the two new generic/denied UUIDs once during fixture preparation, for example with
`python3 -c 'import uuid; print(uuid.uuid4()); print(uuid.uuid4())'`. Replace both
placeholders and keep those identities unchanged across runs. They must differ
from each other and from the shared profile's logical identity. The denied
logical identity must not already have a running session. Do not generate a
fresh logical ID to escape an uncertain result. Never add a password, token,
private key, arbitrary shell command or arbitrary executable to this record;
unknown fields are refused. `shell` must be `posix`, `powershell` or `cmd`,
matching both the shared fixture and host default generic shell. The fixed
probe assembles a fresh nonce remotely; its complete expected output is absent
from sent input, and only a terminated full output line passes.

For creation OFF the wrapper additionally requires `stopped_shared_profile_name`:
a distinct advertised shared profile whose logical ID has neither a running
session nor an uncertain target in the complete authenticated inventory. The
test sends one actual `EnsureProfile` RPC, requires exact `Denied`, then verifies
the same catalog logical ID/revision remains without a session or uncertainty.
It never starts or ends that fixture. An uncertain inventory is not NotStarted.
The generic OFF probe uses `Ensure`, which reaches the server even when creation
is off, and verifies no session/uncertainty afterward; explicit `Create` can be
refused by the client before transport and would not prove server enforcement.

Private-profile exclusion checks the catalog, sessions and uncertain targets
for its exact logical identity; a stopped or previously published private
profile is not assumed to be Running.

Only a completed stopped-profile check emits
`FESTERM_DEV_TUNNEL_LAB_STOPPED_PROFILE_DENIED_PASS`; the OFF wrapper requires it
in addition to the ordinary completion marker. The Rust field stays optional
for older schema-2 fixtures, but their ordinary marker alone does not qualify the
full OFF matrix. ON records omit this field and do not claim the negative check.
Pure inventory/fixture tests are automated; actual provider/native-vault server
execution and each native UI/Copilot case remain separate acceptance evidence.

## Execute both creation-policy phases

From the exact candidate checkout on the client VM:

```sh
python3 scripts/check_dev_tunnel_workflow.py --run --result /absolute/lab-artifacts/dev-tunnel-workflow-off.txt
```

The explicit `--run` permits real service calls and the fixed echo command in
the dedicated fixture shells. It does not grant new host permissions. The
runner first compiles the single ignored integration test with a 15-minute
build bound, then runs it with a 3-minute process-tree bound. Protocol, worker,
output and exact-detach bounds also apply inside the test.

The creation-off phase verifies:

- native stored credentials represent `fes-festerm1`, and GitHub confirms the
  expected numeric account identity;
- actual account-scoped discovery lists the selected HOST endpoint;
- provider-pinned HOST resolution and ordinary authentication succeed without
  a manual-owner receipt or enrollment;
- the opted-in shared profile is listed and the private profile is excluded;
- a direct ensure of the known private profile is denied;
- shared-profile Ensure reuses the already-running generation while creation is off;
- encrypted terminal input produces a fresh, non-echoed output marker;
- exact detach requires a confirmed Stopped receipt (AlreadyStopped does not
  qualify) and leaves the same durable logical session/generation available;
- another shared-profile ensure resumes the same generation;
- generic ensure of the dedicated missing denied logical identity receives an
  explicit host Denied response, rather than success or inferred absence.

Next use the **host UI** to enable generic remote creation, including any
required reviewed reconfiguration. No per-device owner-key approval is needed.
Remove `stopped_shared_profile_name` and change `creation_allowed` to `true` in the operator
record. Rerun with a new evidence destination:

```sh
python3 scripts/check_dev_tunnel_workflow.py --run --result /absolute/lab-artifacts/dev-tunnel-workflow-on.txt
```

This phase repeats shared-profile checks and ensures the stable generic lab
logical session with the fixed nonblank name **fesTerm VM lab generic**. It
checks terminal I/O, exact detach, survival and a second ensure returning the
same logical/generation without a duplicate shell. Persistent fixture shells
remain intentionally available for subsequent inspection; the runner never
sends End or deletes tunnels. Disable remote access through the host UI after
operator inspection if no further campaign needs it.

The VM adapter invokes this same runner with fixed arguments and a result file
beneath the supplied artifact directory. For optional validation outside the
adapter, set both `FESTERM_RUN_OPTIONAL_VALIDATION=1` and
`FESTERM_RUN_DEV_TUNNEL_LAB=1`; the latter is never inferred from the global
optional-validation switch. A requested but blocked campaign fails the optional
aggregate, rather than silently becoming skipped/pass.

## Failure, reconciliation and evidence

Exit `0` means the selected **service-client** phase passed. Exit `2` means a
required operator/native prerequisite is blocked; exit `1` means build,
protocol, fixture assertion or timeout failure. A zero-test selection and a
successful exit without the exact completion marker are failures. Child output
is drained nonblockingly into a bounded private memory tail, never copied into
evidence. The owned POSIX group is terminated after normal parent exit as well
as timeout/interruption, with unconditional SIGKILL after the short grace even
if the direct parent already exited. No reader thread or blocking pipe close
can extend the deadline.
The exported result contains only account label, scope, classification and
`gui_acceptance=unrun`; it contains no credentials, terminal history or raw
provider diagnostics.

Before generic ensure is issued, its exact operation is captured through the
existing native protected-original store. Any recovered original stops an
unattended rerun and requires explicit operator reconciliation. Only a
correlated, confirmed response followed by successful exact detach/survival, or
the expected explicit denial, permits local removal of that exact original.
Unknown, lost or failed outcomes retain their original identity. Cancellation
never triggers a replacement create. No cleanup targets a session by display
name or broadly kills host helpers.

This campaign does **not** pass first-time GUI setup, form-open networking,
Save-versus-Connect interactions, clipboard/browser delivery, account-switch
usability, disable/revocation, changed host identity, accessibility, or iOS
Keychain/device/suspension acceptance. Execute those as separately recorded
native UI/device scenarios against the same pinned source. A protocol pass must
not hide a failed or unperformed UI scenario.

## Updated UI review captures

The UI corpus is published once in the canonical
[desktop manifest](images/ui-state/manifest.json) and
[mobile manifest](images/ui-state-mobile/manifest.json). The workflow index
below links those exact images rather than retaining duplicate PNG copies that
can drift independently. Every manifest binds image hashes and source
provenance; the captures use production widgets with synthetic fixtures and
do not establish native sign-in, provider access, hosting readiness or
physical-device acceptance.

### Host setup and account authority

| Phase | Desktop review | iOS/shared mobile review |
| --- | --- | --- |
| Host installer and platform command | [macOS setup](images/ui-state/host-setup-macos.png), [Linux setup](images/ui-state/host-setup-linux.png), [Windows setup](images/ui-state/host-setup-windows.png) | [installer command](images/ui-state-mobile/phone-host-setup.png), [legacy setup disclosure](images/ui-state-mobile/phone-settings-legacy-setup.png) |
| GitHub account management | [account picker](images/ui-state/remote-account-picker.png), [device code](images/ui-state/remote-device-signin.png) | [tunnel accounts](images/ui-state-mobile/phone-settings-tunnel-accounts.png), [sign-in](images/ui-state-mobile/phone-signin.png) |
| Remote access enablement and permissions | [requested](images/ui-state/remote-enable-requested.png), [listening](images/ui-state/remote-enabled-listening.png), [permissions](images/ui-state/remote-permissions.png) | Hosting is desktop-only; the iOS catalog documents the native gap. |
| Repair, interruption and failure | [repair checking](images/ui-state/remote-repair-checking.png), [repair blocked](images/ui-state/remote-repair-blocked.png), [error](images/ui-state/remote-error-native-timeout.png) | Protected vault and service state remain native evidence. |

### Client discovery, selection and connection

| Phase | Desktop review | iOS/shared mobile review |
| --- | --- | --- |
| Sign-in and account selection | [signed out](images/ui-state/dev-tunnel-hosts-signed-out.png), [accounts](images/ui-state/dev-tunnel-hosts-accounts.png), [reauthentication](images/ui-state/dev-tunnel-hosts-reauth.png) | [signed out](images/ui-state-mobile/hosts/phone-hosts-signed-out.png), [accounts menu](images/ui-state-mobile/hosts/phone-hosts-accounts-menu.png) |
| Discovery states | [loading](images/ui-state/dev-tunnel-hosts-loading.png), [empty](images/ui-state/dev-tunnel-hosts-empty.png), [retained error](images/ui-state/dev-tunnel-hosts-error.png) | [empty](images/ui-state-mobile/hosts/phone-hosts-empty.png), [loading sessions](images/ui-state-mobile/hosts/phone-hosts-loading-sessions.png), [unavailable](images/ui-state-mobile/hosts/phone-hosts-unavailable.png) |
| Host/session inventory | [session table](images/ui-state/host-workspace-sessions.png), [empty inventory](images/ui-state/host-workspace-empty.png), [unknown shared state](images/ui-state/host-workspace-unknown.png) | [sessions](images/ui-state-mobile/hosts/phone-hosts-sessions.png), [inventory empty](images/ui-state-mobile/hosts/phone-hosts-inventory-empty.png) |
| Create, attach and trust review | [new host shell](images/ui-state/host-workspace-new-shell.png), [host verification](images/ui-state/host-workspace-verify.png), [client approval](images/ui-state/host-workspace-approve.png) | [creation off](images/ui-state-mobile/hosts/phone-hosts-creation-off.png), [launch review](images/ui-state-mobile/hosts/phone-hosts-launch-review.png), [legacy host verification](images/ui-state-mobile/phone-tunnel-host-verify.png) |
| Result and recovery | [connecting](images/ui-state/host-workspace-connecting.png), [attention](images/ui-state/host-workspace-attention.png), [result](images/ui-state/host-workspace-save-result.png) | [connecting profile](images/ui-state-mobile/hosts/phone-hosts-connecting-profile.png), [resumed notice](images/ui-state-mobile/hosts/phone-hosts-result-notice-resumed.png), [recreated notice](images/ui-state-mobile/hosts/phone-hosts-result-notice-recreated.png) |
| Takeover and termination | [takeover](images/ui-state/host-workspace-takeover.png), [terminate](images/ui-state/host-workspace-terminate.png) | [takeover](images/ui-state-mobile/hosts/phone-hosts-takeover.png), [terminate](images/ui-state-mobile/hosts/phone-hosts-terminate.png), [320 × 568 terminate](images/ui-state-mobile/hosts-narrow/phone-narrow-hosts-terminate.png) |

Legacy single-session Dev Tunnel capture remains separate from the HOST/Find &
Connect workflow:

- [Desktop legacy disclosure](images/ui-state/dev-tunnel-hosts-legacy.png)
- [Desktop legacy staged profile](images/ui-state/dev-tunnel-hosts-legacy-save.png)
- [Desktop device sign-in](images/ui-state/dev-tunnel-device-copied.png)
- [Desktop host trust](images/ui-state/dev-tunnel-trust.png)
- [iOS HOST editor](images/ui-state-mobile/phone-editor-devtunnel-new.png)
- [iOS legacy editor](images/ui-state-mobile/phone-editor-devtunnel.png)
- [iOS sign-in copy failure](images/ui-state-mobile/phone-signin-copy-failed.png)
- [iOS legacy connection stages](images/ui-state-mobile/phone-tunnel-attaching.png)

Native GitHub browser delivery, OS credential storage, protected HOST approval,
service-manager readiness and real relay I/O remain separate campaign evidence;
no headless image substitutes for them.
