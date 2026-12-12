Narrative source for `docs/state-of-the-ui.md`.

This file is hand-edited and is the only prose input to the generated
document. `scripts/build_ui_state_doc.py` reads the section markers below,
emits them in this order, and files each captured screenshot under its
section. Screenshot captions live next to their fixtures in
`app/festerm/src/ui_gallery.rs` so they stay correct when a scenario changes.

To add a section, add a marker here and give the matching `section` id to the
scenarios in the gallery. A screenshot whose section has no marker is a build
error, so captures can never appear in the document unexplained.

<!-- section: overview title: How to read this document -->

This is a finite audited inventory of fesTerm's production-widget surfaces,
intended for design and workflow review rather than as a manual.
It is regenerated, not written by hand: the screenshots come from the real
UI rendered against repository-owned fixture data, so the document cannot
drift from the product without the drift showing up as a changed picture.

Profile identities and document contents here are synthetic. Hosts are
`example.com`/`example.net` subdomains, addresses come from the
documentation-reserved ranges in
RFC 5737, and users are named `devuser`, `builder` and `operator`. Captures use
isolated user directories rather than personal configuration, credentials,
host keys, clipboard content or shell history.

Editor, picker, recording and SFTP gallery path bars use canonical
`review-fixtures` display identities. The tests still perform real isolated
fixture I/O where necessary, but physical checkout, home and temporary-directory
paths are not publication identities. Capture provenance is recorded separately
from the rendered corpus so worktree location does not enter the screenshots.

Coverage includes distinct forms, dialogs, menus, task, validation, refusal
and recovery presentations. Arbitrary content, every scroll offset and all
hover combinations are not separate surfaces. Native/system and genuinely
capability-gated gaps remain explicit below; a nearby screenshot cannot close
them. This inventory does not assert functional correctness or usability
acceptance. It records how the product currently *presents* itself.

Counts describe capture files, not a claim that every route has unique pixels.
Different intents can deliberately converge on the same bounded presentation
(for example refreshing update metadata before Download versus Install).
Equivalent frames retain separate route metadata; duplicate-image auditing
also checks that a supposed error, result or lower-region capture has not
silently remained on its initial screen.

The desktop batch includes intentional identical-image groups; examples include:
`host-recipes-edit` / `host-recipes-edit-resume` both show the existing
ResumeOrCreate default; `save-as-small-ready-narrow` /
`save-as-large-ready-narrow` show the same initial visible directory rows
despite loading 12 versus 5,000 files; and `about-update-refresh-download` /
`about-update-refresh-install` share the production metadata-refresh busy
presentation. These are separate fixture requests, not extra visible surfaces.

The refreshed batch pairs this gallery with the
[per-screenshot entry/exit/source route map](ui-review-route-map.md) and
[mobile catalog](state-of-mobile-ui.md). Machine-readable desktop routes are
in `validation/ui-review-routes.json` and
`app/festerm/src/ui_gallery/experimental-routes.json`. Every published desktop
scene must resolve to an audited route; unknown or uncaptured route IDs fail
document generation. The manifest records image SHA-256, dimensions and capture
provenance, including the dirty source-tree fingerprint. HEAD alone is not the
identity of these test-fixture additions.

Headless evidence cannot show native menu bars, system permissions, browser
sign-in, biometric sheets, device keyboards or provider pickers. Those are
explicitly outside the captured set, not implied by a nearby screenshot.
Protected-capability states that cannot be constructed without changing their
authority contract are documented in the experimental and mobile catalogs.
See the refresh entry in [manual validation](manual-validation.md) for native
capture prerequisites. No visual/usability acceptance is claimed here.

Headless captures use the production blue-graphite dark visuals on the actual
rendering context, including built-in controls and popup frames. They retain
each scenario's fonts, viewport and crop; isolated widget pictures are not
full-window/native-desktop evidence. Editor and picker file contents are
synthetic, and their displayed absolute paths use canonical `review-fixtures`
identities that are independent of the isolated physical fixture location.

<!-- section: new-session title: Starting a session -->

The New Session tab is the application's front door, and it answers three
different questions at once: what kinds of session can I start, what have I
saved, and what is already running that I could rejoin.

