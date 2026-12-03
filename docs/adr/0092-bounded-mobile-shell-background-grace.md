# ADR 0092: Bounded mobile shell background grace

- **Status:** Owner-authorized prototype; implementation and native qualification in progress
- **Date:** 2026-12-01
- **Supersedes:** Item 27's investigation-only disposition for this bounded prototype

## Decision

An already adopted Dev Tunnel shell may retain its existing client transport
for at most 30 seconds after inactivity, only when a separate finite native
runtime request succeeds. iOS uses a UIKit finite assertion, never a transfer
job, continued-processing request, fake progress or unrelated background mode.
The OS may refuse or expire earlier. A dedicated observer publishes committed
AppLock policy before native lifecycle observers are installed and immediately
after settings commits. Shell grace defaults to zero until that policy is known;
the user's immediate-lock setting prohibits it. Tightening retires a live
episode without waiting for a frame; failed saves or pending authentication
cannot relax its budget. Other existing app-switch lock choices exceed the
30-second cap. Policy relaxation never grants new runtime while inactive. This prototype does not establish App Store
eligibility for idle sockets or promise 30 seconds of runtime.

One inactivity episode covers existing registered shells. Duplicate native and
frame callbacks cannot renew it. Foreground admission epochs, pending discovery,
sign-in, connection attempts and input are retired immediately. Only exact
already-running attachments and their original account lifetimes are retained;
no new shell, authentication or attachment may start in the background.

Input, synchronization and resize are gated at the transport adapter, and pending
frontend resize is discarded. Output remains in the existing bounded queues;
there is no background renderer, extra terminal owner or unbounded drain.
Expiry cancels retained transports without a UI frame. Lock, protected-data loss,
sign-out and explicit Close still retire them. Return to an active unlocked app
checks the original account and live attachment before restoring input. A lost
connection uses existing exact-session recovery without input replay or creation.
Unsupported platforms retain immediate retirement; Android gains no transfer or
foreground-service entitlement through this change.

## Bounded observation

Settings → About exposes the latest two shell-grace observations. Each keeps
only a process-local episode number, the original budget, a finite native
admission result, the first retirement source and elapsed milliseconds, up to
the existing aggregate client limit of process-local attachment numbers, and a
successful-resume bit mask. Omitted members are explicit. A current attachment
number permits comparison after return. These numbers identify one in-process
`HostSession`/worker attachment, not a host, account, daemon generation, portable
recipe, authentication capability or reusable OS socket identifier. Reconnect
constructs a different attachment. Observations disappear on process restart.

UIKit expiration, the local deadline and protected-data loss remain distinct
typed callback sources; a competing later callback cannot relabel the winner.
Policy-zero and no-established-attachment episodes report that no runtime was
requested. The observations retain no session, account lifetime or native task.
Callbacks record atomic enum/numeric facts without formatting, logging, file I/O
or a new worker; existing About presentation formats them only when observed in
the foreground. This adds no runtime, transport or retry authority.

These facts make a future physical check observable, including a callback
recorded before a UI frame. They do not measure CPU, battery, network/wakeups,
prove an OS callback will occur, establish App Store eligibility, or qualify
physical behavior without a device. Existing stderr/Console capture remains a
separate optional observation mechanism; this change adds no persistent log or
background logging thread. Physical MOB-15 remains pending.

## Validation impact

- **Invariants changed:** A finite native grant may defer retirement of an
  established shell transport; foreground authority still ends immediately.
- **GUI/action edges affected:** `MOB-15`; existing lifecycle and remoting
  recovery remain the fallback. No new UI action or permission grant.
- **Automated evidence required:** Native-owner once/late/drop races, rejected
  grants, duplicate inactivity, foreground/expiry/lock races, established-only
  membership, input/resize refusal, original account retention, bounded queues,
  independent transfer ownership and exact-session recovery.
- **Native evidence required:** Physical-device app switch under/over 30 seconds,
  same client channel identity on quick return, earlier OS expiry, lock,
  sign-out/Close and resource behavior. Simulator/source tests cannot establish
  OS-granted runtime. Record these as pending until observed.
- **Coverage superseded:** Immediate shell retirement expectations only when a
  current finite grant actually covers the exact established attachment.

## Alternatives

Immediate cancellation remains the fallback. Transfer runtime is not borrowed;
indefinite background shells and shell replacement are outside this decision.
