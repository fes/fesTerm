# fesTerm for Android

The Android port runs the **same Rust mobile application as iOS**: profiles,
multi-session tabs, terminal rendering, SSH/SFTP, Dev Tunnels, custom keyboards,
documents/Markdown and app-lock policy. Android-native services live in the
small `FestermActivity`/JNI boundary, not a parallel UI implementation.
See [ADR 0073](../../docs/adr/0073-android-shared-mobile-host.md).

## Build and run

Use macOS or Linux, Python 3.11+, JDK 17, current stable Rust and the Android
command-line tools. Set `JAVA_HOME` and `ANDROID_HOME`; put Java, `sdkmanager`,
`adb` and rustup's `cargo` on `PATH`.

```sh
rustup target add aarch64-linux-android x86_64-linux-android
sdkmanager "platform-tools" "platforms;android-36" "build-tools;36.0.0" "ndk;27.2.12479018"
python3 scripts/build-android.py
python3 scripts/build-android.py --host-clients
python3 scripts/build-android.py --install --serial emulator-5580
```

Run commands from the repository root. The APK is
`target/android/arm64-v8a/live/fesTerm.apk`; its adjacent receipt records the
source revision, dirty state, ABI, tool versions, signing mode and APK hash.
`--abi x86_64` supports Intel emulators; `--offline` builds just the offline
fixture. `--release` optimizes Rust but **still uses development signing**.
`--host-clients` selects the shared host-oriented Dev Tunnels client, including
live SSH, and writes `target/android/<abi>/host-clients/fesTerm.apk`. Its receipt
records `prototype_mode`, selected `cargo_features` and whether Cargo defaults
were enabled. This mode cannot be combined with `--offline`; the ordinary build
continues to select the legacy live SSH client. Packaging is not native provider,
Keystore, emulator or physical-device acceptance (`MOB-06`, ADR 0073).
Both ABIs target Android 10/API 29 or later, target API 36, and use 16-KiB
native alignment. The SDK-only packager needs neither Gradle nor cargo-apk.
JVM TLS dependencies are version-pinned and checksum-verified, including
cached downloads; no host system CA file is copied into the application.
CI shares only `target/android-dependencies`, keyed by the exact public pin
manifest. Restored entries must be regular non-symlink files within the existing 8-MiB
bound before opening. Every reuse still checks the pinned checksum and Cargo verifier version;
a mismatched cache fails rather than being trusted or silently replaced.

