# fesTerm

A cross-platform graphical terminal emulator and native SSH client, written in
Rust.

A [direct Dev Tunnels experiment](docs/dev-tunnels-experiment.md), included in default desktop builds,
exports one existing daemon session through a separate bridge. It is
GitHub-provisioned and not production-qualified. Native GitHub device sign-in
and tunnel-name discovery use the SDK-published Microsoft Dev Tunnels GitHub
application, without a client secret or per-user registration; broader native
service qualification remains open under
[#429](https://github.com/fes/fesTerm/issues/429);
advanced scoped-token activation remains available.

An optional, default-off [JavaScript terminal-program developer slice](docs/adr/0088-javascript-terminal-program-sessions.md)
runs a frozen repository-owned QuickJS echo fixture in its own normal terminal
tab. It is distinct from JavaScript automation and has no shell, local-file,
or automation-target authority. Build with `--features javascript-program-dev`
to inspect the slice; production confinement, saves/resume, native lifecycle,
and game integration are not accepted.

The host-based Desktop/iOS/Android workflow requires automatic account-scoped
host discovery, authorized inventory on host expansion and durable session
creation under the host's global policy. Normal connections must not require
fingerprint entry, JSON or per-device manual pairing; the active correction is
specified in [ADR 0086](docs/adr/0086-provider-authorized-ordinary-remoting.md).
iOS development builds
select `--host-clients`; TestFlight selects that client graph. The
[opt-in VM lab campaign](docs/dev-tunnel-workflow-lab.md) targets a dedicated
controlled account and a private native test fixture; a missing fixture blocks the
campaign and does not count as end-to-end acceptance.

The host also offers an explicitly enabled
[rooted filesystem protocol](docs/dev-tunnel-files-protocol.md) for enumeration
and streaming transfers. Desktop Dev Tunnels Files sessions reuse the SFTP
file-manager presentation and queue for browse, upload/download, mkdir and
bounded read-only previews. Separately reviewed deletion of files and empty
folders requires an additional default-off host permission; old write grants
never authorize it. Rename/chmod/link parity remains separate work. Mobile
`host-clients` Files supports rooted browse/download/Markdown preview and,
with a current write grant, regular-file upload and folder creation through the
shared transfer queue. Saved Files destinations reopen with fresh account-bound
Files authority; separately granted remote Delete reviews up to eight files or
empty folders before confirmation. Local Delete independently reviews up to eight
Documents files or empty folders, even when remote Delete is off. A scoped
[iOS Simulator Local Delete check](validation/dev-tunnels/mobile-files-ios-local-delete-native.json)
passed file/empty-folder Cancel and fresh Confirm. Separately attributed Android
Local Delete components are recorded below; remaining native lifecycle cases
are pending. Remote-permission independence has automated coverage and a separately pinned
iOS Simulator/Linux read-only download and Local Delete component. A separate
Android/Linux component verified the read-only controls, download and independent
Local Delete; wider native crosscuts remain pending. Pinned [Android ordinary Files components](validation/dev-tunnels/mobile-files-android-native-components.json)
are accepted against Linux, Windows and Mac, with separately attributed builds.
Pinned [iOS Simulator components](validation/dev-tunnels/mobile-files-ios-native-components.json)
retain their build attribution. Reuse accepted restart and active-transfer retirement
after switching to the home screen, explicit Reconnect components, supported
mkdir/layout, UIKit Save and Android lock-callback composition. iOS folder
creation on Linux and Windows has not been observed.
[Scoped native sign-out/same-account re-authentication](validation/dev-tunnels/mobile-account-signout-reauth-native-components.json)
is accepted on iOS and by composed Android components. The user reported Files opening and one post-lock Reconnect passing after normal
HOST recovery; the prior failure cause remains unknown. [Scoped Windows backend
CI evidence](validation/dev-tunnels/files-native-boundary-recovery-components.json)
qualifies AF_UNIX, ReFS and mounted-NTFS refusal. The owner accepted item 25 at
this attributed component scope on 29 November. Direct iOS folder creation on
Linux/Windows and the blocked Linux mount-identity whole case remain deferred,
non-blocking checks, not passed tests. These are scoped components, not
combined-release acceptance. The grant is off by default and can be changed/revoked on
an existing host. A [pinned Mac-to-Linux native check](validation/dev-tunnels/linux-files-native-readwrite.json)
qualifies a reviewed read/write grant, small upload/download, preview and mkdir
with Delete off. The [signed 0.17.24 component record](validation/dev-tunnels/files-native-0.17.24.json)
adds a 16 MiB Linux upload and Linux-to-Mac download, mkdir, upload and reviewed
file/empty-directory deletion, including Delete Cancel preservation. It also records
the accepted Linux-to-Windows 97-byte download, 1 MiB upload, mkdir and reviewed
Delete Cancel/Confirm component. Separate [provider-boundary components](validation/dev-tunnels/files-provider-native-components.json)
record pinned Linux/Windows HOST24 and Mac HOST26 RO/WRITE refusals and original
permission restoration; these use distinct SDK builds. Wider
native/provider Desktop qualification remains pending.

Newly reviewed Files settings separate **Allowed locations** from **Start in**.
If a starting folder becomes unavailable, **Choose location…** opens a fresh
authenticated chooser for the same host. When the failed opening has no
authenticated host identity, select the host again. Reuse the separately
attributed missing-Start recovery components.
An explicit bounded allowlist uses authenticated location selection on Desktop
and Mobile; display paths remain separate from the virtual paths captured by
transfers. Existing singleton settings retain their encoding shape and read
rules when only Start in changes.
The new read route admits supported ordinary data directories while preserving
strict mutation/publication checks and the separate Write/Delete controls.
The [native Files boundary work](https://github.com/fes/fesTerm/issues/938)
retains separately scoped backend and client evidence; Windows backend CI
components do not imply deployed GUI/mobile or combined-release qualification. A pinned
[Linux-to-Mac mounted-volume component](validation/dev-tunnels/macos-noowners-host-client-native-component.json)
passed discovery of a later-mounted APFS/noowners volume, private/shared-folder
preview, exact-hash download and a refused write, with complete cleanup.
Separate in-process components qualify the [source-pinned macOS noowners advisory](validation/dev-tunnels/macos-noowners-files-native-component.json)
and [Linux regular-file reopening with foreign procfs](validation/dev-tunnels/linux-foreign-procfs-native-component.json).
These retain their source attribution. Separate Mac31 lifecycle/advisory-control,
Windows NTFS held-parent/UI-cleanup and corrected Unavailable-presentation
components are accepted at their recorded scopes; named filesystem prerequisites
remain open, without another whole-platform or release claim. New peers can
negotiate read-only link traversal within the explicit allowed union; legacy
operations retain link refusal. Broader Desktop/mobile link workflow
qualification remains open; production HOME access is unchanged. On macOS, the
new allowlist requires the qualified 27.2.1 native containment boundary; older
systems retain the existing singleton behavior.

Mobile background file jobs are accepted at the component scope recorded in
[ADR 0090](docs/adr/0090-mobile-background-transfer-jobs.md): a default-on durable
queue, bounded native time and fresh pinned reconnection. Interrupted downloads
retain a verified private prefix and resume at its durable byte offset; jobs
without such a checkpoint offer an explicit restart. Attributed Android SFTP/HOST
components qualify background transfers, cancellation, folder restoration and
same-stage process-loss recovery. The owner confirmed physical iPhone background
completion on TestFlight 0.17.32 (2611300119), cleanup and lifecycle recovery on
0.17.33 (2611300315), and lock/unlock byte-offset Resume and completion on
0.17.33 (2611300609). Build attribution and remaining wider checks stay in MOB-14;
this does not claim every background client/server combination or older-iOS
OS-granted execution. Official release qualification remains separate.

An owner-authorized [bounded shell grace prototype](docs/adr/0092-bounded-mobile-shell-background-grace.md)
may preserve an already-adopted Dev Tunnel client connection for at most 30 seconds
on iOS when a separate finite runtime request succeeds. Input remains paused;
expiry, lock and authority loss retain exact-session recovery. Physical-device
runtime and resource qualification remain pending under MOB-15. Transfer jobs
provide no shell runtime, and unsupported platforms keep immediate retirement.

The completed [background shell continuity investigation](docs/mobile-background-shell-continuity.md)
recommends keeping transfer runtime scoped to real transfers and retaining
foreground reattachment to the exact durable Dev Tunnels shell. It enables no
new background-shell runtime and makes no indefinite connection promise.

An independent [read-only observation protocol](docs/remote-observation-protocol.md)
adds explicitly approved roots, revision-checked offset reads, bounded native
watches and daemon generation correlation. It never grants transfer writes or
MCP consent; the stacked broker integration requires separate native
per-controller, exact-tab/root approval. Native service qualification remains open.

> [!NOTE]
> **AI authorship:** fesTerm's code, tests, documentation, and first-party
> assets were written entirely by GitHub Copilot under human guidance. The
> human project owner defines the product direction, requirements, priorities,
> acceptance decisions, and release authorization.
> Third-party dependencies, including vendored crates, retain their upstream
> authorship and licenses.

## Status

[Host protocol contracts](docs/host-protocol.md) provide the first ADR 0084
foundation ([#681](https://github.com/fes/fesTerm/issues/681)): bounded typed
messages, protected owner-key authentication and a bounded
dispatcher/paired framed-client core. Stage 2 adds a local
durable session-control backend with real detached daemons and daemon-enforced
temporary leases. Contract types alone confer no creation authority; independent
combined review and native/cloud/vault/service/device gates remain open.
Experimental desktop Profiles also manages public host/session recipe metadata
offline (add/edit/copy/delete and reviewed JSON import/export). A separate
**Review and connect…** action enters foreground protected owner approval;
saving/importing metadata never grants execution approval.
The portable `host_client` executor provides inventory, durable creation and
existing-session attachment with native-vault credentials, bounded transport,
frontend-owned terminal adoption and account fencing. Its original manually
paired owner path is advanced administration and does not qualify normal
account-based remoting. The ordinary provider-authorized server/client and UI
integration has focused regression and controlled native-helper coverage. The
[Windows-client/Linux-server](validation/dev-tunnels/windows-client-linux-0.17.12.json)
and [Linux-client/Windows-server](validation/dev-tunnels/linux-client-windows-native.json)
records cover both creation policies and matched-grid Copilot comparisons.
The [Mac-client/Windows-server creation-ON record](validation/dev-tunnels/mac-client-windows-native.json)
adds named creation, saved exact-generation reconnect and two fresh Copilot pairs.
The [Linux-client/Mac-server creation-OFF record](validation/dev-tunnels/linux-client-mac-native.json)
adds normal host selection, stopped/private-profile refusal, same-generation
reconnection and two fresh Copilot pairs.
The [Mac-client/Linux-server creation-ON record](validation/dev-tunnels/mac-client-linux-native.json)
adds named creation, saved generation-pinned reconnection, two fresh Copilot pairs
and a current-server controlled service check.
The [Mac-client/Linux-server creation-OFF record](validation/dev-tunnels/mac-client-linux-native-off.json)
adds disabled stopped-profile/generic creation, retained-session reconnection
and two fresh Copilot pairs.
A separate [Linux owner lifecycle check](validation/dev-tunnels/linux-owner-post-manager-first-result-0.17.19.json)
qualifies first-result Disable/Enable with the corrected frontend and preserved
sessions; it adds no matrix case or endpoint test.
The [Linux-client/Mac-server creation-ON record](validation/dev-tunnels/linux-client-mac-native-on.json)
adds named creation, saved exact-generation reconnect, stopped-profile Start,
two matched-grid Copilot pairs and direct private-profile refusal.
The [Windows-client/Mac-server creation-ON record](validation/dev-tunnels/windows-client-mac-native-on.json)
and [creation-OFF record](validation/dev-tunnels/windows-client-mac-native-off.json)
add named creation or disabled creation, saved-profile reconnect to the same observed generation,
two matched-grid Copilot/query pairs and separately attributed SDK policy proof.
The OFF record retains its first Mac resource-guard exception and the subsequent
explicit prospective resource policy; it does not relabel that guard as passed.
Separate attributed native components cover the [Mac 20 stopped HOST update and retained-shell I/O](validation/dev-tunnels/mac-owner-stopped-update-0.17.20.json),
the [Windows 20 stopped-service diagnostic and explicit prerequisite restoration](validation/dev-tunnels/windows-client-privacy-0.17.20.json),
and [physical iPhone saved-account reopening](validation/dev-tunnels/ios-saved-account-reopen-0.17.20.json).
They add no full matrix case.
A separate [Linux SFTP native component record](validation/sftp/linux-native-recovery-2026-11-23.json)
qualifies key-file imports, directory/delete and batch-conflict actions, plus an
interrupted-upload restart, inspection, manual deletion and local acknowledgement.
It uses a pinned development build and adds no Dev Tunnels matrix case.
The [Mac-client/Windows-server creation-OFF record](validation/dev-tunnels/mac-client-windows-native-off.json)
completes the desktop matrix with disabled creation, saved retained-session
reconnection, two matched-grid Copilot/query pairs and independent service
policy checks. The attributed Android→Linux [creation-OFF](validation/dev-tunnels/android-client-linux-native-off.json)
and [creation-ON](validation/dev-tunnels/android-client-linux-native-on.json) records add the first two
mobile cases: genuine Gboard input, foreground/saved-profile reconnect, two
matched-grid query/Copilot pairs and separately attributed SDK policy proof.
The [Android→Windows creation-ON record](validation/dev-tunnels/android-client-windows-native-on.json)
adds one current HOST26 Cmd generation, normal foreground/saved AttachOnly
reconnection, four SDK resumes and two matched local/query/Copilot pairs.
Its Android26/HOST26 and genuine local GUI24 producers remain distinct.
The [Android→Windows creation-OFF record](validation/dev-tunnels/android-client-windows-native-off.json)
composes earlier shared/private/stopped policy proof with fresh existing-shell
input, reconnect and matched-grid references under disabled creation.
The Android→Mac [ON](validation/dev-tunnels/android-client-mac-native-on.json) and
[OFF](validation/dev-tunnels/android-client-mac-native-off.json) records add two
pinned functional cases. Their raw reports match; exact Copilot CWD-label/MCP
text equality remains open despite comparable main layout and palette.
The [iOS→Linux creation-OFF record](validation/dev-tunnels/ios-client-linux-native-off.json)
adds the first iOS functional case, with System input, saved same-generation reopen,
visible app-owned keys and two matched-grid query/Copilot pairs.
The [iOS→Windows creation-ON record](validation/dev-tunnels/ios-client-windows-native-on.json)
adds corrected-original checkpoint recovery, same-generation saved reopen and
two matched-grid references. Its two full-background local screenshots remain
private with hashes and provenance; two iOS originals and four raw reports are public.
The [iOS→Windows creation-OFF record](validation/dev-tunnels/ios-client-windows-native-off.json)
adds same-generation System/app-key input, foreground/saved reopen and two fresh
matched-grid references, with the Windows72 SDK policy evidence attributed separately.
The [iOS→Linux creation-ON record](validation/dev-tunnels/ios-client-linux-native-on.json)
adds one creation under policy epoch 93 and two fresh query/CLI comparisons.
It explicitly combines that phase with a later saved AttachOnly reopening under
restored creation-OFF epoch 95 and separately attributed SDK epoch 89 policy proof.
The [iOS→Mac creation-ON record](validation/dev-tunnels/ios-client-mac-native-on.json)
adds one persistent login-shell creation at HOME, saved AttachOnly reopening and
two fresh comparisons. With the local font at its default 14 points, current
body text, the CWD label, MCP wording and tall navigation agree. A later review
of the exact original images corrected the earlier navigation description;
the Android 11-point text differences remain unexplained.
The [iOS→Mac creation-OFF record](validation/dev-tunnels/ios-client-mac-native-off.json)
completes the pinned functional matrix: all twenty-four cases are accepted
(desktop 12/12, Android 6/6, iOS 6/6), with no partial or unstarted cases.
Both current OFF references agree on body text, CWD, MCP wording and navigation.
The earlier ON navigation description was corrected by reviewing its exact
original images. Android 11-point text differences remain unexplained.
This is acceptance of attributed native cohorts, not pixel identity or
qualification of one current combined release. A separate
[iOS/Windows 44×34 record](validation/dev-tunnels/ios-client-windows-44x34/record.json)
qualifies one historical matched pair; it does not establish the current full
workflow case by itself. Explicit
creation keeps its issued action after an uncertain result, with no replacement
create, automatic enrollment or legacy fallback. This is not stage-6 completion.
The opt-in mobile client has a protected native-vault original-action checkpoint:
explicit cold-start review keeps the same UUID/issuance/body, never auto-retries,
and only exact Ended automatically retires settled originals. Separate default-No
local Forget abandons only the selected retry history, never ends a session or
infers absence/replacement consent. Native-vault/device cold-start
acceptance (including Android reserved-reference storage) remains open.
Isolated API35/enforcing/untrusted-app smoke now covers native publication,
Keyguard and the actual Rust→JNI current-app root factory through a debug-only
validation hook. Target36 packaging is not API36 runtime, TEE or full HOST
recovery; fresh source reviews and evidence approval remain required.
At exact `ad219ad7`, the fixed debug-validation case now passes actual API35
native receipt-index/same-root reopen and retained-store local Forget with
synthetic uncertain End originals: **1/0/0, 16.386s**, campaign exit0, enforcing
before/after. The first collector campaign remains exit1/missing-post despite
its native case PASS; the new private collector is not a production fix.
This is not different-namespace proof, HOST/provider recovery, vault-auth/
cold-start/app-lock composition, GUI/default-No/account/privacy/pending consent,
API36 runtime, physical-device, TEE or ADR completion. See the
[exact evidence and limits](docs/adr/0084-host-based-dev-tunnels.md#android-native-indexforget-runtime-evidence).
The normal Desktop `e6e4b8a2` + Android `b05bc1c0` source composition retains
typed local Forget reviews and the native pinned receipt index together.
The earlier `406ca499` qualification/green CI remains attributed to that source;
required CI for this docs-only successor of `ad219ad7` is **UNRUN**.
Earlier isolated native campaigns are not whole-composition execution evidence.
The default headless build now has explicit authenticated
setup/owner approval/run; no listener or permission is enabled merely by
compilation/configuration. Independent combined review and native/cloud/vault/
service/device gates remain open. Desktop first-connect/choice qualification and
mobile UI remain separate work, not supplied by host-local key approval.
Legacy Dev Tunnels behavior is unchanged.
Desktop Settings → Dev Tunnels → Remote access uses a single access switch.
Normal setup, signed host updates and enable/disable compose automatically on
a bounded worker, preserving an existing host's approved On/Off choice, identity,
policies and live shells. Permission edits remain drafts until Apply settings;
required account choice/sign-in stays foreground. Failures expose Retry and
Details rather than requiring diagnostic steps during ordinary setup. An absent
or removed host is never created at startup, and uncertain native mutations
are not replayed. See [ADR 0091](docs/adr/0091-automatic-host-maintenance-and-live-profile-sharing.md)
for the live-profile binding and interrupted-maintenance boundaries. Current
source regressions and signed native qualification are tracked separately;
prior campaigns do not qualify this new automatic composition.
The [signed 0.17.35 native component record](validation/dev-tunnels/host-upgrade-0.17.35-components.json)
records Linux Off cases, Windows corrupt-record refusal and Off upgrade, and
Mac On upgrade plus wide attachment to an original Windows shell. It retains
the first Windows ON Busy failure and Mac export re-enable refusal.
The [signed 0.17.36 component record](validation/dev-tunnels/host-upgrade-0.17.36-components.json)
qualifies the Windows automatic On upgrade and Off/On fix, Mac Off-preserving
upgrade, and a fresh Mac client attachment to the original Windows shell.
The first signed 0.17.37 original-profile re-enable Busy refusal is retained.
The [signed 0.17.38 Mac component](validation/dev-tunnels/host-upgrade-0.17.38-components.json)
qualifies zero-repair On upgrade, first original-profile On/Off/On, reviewed
same-Mac takeover Cancel/Confirm and ordinary reconnect to that original shell.
Owned UI processes closed normally; original daemons remain intentionally live.
Broader pathological upgrade and cross-platform acceptance remain separate.
The default `local-host-settings` feature alone composes this local authority;
`--no-default-features --features experimental-dev-tunnels` retains the
client-safe metadata/fingerprint boundary. Signed-bundle usability and real
native acceptance remain open. Settings explicitly binds an existing private
local daemon session to the current provisioned native-vault host, then
separately switches it; original-operation recovery and exact release preserve
the frontend/PTY. Metadata, a PID or a cached phase never grants authority.
Controlled source/daemon fixtures are not actual-vault or GUI acceptance.
Protected local owner enrollment, compact native-vault anchors, validated forward
recovery and explicit headless-only private-file credentials have fixture
coverage (file mode has weaker whole-store rollback protection and is never a
native failure fallback). Optional owner proof helpers now bind the actual pinned
inner SSH connection/channel and transfer server authority with that exact
stream; independent combined review and native/first-connect acceptance remain open.
An opt-in `host_runtime` now supplies the actual SSH-stream owner handshake and
control/terminal dispatcher composition. Four focused native TCP SSH tests pass
for encrypted request routing, stream-bound proof rejection and bounds.
The qualified session correction and protected lease-backed policy adapter are
integrated. Owned native routes include actual two-daemon SSH input isolation
and persistent detach. The paired runtime supports protected Ensure/Create/end
with the original backend-issued operation; standalone control stays inventory-only.
Independent consumer/native qualification remains pending.
Explicit headless run consumes this source; no native Ready/acceptance is claimed.
The normally composed Desktop/mobile/adoption slice now compiles and passes
focused host tests plus three controlled native takeover/End cases; see the
[attributed results](docs/milestone-progress.md#composing-the-adr-0084-desktop-vertical-slice).
This is not installed-host, actual-vault/provider/device or GUI acceptance.

ADR 0084's [headless lifecycle boundary](docs/headless-host.md) now provides
GUI-free disabled configuration, journal status, bounded pinned-CLI acquisition
and authenticated schema-2 headless/helper staging without execution.
The optional library [same-user native service component](docs/native-host-services.md),
included by the default headless binary, adds receipt-bound control APIs, not
native qualification. Windows admission now implements the owner-approved
Artifact Signing publisher/profile/Microsoft chain and strict native timestamp/
revocation policy; full-controller stop reuses protected revocation and runtime
leases, never destructive task termination. Real Windows acceptance remains open.
Headless `service-status`, `disable`, `cleanup-local`, `recover-cleanup` and
`qualify-package` now expose their supported management boundaries without
claiming endpoint readiness or successful cloud deletion.
Explicit headless setup/owner approval/run composition is implemented in source,
not yet qualified as an installed native host ([#681](https://github.com/fes/fesTerm/issues/681)).
It requires real authenticated release inputs and existing native credentials;
uninstall removes only exact stopped native resources and retains unqualified
cloud deletion as unsuccessful CleanupPending. Explicit authenticated stopped-
version update now journals/reconciles exact old/new native registrations without
reenabling access, regenerating identity/grants or touching persistent daemons.
Signed native switching/compatibility acceptance remains unqualified.
The legacy installer is unchanged.
Explicit [owned-installation migration](docs/owned-installation-migration.md)
adds protected reservation, authenticated current-daemon bind/switch, retained-root
routing, same-operation resume and exact release/rollback without acquiring a
frontend. Older helpers remain deferred and usable. A local switch is not cloud
enable or installed cross-platform migration acceptance.
An opt-in shared library adds foreground native-vault GitHub authentication and
zero-shell in-process cloud provisioning/status. Cloud presence is not Ready;
generation-atomic cloud deletion remains an explicit qualification blocker.

Desktop split-pane composition is available as a staged feature
([#65](https://github.com/fes/fesTerm/issues/65),
[ADR 0078](docs/adr/0078-desktop-split-pane-presentation.md)). The live
two-to-four-pane slice preserves existing session/document ownership and now
includes transient handles, explicit rearrangement and atomic live-view swaps.
Hover handles now default off; explicit rearrangement remains available.
The desktop command palette uses a larger grouped layout with a category sidebar
and a compact category picker in narrow windows.
Named recipes, independent recovery preferences and native qualification remain open.

Synchronized terminal recording is implemented as a proposed desktop and
mobile feature: selected sessions share a timeline and export separate silent
MP4s. Recordings can contain sensitive terminal output; platform-native
recording, export and privacy qualification remains open
([ADR 0077](docs/adr/0077-synchronized-terminal-recording-and-mp4-export.md)).

An [Android port](app/festerm-android/README.md) now hosts the existing iOS
mobile application, with native input, Keystore credentials, document imports,
device authentication and on-device speech adapters. Development APKs build
with the Android SDK/NDK; physical-device and live-service qualification remain
separate from shared tests and emulator evidence (ADR 0073).

The iOS port has started with an isolated [rendering/lifecycle
spike](app/festerm-mobile/README.md), reusing the terminal core and renderer.
The first input surface uses the same terminal-above-persistent-keyboard
layout on iPhone and iPad, with sticky Ctrl/Alt/Shift and a docked terminal-key row.
Long-press/drag sends arrows with a temporary helper and three repeat speeds.
Two-finger pinch scales terminal text within the shared zoom limits.
Affected PRs retain mobile unit/dependency checks, device compilation and
Simulator app builds. Nightly/manual iOS runs collect isolated iPhone/iPad
launch and screenshot evidence without gating desktop PRs.
The default remains an offline development harness. An opt-in `live-ssh`
prototype adds one transient connection with explicit host-key/password UI;
see the [mobile host instructions](app/festerm-mobile/README.md#opt-in-live-ssh-prototype-campaign-422424).
Native/live-service and physical-device feasibility remain pending; mobile
product support is not accepted.

Milestones 0 through 5, M7, and M8 are implemented. M6 remains the open
compatibility acceptance gate because fresh native-window and
reference-application evidence is still incomplete; this is a formal
compatibility certification and is tracked independently of whether 0.1.x
development builds are packaged and released (see
[#50](https://github.com/fes/fesTerm/issues/50)). M9 has configurable bounded
logical scrollback, anchored viewport navigation, primary-screen resize reflow
with selection remapping, read-only disconnected history, clear/reset commands,
and eviction feedback.

The application now provides local PTY, native SSH, and serial sessions;
independent session chips; Launcher, Profiles, and Settings surfaces; command
palette and native macOS menus; focus mode; embedded JetBrains Mono with
automatically downloaded optional terminal fonts
and opt-in ligatures; deterministic UAX #29 grapheme-width allocation with
pinned monochrome/color emoji fallback ([ADR 0026](/fes/fesTerm/blob/main/docs/adr/0026-grapheme-width-and-color-emoji-fallback.md));
autosaved versioned TOML profiles/interface settings; metadata-only workspace
restoration; and native secret-store references for saved SSH passwords and
private keys. Persistent host-key trust is explicit and non-secret.

ADR 0084 now has a shared desktop/mobile [public host recipe metadata
foundation](docs/configuration.md#public-host-recipes-adr-0084-foundation)
under [#681](https://github.com/fes/fesTerm/issues/681). Experimental desktop and
opt-in shared mobile `host-clients` now execute protected foreground inventory,
attachment and explicit Create/Ensure; public recipes never grant trust or
creation permission. Native GUI/vault/cloud/device acceptance remains open;
offline defaults and legacy launch behavior are unchanged.
Mobile also exposes separate exact End confirmation and correlated Close/
Disconnect retirement; uncertain stop intent is not confirmed End or absence.

Explicit [smart selection](docs/gui-design.md#smart-terminal-selection)
highlights sentences, paragraphs or indented blocks from terminal cells before
a separate Copy. The local deterministic baseline conservatively isolates
bordered/gapped row segments; general TUI-layout and native usability
qualification remain open, without a model or network dependency.

SSH uses an in-process `russh` transport with fingerprint-first host
verification, password, in-memory OpenSSH-key, and transient OpenSSH
certificate authentication, remote PTY resize, periodic/on-demand liveness
probes, native wake hooks, and bounded recovery. Plain SSH reconnect always
creates a fresh shell and remains a manual action. Profiles may instead select
a named `tmux` or GNU Screen session; those providers launch without their own
status chrome, inherit the actual first PTY size, and may opt into bounded
automatic recovery. Controlled real-provider reattach evidence remains open in
[#49](https://github.com/fes/fesTerm/issues/49). SSH-agent adapters,
keyboard-interactive/2FA, key-file references, and OpenSSH-config import remain
future work.

Native packaging and signed updates are implemented under
[ADR 0021](docs/adr/0021-cargo-packager-github-releases-distribution.md):
signed/notarized macOS ARM64 DMG, Authenticode-signed Windows x86_64 and ARM64
NSIS installers, Linux x86_64 and ARM64 AppImage and Debian packages, updater
signatures, a protected tag-driven GitHub release workflow, and an explicit
check/download/install UI. Signed production releases are published with
macOS/Windows/Linux artifacts; end-to-end install/upgrade/uninstall and
failure-path evidence
(clean install, verified update, signature-rejection, and interrupted-download
handling across all supported targets) remains tracked in
[#62](https://github.com/fes/fesTerm/issues/62), now scoped to that remaining
evidence rather than to producing the first release itself. Custom terminfo
remains [#27](https://github.com/fes/fesTerm/issues/27).

[Authenticated helper manifests and an offline verifier](docs/host-release-artifacts.md)
reuse the updater trust root for all six standalone helper targets
([#681](https://github.com/fes/fesTerm/issues/681), proposed ADR 0084).
Schema 2 includes the headless CLI; native executable/installer integration,
service switching/rollback and complete legacy migration remain separate gates.
Existing Linux scripts are not upgraded
to publisher authentication by merely publishing these additive manifests.

An optional, fesTerm-owned local session-persistence daemon
(`festerm-sessiond`, [ADR 0025](docs/adr/0025-native-local-session-persistence-daemon.md))
ships alongside the packaged builds but is **experimental**: its ADR remains
`Proposed` pending the remaining cross-platform `CP-11` package/manual
evidence and a local-IPC security review. The earlier Windows native-smoke
failure tracked in [#71](https://github.com/fes/fesTerm/issues/71) is fixed,
but native local session persistence is still not a validated supported
capability until those broader checks complete and the ADR is formally
accepted. On Windows, new daemons execute release-versioned private runtime
copies and the package itself uses an immutable helper name, so
protocol-compatible sessions from 0.2.0 onward do not lock a file a later
installer must replace.

With **Resume unattached local sessions from New Session** enabled, Running
Sessions refreshes native sessiond, tmux and GNU screen inventories in bounded
background work. Reattach targets an existing generation only; a deleted or
recreated session produces an actionable Launcher error instead of a new shell.
Repeatable isolated provider churn is available through
`python3 scripts/check_running_sessions.py` and the optional-validation runners;
native GUI evidence is tracked separately in `docs/manual-validation.md` CP-12.

Desktop packages advertise fesTerm as an optional **Open With** handler for
`.md` and `.markdown`; `festerm --open -- <paths...>` opens the same document
tabs from a command line. Existing document views and unsaved text are preserved.
Linux AppImages require desktop integration to appear in Open With. Native
association lifecycle qualification is tracked in `docs/manual-validation.md`
CP-19; registration never changes the user's default Markdown application.
Markdown Preview also renders `mermaid` fences offline using a native renderer,
with selectable source fallback for unsupported syntax or preview limits;
see [ADR 0050](docs/adr/0050-native-mermaid-preview.md).

Markdown Preview and editor Preview/Split support bounded static local and
inline SVG, plus native HTML links and named anchors. Other HTML stays inert;
SVG cannot fetch external resources or discover system fonts. See the
[viewer design](docs/markdown-viewer-design.md#native-svg-and-html-anchors)
for the supported subset and limits.

## Documentation

- [PowerShell and enterprise development](docs/powershell-enterprise.md) -
  experimental desktop PSRP profiles, structured sessions, enterprise discovery
  and generation-pinned remote sessiond attachment over SSH; not yet a supported corporate
  connection type.

- [Keyboard bindings and routing](docs/keyboard-shortcuts.md) — persistent
  Settings editor, terminal-tool overlap inventory, clipboard provenance and
  bounded opt-in redacted input recording.

- [Agent guide](AGENTS.md) — compact project map, invariants, and validation
  commands for coding agents and contributors.
- [Development handoff](docs/development-handoff.md) — bootstrap, current
  runtime behavior, diagnostics, manual checks, and resuming work.
- [Milestone progress narrative](docs/milestone-progress.md) — concise story
  of the evidence-first process, parallel work, and current sequencing.
- [M6 compatibility checklist](docs/m6-compatibility-checklist.md) — reference
  application scenarios, `TERM` strategy, and regression triage.
- [Configuration foundation](docs/configuration.md) — M8 schema version 1
  profile document, secret boundary, atomic autosave, and restart-only external
  edit behavior.
- [GUI design](docs/gui-design.md) — authoritative interaction model, independent
  session-chip principles, visual hierarchy, and canonical wireframe.
- [GUI SFTP design](docs/sftp-ui-design.md) — split-pane local/remote file
  workflow, transfer safety policy, keyboard model, and interactive mockups.
- [Native Markdown viewer design](docs/markdown-viewer-design.md) — approved
  readability-first scope, resource security, lifecycle, and workflow mockups.
- [Native text editor design](docs/text-editor-design.md) — one open file as one
  shared document, freshness and conflict policy, Save As, and vi bounds.
- [GUI exploration action graph](docs/gui-action-graph.md) — stable state and
  transition IDs with assertions, cancellation, inverse, and checkpoint recovery paths.
- [Validation traceability](validation/README.md) — machine-checked mappings
  from requirements and ADRs through graph edges to automated/manual evidence.
- [Native packaging](packaging/README.md) — platform manifests, update trust,
  and package smoke workflow.
- [Signing and release operations](docs/signing-and-release.md) — native
  signing, notarization, updater keys, publication, and credential rotation.
- [Icon system](docs/icon-system.md) — first-party SVG sources, semantic Rust
  names, accessibility rules, color/state policy, and validation pipeline.
- [Terminal font assets](assets/fonts/) — embedded JetBrains Mono plus pinned
  optional Iosevka Term, JuliaMono, and Maple Mono provenance, licensing,
  checksums, and reproducible selection/ligature policy.
- [UI and platform test plan](docs/ui-test-plan.md) — layered compatibility,
  interaction, rendering, PTY, and platform validation strategy.
- [Manual and usability validation registry](docs/manual-validation.md) — the
  canonical inventory of native, visual, accessibility, and human-use checks
  that cannot yet be treated as ordinary automated acceptance.
- [Project design](DESIGN.md) — product direction, principles, experience,
  priorities, and open questions.
- [System architecture](ARCHITECTURE.md) — proposed crates, dependency
  direction, runtime data flow, rendering boundary, concurrency, and
  invariants.
- [Requirements](REQUIREMENTS.md) — functional, architectural, performance,
  security, diagnostics, and testing requirements.
- [Capability roadmap](ROADMAP.md) — foundation-first milestones and their
  completion criteria.
- [Compatibility plan](COMPATIBILITY.md) — xterm-oriented behavior, feature
  tiers, fixtures, reference applications, PTY/SSH tests, and ligature rules.
- [Standards and implementation notes](docs/standards-and-implementation-notes.md)
  — primary specifications, interoperability guidance, security boundaries,
  and lessons from other terminal implementations.
- [Product positioning](PRODUCT_POSITIONING.md) — terminal landscape notes and
  the selected middle-ground product posture.
- [MCP + JavaScript automation](docs/automation-design.md) — owner-authorized
  staged campaign; default-off observation infrastructure is present, but MCP
  activation, JavaScript and terminal control remain unavailable until their
  platform security gates are qualified.
- [Architecture decision records](docs/adr/) — accepted decisions and their
  rationale.
- [Golden fixture format](tests/fixtures/README.md) — terminal-core fixture
  grammar and regression guidance.
- [Original project outline](OUTLINE.md) — early framing retained for
  historical context.

## Current Direction

- Behavioral compatibility with advanced full-screen terminal applications.
- Cross-platform `egui` front end with a GUI-independent terminal engine.
- First-class local PTY and native in-process SSH session types.
- Human-readable, versioned TOML configuration loaded at startup and explicitly
  autosaved after profile, workspace, trust, credential-reference, and interface
  changes; external file edits are intentionally picked up only after restart.
- Fast interactive behavior, ligature-capable rendering, and privacy-aware
  diagnostics.
- Local-first operation; any future cross-machine portability should remain
  explicit (for example, export/import) rather than requiring an account or
  cloud synchronization service.

## Building

The PowerShell development workspace requires Rust 1.98 or newer (via
[rustup](https://rustup.rs/)) for its native PSRP dependencies. A named
toolchain can be used with `cargo +1.98.0` without changing the global default.

```sh
cargo build --workspace
cargo run -p festerm
```

### Speeding up local builds

The workspace has a large GUI/GPU dependency graph (`eframe`,
`egui`, `wgpu`, `naga`, Windows bindings, SSH dependencies), so cold and
repeated full-validation builds can be slow, especially on native Windows
ARM64. CI already caches Cargo registry/target artifacts via
[`Swatinem/rust-cache`](https://github.com/Swatinem/rust-cache) (see
`.github/workflows/ci.yml`); the following are optional, opt-in techniques for
local development. Neither is required — the repository works fine without
either configured. See [`docs/build-performance.md`](docs/build-performance.md)
for the full record of what has been measured and what remains open.

**Optional `sccache`.** [`sccache`](https://github.com/mozilla/sccache) is a
compiler cache that works across separate Git worktrees of the same
repository (unlike Cargo's own incremental cache, which is keyed to a single
`target` directory). Install it (`cargo install sccache` or your package
manager), then set:

```sh
# any shell that persists env vars for your cargo invocations, e.g. ~/.cargo/config.toml:
[build]
rustc-wrapper = "sccache"
```

or per-invocation via `RUSTC_WRAPPER=sccache cargo build`. `sccache` caches
compiled object code keyed by compiler flags/inputs, so a second worktree
building the same dependency versions reuses the cache even though it has its
own `target` directory. If `sccache` is not installed, Cargo silently ignores
an unset `rustc-wrapper` and behaves exactly as today.

**Optional shared `CARGO_TARGET_DIR`.** Setting `CARGO_TARGET_DIR` to the same
path across multiple worktrees of this repository lets them share compiled
dependency artifacts directly (no wrapper needed), which is effective when
working through feature branches **sequentially** in one worktree at a time:

```sh
export CARGO_TARGET_DIR="$HOME/.cargo-target/festerm"
```

This does **not** eliminate lock contention for concurrent builds: Cargo takes
a file lock on the target directory for the duration of a build, so two
worktrees building against the same shared `CARGO_TARGET_DIR` at the same time
will serialize (`Blocking waiting for file lock on build directory`) rather
than run in parallel — confirmed by testing two simultaneous `cargo check`
invocations against a shared target directory from separate worktrees. Do not
point concurrent build agents/CI jobs at a shared `CARGO_TARGET_DIR` for this
reason; it is only a good fit for one developer working across worktrees one
at a time.
