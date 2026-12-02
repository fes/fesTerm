# Bounded background shell continuity investigation

Item 27 of [the work queue](https://github.com/fes/fesTerm/issues/778) originally
completed as an investigation. The owner subsequently authorized the bounded
30-second prototype in [ADR0092](adr/0092-bounded-mobile-shell-background-grace.md).
It follows item26 background transfers and retains their separate ownership.

## Recommendation

Keep supported foreground reattachment to the exact Dev Tunnels session. Keep
transfer background time scoped to real transfers. Do not start fake transfers,
borrow their grants for interactive shells, or advertise indefinite background
connections. Plain SSH reconnects as a new connection; preserving shell state
requires an independently configured server-side multiplexer or equivalent.

The legacy parked tunnel route might retain its socket briefly, but background
socket survival has not been measured here. Ordinary plain SSH retires on native suspension even when a real transfer keeps the
process running. Ordinary HOST may use only its separately granted finite grace
under ADR0092.
Legacy parking is best-effort transport behavior, not a background-runtime
entitlement or permission to send shell input. Preserve the current native
privacy cuts, account checks, and explicit session binding.

## Platform findings

Apple describes BGContinuedProcessingTask as completing a job started while the
app is foregrounded, with real progress, cancellation and completion. A finite
UIKit assertion allows critical work already in progress to finish. Neither
documents an idle interactive socket as an eligible ongoing task. App Review
Guidelines section 2.5.4 also requires background services to serve their intended
purpose. These APIs do not establish eligibility for idle or indefinite background
shells. ADR0092 separately authorizes only a bounded prototype, with native and
platform-policy acceptance still open.

Sources: [Apple continued processing](https://developer.apple.com/documentation/BackgroundTasks/performing-long-running-tasks-on-ios-and-ipados),
[finite background time](https://developer.apple.com/documentation/uikit/extending-your-app-s-background-execution-time),
and [App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/#software-requirements).

Android dataSync services and user-initiated data-transfer jobs serve data work.
The shortService type has a roughly three-minute limit and is for critical work
that cannot be deferred; its duration alone does not make it an idle-shell
mechanism. A separately declared, explicitly user-visible specialUse foreground
service is a possible future Android-only inquiry, subject to its actual purpose
and Google Play review. It is not approval or an implemented capability. On Android 13 and later, users
can stop foreground-service apps through Android Task Manager.

Sources: [Android service types](https://developer.android.com/develop/background-work/services/fgs/service-types),
[user-initiated transfers](https://developer.android.com/develop/background-work/background-tasks/uidt),
and [user-initiated stop](https://developer.android.com/develop/background-work/services/fgs/handle-user-stopping).

## Existing observations and their limits

The [Android/Linux ON record](../validation/dev-tunnels/android-client-linux-native-on.json)
is an API 37 emulator/client 0.17.24 and signed Linux HOST 0.17.24 component. Home
recorded a disconnected attachment at writer epoch 3; foreground return reattached
at epoch 4 to the same tab and server generation with create-if-missing false. It demonstrates shell survival
and reattachment, not preservation of one client socket in the background.

The [iOS/macOS OFF record](../validation/dev-tunnels/ios-client-mac-native-off.json)
is Simulator/client 0.17.26 against signed macOS HOST 0.17.26. It reopened the
exact captured generation through AttachOnly with creation disabled; no Create,
Ensure or End was sent. This is recovery evidence, not physical-iPhone background
transport continuity. The owner-confirmed physical iPhone
[0.17.33 (2611300609) transfer result](../validation/dev-tunnels/mobile-background-host-native-components.json)
qualifies file recovery only. No new physical shell or battery observations
were collected for this investigation.

The baseline mobile shell path cancels ordinary HOST connections and stops plain
SSH on native suspension; ADR0092 adds only the explicitly bounded exception. Legacy tunnel parking uses a foreground liveness check.
HOST recovery checks current foreground/unlock and exact target/binding, attaches
only to the original session, and does not carry pending input or resize across
connections. Existing native observations support preserving this behavior.

## Disposition and any future prototype

The investigation is complete. The subsequently authorized iOS prototype may
request one separate finite UIKit assertion for an existing adopted HOST shell,
capped at 30 seconds and earlier system expiry. Foreground work/input still
retires immediately. Unsupported platforms retain immediate retirement. Native
MOB-15 qualification and platform eligibility remain open; no physical result
or general idle-socket entitlement is inferred from implementation.
A future Android specialUse prototype needs a separate product decision and
platform eligibility review. It is not an unfinished item 26 implementation.

Before accepting such a feature, measure client socket/channel identity
separately from server daemon PID, generation and writer epoch. Compare real
transfer and no-transfer cases on physical devices; cover app switching, lock,
network changes, expiry, Stop/Cancel and process loss. Measure CPU, network/radio
traffic, battery, wakeups and bounded buffers. Foreground return must preserve
current account/trust/privacy checks, exact-session reattachment and no input
replay or replacement shell. Simulator, compilation and server-generation
survival do not establish background connection continuity.