Launch cards across the top cover local shell, SSH, experimental Dev Tunnel,
SFTP, serial and Markdown. Below them the view splits: saved profiles on the
left with search and sort, running sessions on the right grouped by the
provider that owns them. That right-hand panel is the part that distinguishes
fesTerm from a plain terminal: native `festerm-sessiond` sessions, tmux and
screen are listed side by side under one Reattach affordance, so reattaching
does not require knowing which multiplexer produced the session.

The compact variant exists because the launch cards are the least valuable
part of the view once a user has profiles. It shrinks the cards so the
profile and running-session panels start higher, while keeping the card
descriptions.

<!-- section: connection-forms title: Connecting -->

Each transport has its own form, and they share a deliberate shape: the
minimum needed to connect is visible immediately, and everything else is
behind *Advanced settings*. The SSH form separates that minimum into a
**Connection** section and an **Authentication** section (password,
private-key or certificate), with the durable-session toggle on its own band
beneath them; only port forwards remain folded away. Connection shows the
destination in one of two notations -- a single squashed `user@host:port`
field, or separate Username, Host and Port fields -- with a toggle on the
section heading that switches between them and carries the value across. The
squashed form is the fast path and the default, and the separate fields are
the legible alternative; showing both at once, as an earlier pass did, only
left the reader wondering which one the connection would actually use. The
Profiles editor for SSH and SFTP profiles renders this same pane, so a saved
profile opens with its destination already composed in the squashed field.
A first-time SSH connection therefore needs a username and a host, and
nothing else is in the way.

Two details worth noticing in review. Saving a password requires a saved
profile, and the form says so at the point of decision rather than failing
later. And the durable-session toggle explains what it will do — attach to a
named remote tmux or screen session, creating it when needed — because the
difference between a durable and an ordinary remote session is otherwise
invisible until something disconnects.

<!-- section: terminal-sessions title: Working in a session -->

A connected session is the point of the product, and the terminal surface is
deliberately the least decorated thing in it: no gutter, no persistent
sidebar, no ornament competing with the program's own output. Chrome gets out
of the way once a session is live.

The captures here show the same surface serving different kinds of work — an
interactive remote shell, the line-oriented `sftp` client, and the local
context menus over selected text and a detected path. The `sftp` capture is
worth including precisely because fesTerm also ships a graphical SFTP
workspace: the command-line client remains available and unmodified, and
choosing the GUI is a preference rather than a replacement. Users with muscle
memory for `get` and `put` keep it.

The context-menu pair makes two ownership boundaries visible. Copy and Paste
are local terminal actions rather than bytes sent to the remote program. A
detected path is frozen when the menu opens, then handed to application policy
for **Open in editor** while **Copy path** preserves its exact spelling.

<!-- section: sftp-workspace title: The SFTP workspace -->

The graphical SFTP workspace is a two-pane browser: local on the left, remote
on the right, with the transfer direction made explicit by the two buttons
between them rather than implied by drag direction alone.

Several choices here are worth review. Each pane carries its own breadcrumb,
filter box and sort state, so the two sides are navigated independently. Each
pane's footer reports item count, selection count and selected size, which is
the information needed immediately before a transfer. The local pane is
labelled *This computer* and the remote pane carries the account and host it
is actually connected to, because the single most costly mistake in a file
manager is acting on the wrong side.

The pane order is configurable in Settings, for users who think of the remote
side as the primary one.

<!-- section: markdown title: Markdown workspaces -->

Markdown is a first-class surface rather than a preview pane, which follows
from where these files usually live: a README or runbook on the far end of an
SSH connection, reached over SFTP. Opening one should not require copying it
locally, and the header here shows a document opened directly from a remote
path.

Preview and Source are peers rather than a mode and its escape hatch, and the
outline is a navigation control — selecting a heading moves the document and
the outline tracks position. For a runbook consulted while something is
broken, that navigation matters more than the rendering does.

<!-- section: editor title: Editing text -->

The editor exists because reading a remote runbook almost always turns into
changing one, and the alternative was leaving fesTerm for something else. Its
organising rule is that one open file is one document: every view of it shares
the same text, the same undo history and the same saved-or-not state, so two
windows on one file cannot disagree about what it contains.

That rule is what the first captures are about. The banner, the tab chip and
the status band are three reports of a single fact, and the chip states are
distinguishable by shape before they are distinguishable by colour. When the
file changes underneath an open document, the editor says so and then offers
Compare rather than asking anyone to choose blind; closing the last view of
unsaved text asks first, and names the file it is asking about.