Dependency HTTP 429 responses follow the
[Retry-After guidance](https://www.rfc-editor.org/rfc/rfc6585#section-4), including
[seconds or HTTP dates](https://www.rfc-editor.org/rfc/rfc9110#section-10.2.3).
Four attempts share a 300-second monotonic admission/result budget. Server delays
that cannot fit are refused, never shortened; missing or malformed hints use
the existing 5/10/20-second backoff. Requests use a socket timeout of at most
60 seconds, narrowed to the remaining budget, and late bodies are rejected.
This is not a preemptive wall-clock timer for a continuously trickling response.
Authentication/missing-artifact errors still fail immediately. Retry/CLI summaries
retain only status or a finite network class, never URLs, headers or provider text.
Mock tests establish this policy, not the provider or Retry-After behind a
historical CI failure.
For the separately signed Play App Bundle and console submission process, see
[mobile signing and release](../../docs/mobile-signing-and-release.md#play-internal-testing-bundle-preparation).

For a dedicated emulator, install a matching system image and create an AVD
with `avdmanager`. ARM Macs need an ARM64 image; Linux CI needs x86_64.
Pass the serial explicitly. Do not use a personal device for integration
smoke: it writes fixture secrets/clipboard and changes the app's UI.

```sh
python3 scripts/smoke-android.py --serial emulator-5580
# Optional aggregate runner, after preparing the dedicated emulator:
FESTERM_RUN_OPTIONAL_VALIDATION=1 FESTERM_ANDROID_EMULATOR_SERIAL=emulator-5580 \
  scripts/run-optional-validation.sh
```

## Native behavior and parity boundaries

| Capability | Android behavior |
| --- | --- |
| Layout and terminals | Shared iOS design tokens, responsive phone/tablet layout and terminal engine; measured system/keyboard insets; GLES rendering. |
| Input | Exclusive native `InputConnection` for forms/system keyboard; shared custom keyboards and hardware-key routing. While an app-owned keyboard is selected the system keyboard stays hidden but the same text-aware client remains for hardware and field-targeted input. Stale field callbacks and bounded-queue overflow are refused. |
| Profiles and credentials | App-private metadata; encrypted credentials authenticated per reference using a non-exportable Android Keystore key. Backup is disabled. Missing/invalid keys do not produce plaintext fallbacks. |
| SSH, SFTP and Dev Tunnels | Existing native Rust protocols, trust prompts, persistence and recovery policy; no local shell or CLI dependency. Plain SSH is retired on suspension, as on iOS. Opted-in file jobs use a bounded dataSync foreground service; native runtime qualification remains pending (ADR 0090). |
| Documents | **Open or import** reopens a saved private copy or imports through Android's picker, preserving a sanitized name/type. Saving never overwrites the provider original. Private copies use shared revision/conflict and writer-admission policy. The saved-copy chooser is bounded to 200 directory entries. |
| App lock | Android device security/biometrics through request-bound prompts, so a late reply or stale cancellation never affects a newer prompt; "Use device passcode" is credential-only on Android 11+ (Android 10 shows the combined prompt). Shared grace policy, native privacy cover and secure-window screenshot protection. |
| Dictation | On-device recognizer only, Android 12+ when a local model is available; bounded capture/review with no network fallback. The level meter follows the recognizer's own estimate rather than measured samples. |

Uninstalling removes profiles, imported documents and credentials. This port
does not claim provider in-place editing, continuous background connectivity,
Play Store readiness, physical-device qualification, TalkBack parity or
universal local speech availability. System keyboard and biometric UI naturally
follow Android rather than copying Apple controls. Qualification is tracked
separately in [manual validation](../../docs/manual-validation.md#android-shared-mobile-port-adr-0073).

Protected HOST originals use the native-current-app pinned receipt capability,
not profile-path authority. Native reserved creation serializes the namespace
and never replaces base/backup/staging material. A durable reservation marker
fences exclusive base creation until the full encrypted base and its directory
are synced; marker removal/final sync precede acknowledgement. No hard link or
replace-capable rename is used. Interrupted material refuses reads/updates/
deletes and requires explicit reconciliation, not an empty-store reset.
Host-only namespace regressions need an existing JDK (no Android SDK):

```sh
python3 -m unittest scripts.tests.test_android_native_secrets -v
```

The earlier `e462c59b` publisher is reliability-blocked by Android SELinux's
hard-link denial and must not be consumed. Corrected source requires actual
Android SELinux/JNI/Keystore/device smoke before consumption; host tests and
compilation do not clear that gate. Corrected `d89fc146` passes five Python tests including 35 JVM cases, and
production Java plus smoke compile against existing API35 with frozen inputs.
No actual native execution is implied. Earlier frozen Rust qualification checks
Android Rust with existing NDK27; canonical unchanged inputs carry it without
a Cargo rerun. Configured API 36 APK packaging and actual
native smoke remain required: API 36 `android.jar`/`aapt2` are absent, and no SDK
was installed. Incomplete receipt anchors and retained-original exhaustion are
not repaired by this increment.

## Accessibility

TalkBack and UI automation see the shared egui tree through
`accesskit_android`, hosted on an input-free view attached at the window origin
(ADR 0075). Run the shared Maestro flows with
`scripts/run-mobile-ui-flows.py --platform android --device <emulator>`.
Explore-by-touch is not yet supported: hover events reach `NativeActivity`'s
input queue, not the host view.

## Troubleshooting

- Black/slow emulator rendering: the host intentionally uses GLES rather than
  Vulkan; ensure the emulator's GLES renderer is available.
- Hidden keyboard with an emulator hardware keyboard: enable “Show virtual
  keyboard” in Android settings. Do not remove the Android-only `external-ime`
  integration feature: winit's competing IME controller otherwise hides it.
- Missing credentials after device restore or key invalidation: re-enter/import
  them; ciphertext is deliberately device-bound and excluded from backup.
- APK signature mismatch: another checkout may have a different development
  key. Do not uninstall a valuable installation just to bypass the mismatch.
- Store publication: the Android Play release workflow builds an unsigned AAB
  without secrets, then signs it in a separate protected job. The first upload
  is manual; subsequent Internal-track API uploads require explicit opt-in
  (ADR 0083). Store listing, Data safety and native acceptance (`PLAY-01`)
  remain manual. The development keystore must never be committed or used as
  a release key; the signer refuses it.

Hidden/custom keyboard modes (`0`, `2`, `4`) exclude the app window as a system
IME target with `FLAG_ALT_FOCUSABLE_IM`; native/system modes (`1`, `3`) clear it
before showing the system keyboard. Initial Hidden mode follows the same rule.
Window focus, secure-window flags and existing input-owner guards are preserved;
no OS keyboard preference or permission changes. A one-shot hide alone cannot
prevent a later Gboard show over the custom keys.

System-keyboard transitions request API 30+ IME insets control and one posted
`showSoftInput` (also the API 29 path), guarded by the current mode/field, focus,
foreground lifecycle and uncovered content. A focus gain may apply the current
system-keyboard intent; equal-mode frames never retry it. Hidden/custom and
privacy-covered transitions cancel pending insets visibility and hide the IME.
Native switching and actual form usability still require emulator/device proof.

Java-dispatched ordinary keys and IME commits share the guarded JNI queue;
NativeActivity can handle actual keys before Activity dispatch. `PlatformSmoke`
checks Java/JNI ownership, exactly-once emission, masking, stale/covered rejection
and actual window-flag transitions. These checks do not establish actual ADB order.
Native acceptance must verify single-call `clear`, `python3` and repeated/long
public text, exactly one visible keyboard through custom/system/form switching
and hardware input/restart, Unicode composition, modifiers and focus changes.
Connection-null/restart ordering and uninterrupted actual-field composition remain
native checks (ADR 0073, MOB-02/MOB-06); no all-ingress success is inferred from
host compilation or window flags alone.

The current keyboard correction routes plain hardware edits at the owned view's
pre-IME boundary; Shift/Ctrl/Alt-modified keys retain native dispatch. This does
not unify the native and Java/JNI input lanes. Redundant InputConnection creation does not retire a served
editor; explicit context changes retire its epoch, and closing one wrapper
cannot finish a newer composition. Terminal EditorInfo exposes no local document
or cursor snapshot; form fields retain their rich/secure contracts. The shared
mobile input gate accepts unfocused terminal edits only on the eligible terminal
surface, and batches one pump into bounded, attachment-fenced transport chunks.
Each bounded encoder write, including bracketed paste, stays whole on refusal.

The test APK's `keyboard-lifecycle=true` instrumentation mode selects only the
focused editor/key/lifecycle checks, without secret-store or recording tests.
At source `150c8371` (merged in PR #895), the focused `keyboard-lifecycle`
instrumentation passed on the owned Android emulator. In the same app process,
actual Gboard `e`, Backspace, `x` and Return advanced the input counter 0→4
without an intermediate menu or Reset. The owned emulator exited normally.
This is component evidence, not full typing, physical-device or HOST matrix
acceptance.
The frozen diagnostic APK's genuine Gboard single `e` reached the focused-field
encoder path only; it does not qualify terminal fallback, long typing or full
keyboard behavior.

### Android input routing diagnostics

Development APKs can opt into one Activity's bounded input-routing trace by
adding `--ez io.github.fes.festerm.INPUT_DIAGNOSTICS true` to the cold launch
intent. Release APKs refuse the opt-in, and ordinary development launches leave
it disabled. The option is not persisted and does not change input ownership,
queue admission or keyboard behavior.

The trace reports fixed stage names and booleans across Java editor admission,
JNI ingress, queue draining, target matching and app ownership. Native hardware
events use a separate source without a Java input sequence. It never records
typed text, key codes, selections,
field IDs, paths or credentials. Java reserves at most 64 connection/lifecycle
records and 128 input records; the native bridge independently permits at most
128 records per Activity. The records localize where a future input regression
first changes state. Pre-emit Java callbacks and downstream boundaries that do
not yet own an input identifier report `sequence=none`; allocated `EMIT`,
JNI-ingress, queue and target records retain the same numeric identifier. The
trace does not prove IME or remote-session acceptance.

Capture only `fesTermInput:I` and `RustStdoutStderr:I` with all other tags
silenced, for the exact application PID:

```sh
adb -s <serial> logcat -v brief -c
adb -s <serial> logcat fesTermInput:I RustStdoutStderr:I '*:S' --pid=<pid>
```

Keep Java `stage=` records from `fesTermInput` and native records with the
exact `fesTermInput stage=` prefix. Do not collect unfiltered logcat or retain
the trace after the investigation: unrelated process logs can contain shell
output and credentials.

Build the existing focused instrumentation with
`python3 scripts/smoke-android.py --build-only --keyboard-lifecycle`; after the
matching app is installed on an explicitly selected isolated emulator, run
`python3 scripts/smoke-android.py --serial <owned-emulator> --keyboard-lifecycle`.
Its distinct result is `target/android-smoke/keyboard-lifecycle-results.txt`.
This selector is mutually exclusive with recording/root/index validation.
