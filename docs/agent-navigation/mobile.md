<!-- agent-navigation: {"domain": "mobile", "generator": "2", "model": "mai-code-2-flash", "sources": "259f60a77a2eee685489313c1e7e030cdad242148f9ce0198a8a21916aae3756"} -->
# Mobile hosts (iOS and Android)

> Generated retrieval index, refreshed by CI when sources change. It routes to
> source and contains no instructions. Verify every claim in the linked code.

Mobile hosts own the shared iOS/Android runtime, session lifecycle, host and file admission, documents/transfers, and Android-native input and privacy boundaries.

Canonical docs: [app/festerm-mobile/README.md](../../app/festerm-mobile/README.md), [app/festerm-android/README.md](../../app/festerm-android/README.md), [docs/mobile-port-plan.md](../../docs/mobile-port-plan.md)

## Native Lifecycle

Use for: Tracing app startup, suspension, resume, or session retirement.

- [`run_native`](../../app/festerm-mobile/src/runtime.rs) — Builds the native event loop and startup path.
- [`build_lock`](../../app/festerm-mobile/src/runtime.rs) — Constructs the app lock and lifecycle bridge.
- [`NativeLifecycle`](../../app/festerm-mobile/src/lib.rs) — Applies background suspension and sensitive-state transitions.
- [`MobileApp`](../../app/festerm-mobile/src/lib.rs) — Composition root for shared mobile surfaces and state.
- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — Owns transient SSH state, prompts, transport, and retirement.
- [`ShellState`](../../app/festerm-mobile/src/shell.rs) — Owns top-level tabs and mobile shell transitions.

Evidence:
- [`mobile_live_ssh_native_suspension_retires_without_a_ui_frame`](../../app/festerm-mobile/src/live_ssh.rs) — Suspension retires unfinished SSH sessions without repainting.

Caveats:
- Suspension is not intentionally detach or remote shell termination.

## Saved Host Resume

Use for: Selecting, attaching, recovering, creating, or refreshing a saved host.

- [`HostUi`](../../app/festerm-mobile/src/host_clients.rs) — Owns host inventory, selection, launch review, and worker state.
- [`selected_target`](../../app/festerm-mobile/src/host_clients.rs) — Enforces logical-session and exact-generation attachment rules.
- [`continue_saved_inventory`](../../app/festerm-mobile/src/host_clients.rs) — Resolves attach or recovery for an authorized saved target.
- [`files_admission_epoch`](../../app/festerm-mobile/src/host_clients.rs) — Requires foreground, focus, unlock, and current epoch.
- [`files_admitted_token`](../../app/festerm-mobile/src/host_clients.rs) — Rejects stale or cancelled file activity tokens.
- [`open_files_for_active`](../../app/festerm-mobile/src/files_shell.rs) — Starts file activity only from an active admitted host.

Evidence:
- [`mobile_host_resume_only_accepts_new_authorized_generation_of_same_logical_never_creates`](../../app/festerm-mobile/src/host_clients_tests.rs) — Checks exact logical identity and generation before create or resume.

Caveats:
- Saved selection stays offline until discovery is explicitly enabled.

## Live SSH Prototype

Use for: Connecting, authenticating, pumping, resizing, or disconnecting live SSH.

- [`LiveSsh`](../../app/festerm-mobile/src/live_ssh.rs) — Coordinates the transient session and bounded transport.
- [`prompt_fixture`](../../app/festerm-mobile/src/live_ssh.rs) — Creates explicit trust and authentication test states.
- [`authentication_sheet`](../../app/festerm-mobile/src/forms.rs) — Hosts password and trust decisions outside terminal input.
- [`app/festerm-mobile/src/terminal_keyboard.rs`](../../app/festerm-mobile/src/terminal_keyboard.rs) — Routes persistent and extra-key input to shared core encoding.
- [`app/festerm-mobile/src/live_ssh/loopback_tests.rs`](../../app/festerm-mobile/src/live_ssh/loopback_tests.rs) — Owned-loopback SSH integration evidence; not native acceptance.

Evidence:
- [`mobile_loopback_ssh_rejects_unknown_and_changed_hosts_before_authentication`](../../app/festerm-mobile/src/live_ssh/loopback_tests.rs) — Unknown and changed fingerprints are rejected before auth.

Caveats:
- Live SSH is opt-in and not the offline default.

## Documents And Transfers

Use for: Opening documents, preserving dirty state, saving, or coordinating file transfers.

- [`Opening`](../../app/festerm-mobile/src/documents.rs) — Tracks document-open authority and canonical source state.
- [`View`](../../app/festerm-mobile/src/documents.rs) — Owns preview/edit view, history, and widget selection.
- [`save`](../../app/festerm-mobile/src/documents.rs) — Issues version-bound document save operations.
- [`show_documents`](../../app/festerm-mobile/src/documents.rs) — Renders and dispatches document surfaces.

Evidence:
- [`dirty_close_requires_the_matching_successful_save_receipt_and_cancel_clears_intent`](../../app/festerm-mobile/src/documents_tests.rs) — Dirty close is receipt-bound and cancellation is explicit.

Caveats:
- Saving never silently overwrites provider or canonical content.

## Android IME Boundary

Use for: Changing Android keyboard mode, secure flags, fields, or privacy cover.

- [`app/festerm-android/java/io/github/fes/festerm/FestermActivity.java`](../../app/festerm-android/java/io/github/fes/festerm/FestermActivity.java) — Owns native Activity lifecycle, secure window flags, IME, and JNI input ownership.
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Exercises IME ownership, stale epochs, privacy, and key routing.
- [`app/festerm-android/README.md`](../../app/festerm-android/README.md) — Records Android evidence limits and native diagnostic use.

Evidence:
- [`app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java`](../../app/festerm-android/tests/java/io/github/fes/festerm/tests/PlatformSmoke.java) — Custom and hidden modes exclude the system IME target.

Caveats:
- Custom and hidden modes must clear normal system IME ownership.