Editing conveniences are per view, not per file. Line numbers, a fixed column
width, vi keys and syntax colour belong to the view they are switched on in —
another window on the same document keeps its own — while Find, replace and
the vi command area share one regular-expression dialect so there is nothing
to relearn between them. When vi keys are on, the view says which mode it is
in above the text as well as in the status bar, because a letter that has
quietly become a command is the worst kind of surprise.

Markdown is handled as a mode of the same tab rather than a separate viewer.
A Markdown file lands in Preview, reading as the finished thing, with the
mode control above it as the way to the source and Split showing both at
once. Source is coloured by role — keyword, string, type, comment — from the
same palette the preview's fenced code uses, so the two halves of a split view
agree about what a string looks like. Colour is a reading aid and nothing
more: it never carries meaning that the text does not already state, and when
a file is too large to parse within budget the editor says the colour is
missing and why.

<!-- section: diagnostics title: Session diagnostics -->

The Session Inspector answers "what exactly am I connected to, and how?" — a
question that becomes urgent precisely when something is wrong and least
convenient to answer by reading scrollback.

It opens beside the session rather than over it, so the terminal stays visible
and readable while the facts are consulted. Content is grouped by what is
being asserted: session identity and grid geometry, the connection's
destination, username and transport, and trust — the key fingerprint and
whether verification is pending or settled. Grouping trust separately is
deliberate, since it is the part a user may need to compare against an
out-of-band source.

The second capture shows a durable multiplexer-backed session, where the facts
on offer differ: what matters is the multiplexer and the session name it can
be rejoined by.

<!-- section: chips title: Session chips -->

Chips are the persistent record of what is open. Each carries a status dot, a
name, and — in the verbose form — a second line of detail: the host for a
remote session, the multiplexer for a durable one, the file type for a
document. Only the active chip shows a close control, so a row of chips
presents one destructive affordance rather than one per session.

Unread background-session output uses a static dot inside a circle, in the
connection color, at both densities. It does not pulse or schedule animation
frames; activating the session clears it. There is no unread-output setting.

The two captures are the same five sessions under the two settings, which is
the only useful way to view this choice. Verbose chips carry the second line;
compact chips drop it and shrink to roughly half the height. The trade is
worth judging directly from the pair: the second line is what distinguishes
two sessions with similar names on different hosts, and it is also the thing
you stop reading once you know which chip is which.

Note what compact mode does *not* do — it does not abbreviate names, and it
does not drop the status dot. Reconnecting and healthy sessions stay
distinguishable at both densities.

The third capture shows the one piece of news this band ever volunteers: when
a background check finds a newer release, the trailing **More actions**
control grows a single accent dot. It is deliberately the quietest possible
notice — no dialog, no toast, no count — and it points at About, which is
where the download and install controls already live. Once the user has been
there, the dot is gone for that version.

<!-- section: settings title: Settings -->

Settings is a single scrolling column of cards ordered by how often each is
reached for: Terminal, Startup & sessions, Window & tabs, Files & documents,
Dev Tunnels, Recording, Automation (Beta), Updates & privacy and finally
**Reset all settings…**. The two largest or most specialised groups —
Keyboard shortcuts and Remote access — are drill-in rows that open a sub-page
inside the same Settings tab, as is the live Automation activity; Back or
Escape returns to the row that opened it. Preferences that ship on (workspace
restore, the compact New Session layout, resuming unattached sessions) say
"On by default", and the reset confirmation lists exactly what it restores
and what it leaves alone. Every row carries a one-line explanation of what the setting
actually does, on the principle that a preference nobody can predict the
effect of is worse than no preference.

The cards are uniform width and the page owns the only scrollbar. This
matters more than it sounds: an earlier revision nested a scroll area inside
the page, which left the keyboard list showing three of thirty-five rows
inside a page that also scrolled.

<!-- section: keyboard title: Keyboard shortcuts -->

The keyboard editor is the most information-dense surface in the product and
had the most iteration, so it is worth reviewing closely.

Actions are grouped by the scope they apply in — global, terminal, Markdown,
document — because scope is what determines whether a chord reaches fesTerm
or the terminal underneath. Each action carries a one-line description, and
search matches both the title and that description. The *Show* filter narrows
to a single scope, or to just the customized or just the unbound actions.

Chords render as keycaps in columns anchored on the **right**, so the key
itself always lands in the same column and each chord stays contiguous. The
alternative — one fixed column per modifier — forces every row to reserve
space for modifiers it does not use and splits short chords across a gap. The
reasoning is the same as right-aligning numbers.

Selecting an action expands its editor inline beneath its own row, and
clicking the row again closes it. A binding is assigned by pressing
**Record shortcut** and then pressing the combination; capture takes the frame's
key events before the shortcut dispatcher sees them, so binding a shortcut
does not also fire it. Recorded modifiers are normalised to the portable
`Primary` spelling, which is Command on macOS and Ctrl elsewhere, so a chord
captured on one platform still validates on another.

Both resets are always present and disabled — with an explanation on hover —
when they would do nothing. This deliberately departs from the house rule
that a reset appears only for a non-default value, because applied literally
that rule answered "is there a way to undo this?" with silence.

<!-- section: profiles title: Profiles -->

Profiles are the saved form of everything the connection forms can express,
and the editor is per-transport for the same reason the forms are: a serial
adapter and an SSH bastion have almost nothing in common to configure.

The review question here is less about the individual fields than about the
round trip — whether what a user builds in a connection form can be saved
without re-entering it, and whether a saved profile makes clear what it will
do before it is launched.

<!-- section: dev-tunnels title: Dev Tunnel hosts -->

Opening Dev Tunnel from New Session enters Find & Connect and starts discovery
for the selected GitHub account when signed in. An explicit refresh can fail
while leaving the last-listed hosts available; an expired sign-in offers a
separate recovery action. The legacy single-session form remains under
Advanced. The profile editor pairs a host with an existing session or a name
to create on first connect. Computer-level Remote access remains a separate
opt-in; requesting access is not a readiness claim.

The captures use synthetic accounts and hosts and render offline. They do not
sign in, contact the tunnel service or advertise anything.

<!-- section: desktop-panes title: Desktop pane groups -->

The real application presents combined views, focused-member details, layout
choices, hover handles, explicit rearrangement and revision-bound movement.
These fixtures preserve each member's identity and use synthetic transports;
they do not start local shells or establish native drag/focus qualification.

<!-- section: workflow-surfaces title: Authentication, recovery and secondary workflows -->

These captures add the surrounding paths that a happy-path gallery misses:
unknown/changed keys, fresh/restored authentication, startup and retained-history
states, terminal Find and bounded copy, file-drop and application close/update
confirmations, forwarding, profile operations, SFTP failures/transfers/collision
choices and editor save/source/conflict failures. Captions describe the exact
state trigger and user route. Synthetic typed events and test-only model factories
render production widgets without opening transports or submitting actions.

The profile-delete capture intentionally preserves a current implementation
limitation: it has no local Cancel control. The route map names the global
Open Profiles escape rather than inventing a button that is not present.

<!-- section: experimental-surfaces title: Experimental, hosting, recording and automation surfaces -->

HOST recipes, host review/inventory, legacy Dev Tunnels, local-host ownership
and cleanup, Remote access settings, PowerShell, recording and local
automation use their actual production renderers with inert synthetic state.
Enterprise discovery is an internal implemented surface whose product entry
points are intentionally hidden; its screenshots do not advertise a released
workflow.

No vault approval, cloud account, device sign-in, persistent host, protected
original or privileged grant is implied by a screenshot. The experimental
route catalog lists genuine capability/native prerequisites separately from
rendered states. Takeover and termination examples show the real confirmation
widgets without creating a reviewed operation; successful native takeover,
terminal adoption, exact-session sharing and provider cleanup still require
the corresponding native evidence. Capture never dispatches these actions.

<!-- section: surface-probes title: Menus, safety and file-dialog states -->

The bounded non-terminal probe catalog complements the original 48 gallery
scenarios with production About/licenses/updater states, expanded chrome and
chip menus, terminal selection/link/path/history menus, representative close
and paste safeguards, and Open File/Save As sheets. Each has a normal root
and a `360 × 516` narrow counterpart. These are full-root themed captures, not
hand-drawn modal substitutes or native-window acceptance.

Two additional gallery-only command-palette views support the coordinated
style review, using the real application-owned commands and initial search
focus. They do not add palette timing claims to the bounded performance batch.

Another 23 gallery-only examples support before/after geometry review at
`752 × 516`, `360 × 516` and selected `360 × 240` roots. They combine
licenses with a synthetic ready updater, long palette identity/path/shortcut,
deep ready/error picker paths, `NOTES.md` overwrite, long live-close identity,
the maximum bounded paste preview, dirty-close actions and applicable overflow
controls. Optional manifest geometry records root bounds, actions and focus;
missing/clipped controls remain observations, not successful acceptance.
Published captures use stable `review-fixtures` display identities and
manifest metadata independent of the physical checkout. Pre-style and
candidate captures in an opt-in owned comparison still retain identical
physical fixture identities for provenance; that mode is evidence output, not
the public synthetic gallery, and its paths require publication review.
The existing capture test can select only these 23 examples with
`FESTERM_UI_GALLERY_SCENES=style-review`, or exact comma-delimited scene IDs,
into a fresh evidence directory. Curated before/after geometry iteration
does not require full-gallery generation.
Default public fixture paths are canonical and do not disclose the compiled
worktree. Matching scene names alone still cannot qualify a cross-worktree
comparison. An opt-in owned physical-root/run/phase mode can bind sequential
baseline/candidate captures to the same real I/O paths, retaining actual tasks
and document freshness.
Its ownership/input/phase/targeted-cleanup tests and the exact 23-state
`style-pair-20261001-1700` sequential capture completed with production-f0
widgets before and candidate `daf9796` after, using the same real Q-drive paths,
input contents/mtimes, CPU/DX12 adapter and 1.0 pixels-per-point. This qualifies
that retained input identity and drawing provenance, not complete style
acceptance: actual short Save As drawing escapes the sheet, while deep narrow
Open File breadcrumbs occupy the initial ready/error viewport. Missing or
clipped actions are still not passes. The completed phase is immutable and its
inventoried inputs were cleaned only by successful completion; further source
iterations require a fresh uniformly matched pair. Public captions and
metadata use synthetic paths; the retained owned-pair evidence records its
actual paths and mode separately. See the
[owned comparison contract](../validation/windows-warp/README.md).

Source follow-up pins Save As filename/notice/actions and enforces inherited
nested-panel clipping before child paint and pointer registration; the
paint-only workaround was superseded. Initial modal-owned Save As fields/actions
pass at all three roots/both densities. It bounds Open File breadcrumbs to a horizontally
scrollable row retaining all exact ancestor targets and full hover identities.
New tests prove clipped row/action pointer refusal and safe navigation.
Open File now reserves Cancel and the error/list viewport; initial path/filter
pointer focus, error paint and modal-owned actions pass at all three roots/both
densities, with terminal focus restored after cancellation. The Save response
has an explicit ID on the filename's modal layer. A fresh uniformly matched
pair must still qualify subsequent drawing; the
completed `daf9796` pair is neither relabeled nor promoted.

The fresh `style-pair-20261002-r2` pair then qualified corrected `426c458`'s
bounded geometry/action slice through exact physical file SHA/mtime/kind parity
and inspection of all 23 AFTER images at 752×516, 360×516 and five 360×240
states. Observed off-root sheets/actions became zero; initial principal fields
and actions remain visible, with compact body rows/navigation/disclosures
scrollable. About-short's update action, null overflow areas and collapsed
palette/update-announcement states are not promoted. Native/usability,
performance and anonymous-origin claims remain excluded, and the original
48 PNGs/failed first pair are unchanged.

Directory examples use owned synthetic files and the actual background listing
tasks. A ready entry or the actual task error must be verified at a usable root
before capture; the style examples then resize without navigation or reload.
Loading is not silently accepted as a small/large/error example. Updater
examples use existing in-process test controllers and never check a live
endpoint or install a package. A fake session records input rather than
starting a shell or reaching a host.

The reusable [surface matrix](../validation/windows-warp/surface-matrix.json)
retains all 33 audited families and 163 unique GUI references. It explicitly
leaves remaining variants and native prerequisites unqualified. First UI
calls, preparation/worker wait, warmup and steady forced frames are distinct
from real user input, idle scheduling, cold process startup and presentation.
The bounded 52-scene performance batch and the full 125-scene gallery remain
unexecuted here; the named 23-state pair does not qualify sibling states,
performance, hardware, native UI or usability. Its retained captions and
manifests are drawing evidence, with the visual blockers above, rather than a
blanket catalog acceptance.
